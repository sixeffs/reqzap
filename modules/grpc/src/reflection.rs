//! Asks a server to describe its own methods, which gRPC calls reflection.

use std::collections::{BTreeMap, BTreeSet};

use prost::Message;
use prost_reflect::prost_types::FileDescriptorProto;
use prost_reflect::DescriptorPool;
use protox::file::{FileResolver, GoogleFileResolver};

use crate::{call, Failure, Field};

/// The newer version of the service first. Both use the same messages.
const SERVICES: [&str; 2] = ["grpc.reflection.v1.ServerReflection", "grpc.reflection.v1alpha.ServerReflection"];
const UNIMPLEMENTED: &str = "12";

#[derive(Clone, PartialEq, Message)]
struct Question {
    #[prost(oneof = "Ask", tags = "3, 4, 7")]
    ask: Option<Ask>,
}

#[derive(Clone, PartialEq, prost::Oneof)]
enum Ask {
    #[prost(string, tag = "3")]
    FileByName(String),
    #[prost(string, tag = "4")]
    FileWithSymbol(String),
    #[prost(string, tag = "7")]
    ListServices(String),
}

#[derive(Clone, PartialEq, Message)]
struct Answer {
    #[prost(message, optional, tag = "4")]
    files: Option<Files>,
    #[prost(message, optional, tag = "6")]
    services: Option<Services>,
    #[prost(message, optional, tag = "7")]
    error: Option<Problem>,
}

#[derive(Clone, PartialEq, Message)]
struct Files {
    #[prost(bytes = "vec", repeated, tag = "1")]
    files: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
struct Services {
    #[prost(message, repeated, tag = "1")]
    services: Vec<Service>,
}

#[derive(Clone, PartialEq, Message)]
struct Service {
    #[prost(string, tag = "1")]
    name: String,
}

#[derive(Clone, PartialEq, Message)]
struct Problem {
    #[prost(string, tag = "2")]
    text: String,
}

struct Server<'a> {
    address: &'a str,
    headers: &'a [Field],
    service: &'static str,
}

impl Server<'_> {
    fn ask(&self, questions: Vec<Ask>) -> Result<Vec<Answer>, Failure> {
        let count = questions.len();
        let questions: Vec<_> = questions.into_iter().map(|ask| Question { ask: Some(ask) }.encode_to_vec()).collect();
        let path = format!("{}/ServerReflectionInfo", self.service);
        let done = call(self.address, &path, self.headers, &questions).map_err(crate::failure)?;
        // Some servers end the call badly after answering everything.
        if done.answers.len() < count {
            done.end?;
        }
        let answers = done.answers.iter().map(|bytes| Answer::decode(&bytes[..]));
        answers.collect::<Result<_, _>>().map_err(|e| crate::failure(format!("The server's description isn't readable: {e}")))
    }
}

/// Gets the description of the wanted method's service, or of every service when the name doesn't say which.
pub fn ask(address: &str, headers: &[Field], wanted: &str) -> Result<DescriptorPool, String> {
    let (server, services) = find_services(address, headers)?;
    let wanted = wanted.trim().trim_start_matches('/');
    let owner = wanted.rsplit_once(['/', '.']).map_or("", |(service, _)| service);
    let chosen: Vec<_> = match services.iter().find(|name| *name == owner) {
        Some(one) => vec![one.clone()],
        None => services,
    };

    let mut files = BTreeMap::new();
    let mut asked = BTreeSet::new();
    let mut questions: Vec<Ask> = chosen.into_iter().map(Ask::FileWithSymbol).collect();
    while !questions.is_empty() {
        for answer in server.ask(questions).map_err(|f| f.text)? {
            if let Some(problem) = answer.error {
                return Err(format!("The server couldn't describe its methods: {}", problem.text));
            }
            for bytes in answer.files.unwrap_or_default().files {
                let file = FileDescriptorProto::decode(&bytes[..])
                    .map_err(|e| format!("The server's description isn't readable: {e}"))?;
                files.insert(file.name().to_string(), file);
            }
        }
        // Some servers leave out the files that the others import.
        questions = Vec::new();
        for name in missing(&files) {
            match GoogleFileResolver::new().open_file(&name) {
                Ok(known) => {
                    files.insert(name, known.file_descriptor_proto().clone());
                }
                Err(_) if asked.insert(name.clone()) => questions.push(Ask::FileByName(name)),
                Err(_) => return Err(format!("The server didn't describe {name}, which its methods need")),
            }
        }
    }
    let mut pool = DescriptorPool::new();
    pool.add_file_descriptor_protos(files.into_values())
        .map_err(|e| format!("The server's description has a problem: {e}"))?;
    Ok(pool)
}

fn missing(files: &BTreeMap<String, FileDescriptorProto>) -> BTreeSet<String> {
    files.values().flat_map(|f| &f.dependency).filter(|name| !files.contains_key(*name)).cloned().collect()
}

fn find_services<'a>(address: &'a str, headers: &'a [Field]) -> Result<(Server<'a>, Vec<String>), String> {
    for service in SERVICES {
        let server = Server { address, headers, service };
        match server.ask(vec![Ask::ListServices("*".into())]) {
            Ok(answers) => {
                let names = answers.into_iter().flat_map(|a| a.services.unwrap_or_default().services).map(|s| s.name);
                let names: Vec<_> = names.filter(|name| !name.starts_with("grpc.reflection.")).collect();
                if names.is_empty() {
                    return Err("The server lists no services. Paste its .proto file instead".into());
                }
                return Ok((server, names));
            }
            Err(Failure { code, .. }) if code == UNIMPLEMENTED => {}
            // The connection itself failed, which has nothing to do with the description.
            Err(Failure { code, text }) if code.is_empty() => return Err(text),
            Err(other) => return Err(format!("The server couldn't describe its methods. {}", other.text)),
        }
    }
    Err("This server doesn't describe its own methods. Paste its .proto file under Proto files".into())
}
