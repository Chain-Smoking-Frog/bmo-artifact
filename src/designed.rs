//! The relations this service's design needs and the key it calls under (`docs/api.md`, "Callers"): the lines of
//! `relations.toml`, compiled in and declared to the account service as the server stands, and the file the key of
//! the unit is read from.

use std::path::PathBuf;
use std::time::Duration;

use axum::http::Method;
use bmo_web_client::{ClientFailure, DesignedRelation};
use serde::Deserialize;

use crate::accounts::Accounts;
use crate::relations::KIND;

/// The lines of `relations.toml`, as the binary carries them.
pub const FILE: &str = include_str!("../relations.toml");

/// The namespace the objects of this service stand in, and the name its key is kept under.
pub const NAMESPACE: &str = "artifact";

/// The object standing for every route a console's screens call: a unit holding `viewer` on it reads through them,
/// one holding `editor` writes.
pub const SCREENS: &str = "artifact/screen:*";

/// The object standing for the health route.
pub const HEALTH: &str = "artifact/health:root";

/// The object standing for the three linked reads, judged on the key alone.
pub const LINK_READS: &str = "artifact/link-read:root";

/// How long a declaration waits before it asks the account service again, where that did not answer.
pub const PAUSE: Duration = Duration::from_secs(5);

/// The variable naming the data root, whose `env/identity/` holds the key.
const DATA_DIR: &str = "BMO_DATA_DIR";

/// Where the data root stands under a home folder where nothing names it.
const HOME_DATA_ROOT: &str = ".local/share/bmo/data";

/// The relation a call's method asks of a caller: `viewer` where it reads, `editor` where it writes.
pub fn relation_for(method: &Method) -> &'static str {
  if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
    "viewer"
  } else {
    "editor"
  }
}

/// The object standing for every document: a unit holding `viewer` on it calls the routes that read, one holding
/// `editor` the routes that write.
pub fn documents() -> String {
  format!("{KIND}:*")
}

/// The object standing for every person of this service: a unit holding `act_for` on it acts for any account.
pub fn people() -> String {
  format!("{NAMESPACE}/user:*")
}

/// The object standing for one account a call acts for.
pub fn person(account: &str) -> String {
  format!("{NAMESPACE}/user:{account}")
}

/// The object standing for one organisation unit a call acts for.
pub fn unit(unit: i64) -> String {
  format!("{NAMESPACE}/unit:{unit}")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
  subject: String,
  relation: String,
  object: String,
  why: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lines {
  #[serde(default)]
  relation: Vec<Line>,
}

/// The relations of a `relations.toml`, each `[[relation]]` with its `subject`, `relation`, `object` and `why`; a
/// line missing one of them, or naming a field this reading does not know, is refused.
pub fn lines(text: &str) -> Result<Vec<DesignedRelation>, String> {
  let read: Lines = toml::from_str(text).map_err(|why| format!("the relations do not read: {why}"))?;

  Ok(
    read
      .relation
      .into_iter()
      .map(|line| DesignedRelation {
        subject: line.subject,
        relation: line.relation,
        object: line.object,
        why: line.why,
      })
      .collect(),
  )
}

/// The relations this service declares.
pub fn declared() -> Result<Vec<DesignedRelation>, String> {
  lines(FILE)
}

/// The data root the key stands under: the folder `BMO_DATA_DIR` names, else the one under the home folder.
pub(crate) fn data_root() -> Result<PathBuf, String> {
  if let Some(root) = std::env::var_os(DATA_DIR).filter(|root| !root.is_empty()) {
    return Ok(PathBuf::from(root));
  }

  let home = std::env::var_os("HOME")
    .filter(|home| !home.is_empty())
    .ok_or_else(|| format!("neither {DATA_DIR} nor HOME names where the key stands"))?;

  Ok(PathBuf::from(home).join(HOME_DATA_ROOT))
}

/// The key this unit calls under, read from `env/identity/artifact.token` of `root`.
pub fn key_under(root: &std::path::Path) -> Result<String, String> {
  let path = root.join("env/identity").join(format!("{NAMESPACE}.token"));
  let key = std::fs::read_to_string(&path)
    .map_err(|why| format!("the key {} is not read: {why}", path.display()))?;
  let key = key.trim();

  if key.is_empty() {
    return Err(format!("the key {} is empty", path.display()));
  }

  Ok(key.to_owned())
}

/// The key this unit calls under, read from the data root.
pub fn key() -> Result<String, String> {
  key_under(&data_root()?)
}

/// The relations declared as soon as the account service answers: one not reached, or failing, is asked again after
/// `pause`, and a refusal, which asking again does not change, is the error. Nothing is done where no account
/// service is named.
pub async fn declare(
  accounts: &Accounts,
  lines: Vec<DesignedRelation>,
  pause: Duration,
) -> Result<(), String> {
  loop {
    match accounts.declare_relations(lines.clone()).await {
      Ok(()) => return Ok(()),
      Err(ClientFailure::Unreachable(_) | ClientFailure::Answered { status: 500.., .. }) => {
        tokio::time::sleep(pause).await;
      }
      Err(why) => return Err(why.to_string()),
    }
  }
}
