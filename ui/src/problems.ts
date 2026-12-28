/** Turns the text of an error into something a person can act on. */
export type Problem = {
  kind: "variable" | "lookup" | "refused" | "slow" | "certificate" | "encryption" | "cut" | "other";
  title: string;
  help: string;
  /** The original text, for reporting or searching. Left out when it says nothing more. */
  details?: string;
  /** The variable without a value. */
  variable?: string;
};

/** The server's name and port, from the error itself or from what was typed. */
function serverIn(error: string, typed: string) {
  for (const address of [/for url \((.+?)\)/.exec(error)?.[1], typed]) {
    try {
      const { host } = new URL(address ?? "");
      if (host) return host;
    } catch {
      // Not a full address, for example because it uses a variable.
    }
  }
  return "";
}

/**
 * The system's own words depend on its language, so these look for the parts that don't: what the network
 * libraries add, and error numbers. The numbers are for Linux, macOS and Windows, in that order.
 */
const network: [Problem["kind"], RegExp][] = [
  ["lookup", /dns error|failed to lookup address|os error 1100[1-4]\b/i],
  ["certificate", /invalid peer certificate|certificate verif/i],
  ["encryption", /received corrupt message|InvalidContentType|wrong version number/i],
  ["refused", /connection refused|os error (111|61|10061)\b/i],
  ["slow", /timed out|didn't answer in time|os error (110|60|10060)\b/i],
  ["cut", /connection reset|connection closed before|unexpected eof|IncompleteMessage|os error (104|54|10054)\b/i],
];

export function describe(error: string, typed = ""): Problem {
  const variable = /^There is no value for \{\{(.*?)\}\}/.exec(error)?.[1];
  if (variable !== undefined) {
    return {
      kind: "variable",
      title: `{{${variable}}} has no value`,
      help: "Nothing was sent, because this request uses a variable that isn't filled in.",
      variable,
    };
  }

  const kind = network.find(([, pattern]) => pattern.test(error))?.[0];
  const host = serverIn(error, typed);
  const server = host || "The server";
  const details = error;
  switch (kind) {
    case "lookup":
      return {
        kind,
        title: "This address can't be found",
        help: `There seems to be no server called ${host || "that"}. Check the spelling and your internet connection.`,
        details,
      };
    case "certificate":
      return {
        kind,
        title: "This server's certificate isn't trusted",
        help: `${server} couldn't prove who it is, so nothing was sent. If it is your own test server, add its certificate to your system.`,
        details,
      };
    case "encryption":
      return {
        kind,
        title: "This server didn't answer securely",
        help: `${server} doesn't seem to use encryption here. Check the port, or start the address with http:// or ws:// instead.`,
        details,
      };
    case "refused":
      return {
        kind,
        title: "The server refused the connection",
        help: `Nothing accepts connections at ${host || "that address"}. Check the port, and that the server is running.`,
        details,
      };
    case "slow":
      return {
        kind,
        title: "The server took too long",
        help: `${server} didn't answer in time. It may be busy or down, or a firewall may be blocking it.`,
        details,
      };
    case "cut":
      return {
        kind,
        title: "The connection was cut off",
        help: `${server} closed the connection before the answer was complete. Try sending it again.`,
        details,
      };
  }
  if (error.startsWith("error sending request")) {
    return { kind: "other", title: "The request didn't get through", help: `${server} couldn't be reached.`, details };
  }
  // The app's and the modules' own messages are written for people already.
  return { kind: "other", title: "That didn't work", help: error };
}
