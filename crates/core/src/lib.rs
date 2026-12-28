//! Reqzap's engine. It knows nothing about windows or screens, so the desktop
//! app and the later command line tool can share it.

pub mod folder;
pub mod host;
pub mod http;
pub mod library;
pub mod modules;
pub mod secrets;
pub mod variables;
