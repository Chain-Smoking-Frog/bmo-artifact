//! Documents kept, searched and shared: records, learning books, imported pages and HTML pages, with their
//! attachments, references and share links, served over HTTP, reached through the service's own client and
//! offered to a harness by its MCP server (`docs/api.md`, `docs/artifact.md`).

pub mod accounts;
pub mod attach;
pub mod client;
pub mod commands;
pub mod console;
pub mod design;
pub mod designed;
pub mod documents;
pub mod events;
pub mod ground;
pub mod helpers;
pub mod http;
pub mod kinds;
pub mod links;
pub mod mcp;
pub mod office;
pub mod openapi;
pub mod places;
pub mod player;
pub mod plumbing;
pub mod pool;
pub mod reader;
pub mod readings;
pub mod relations;
pub mod settings;
pub mod share_passes;
pub mod signing;
pub mod store;
pub mod wire;
pub mod wording;

pub use plumbing::refusal::Refusal;
pub use store::{all, now_ms, one, run};

/// The version the service's health, its MCP server and its command name: the set's version the build was made
/// at, which the testbed hands the build as `BMO_VERSION`, else the manifest's placeholder (bmo-chat's
/// `docs/conventions.md`, 「Versions」).
pub const VERSION: &str = match option_env!("BMO_VERSION") {
  Some(version) => version,
  None => env!("CARGO_PKG_VERSION"),
};
