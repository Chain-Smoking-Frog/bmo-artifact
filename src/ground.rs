//! Whom one call of this service's client reaches on this machine, and the one opening of the files and folders
//! it names by path (`docs/api.md`, 「The artifact verb」 and 「The harness plugin」).
//!
//! A call acting for an account that does not keep the machine reaches that account's own folders and
//! nothing else: the file its `path` names is opened beneath one of them, so nothing outward is followed, a link
//! laid inside a folder leads nowhere out and `..` climbs nothing. A call that keeps the machine whole reaches
//! every path: an account the receiver answers keeps it, a run the job runner holds, and a hand acting for
//! no owner at all, which is a person's own step on their own machine.
//!
//! The opening is the base library's, the one every unit taking a caller's path stands on. What is held here is
//! only whom a call acts for, where that is answered, and the sentence a path beyond the ground is answered
//! with. The folders are never taken from the call: the receiver answers them, and a ground that cannot be read
//! refuses the call rather than reaching the machine. Where no receiver is named anywhere a call reads, the
//! service itself answers whether the account holds `admin` on `platform:root`, as the account service's relations
//! say (`GET /ground`, `docs/api.md`, "The ground"), and such an account keeps the machine whole; any other account
//! is refused rather than reaching the machine.

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::client::{ActingFor, ArtifactClient, sent_under};
use crate::settings::Settings;

/// The job runner's marker: a run carrying it is the deployment's own hand and keeps the machine whole.
const JOB_VARIABLE: &str = "BMO_TASK_LOCKED";

/// The turn variable naming the supervisor the turn is, which the receiver answers a ground for.
const AGENT_VARIABLE: &str = "BMO_TURN_AGENT";

/// The variable naming the agent's place, whose `run.json` records the turn the program stands in.
const PLACE_VARIABLE: &str = "BMO_AGENT_PLACE";

/// The record of a run in an agent's place.
const RUN_FILE: &str = "run.json";

/// Where a call finds the receiver when its settings name none: the environment names its address and token,
/// or these stand in this file under the data root (the receiver's `docs/chat-mcp.md`, 「How a call runs」).
const RECEIVER_ADDRESS: &str = "RECEIVER_ADDRESS";
const RECEIVER_TOKEN: &str = "RECEIVER_TOKEN";
const RECEIVER_URL_VARIABLE: &str = "BMO_RECEIVER_URL";
const RECEIVER_TOKEN_VARIABLE: &str = "BMO_RECEIVER_TOKEN_FILE";
const RECEIVER_FILE: &str = "env/receiver.env";
const DATA_DIR: &str = "BMO_DATA_DIR";

/// The one sentence answering every path the caller's ground does not reach. It says nothing of the file, so a
/// path that stands and one that does not are answered alike, and so is a path that runs out of the ground
/// through a link.
pub const OUTSIDE: &str = "path-outside: the path is not one of the caller's own";

/// What a call that cannot have its ground read is refused with. It names nothing of any file.
pub const UNKNOWN: &str = "ground-unknown";

/// Where the receiver is reached, and with what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Boundary {
  pub address: String,
  pub token: String,
  /// The token asked once more under where `token` is refused; none where there is one alone.
  pub old_token: Option<String>,
}

impl Boundary {
  /// The same receiver asked under `key`, and once more under the token it held where the key is refused.
  pub fn keyed(mut self, key: &str) -> Self {
    let old = std::mem::replace(&mut self.token, key.to_owned());

    self.old_token = Some(old).filter(|old| old != key);
    self
  }
}

/// The turn a call runs in: the supervisor it runs as, where it runs in one, and whether the job runner holds
/// the run, which is the deployment's own hand whoever its seat belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turn {
  pub agent: Option<String>,
  pub held: bool,
}

impl Turn {
  /// The turn the program stands in now: the one its agent's place records where the environment names a place,
  /// and the process's own variables where it names none. It is read at each call, so a program that outlives
  /// a turn follows the turn it is in.
  pub fn of_environment() -> Self {
    Self::read(variable(PLACE_VARIABLE).as_deref(), variable)
  }

  /// The turn `place` records in its `run.json`, or the turn `environment` names where there is no place. A
  /// place whose record cannot be read, and a turn a person typed by hand, are no turn: nothing names a
  /// supervisor then, whatever else the environment holds.
  pub fn read(place: Option<&str>, environment: impl Fn(&str) -> Option<String>) -> Self {
    let Some(place) = place else {
      return Self::named(environment);
    };
    let Some(record) = std::fs::read_to_string(Path::new(place).join(RUN_FILE))
      .ok()
      .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
      return Self::default();
    };

    if record.get("person").and_then(Value::as_bool) == Some(true) {
      return Self::default();
    }

    Self::named(|name| {
      record
        .get("env")
        .and_then(|held| held.get(name))
        .and_then(Value::as_str)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    })
  }

  fn named(environment: impl Fn(&str) -> Option<String>) -> Self {
    Self {
      agent: environment(AGENT_VARIABLE),
      held: environment(JOB_VARIABLE).is_some(),
    }
  }
}

/// Whom one call reaches on this machine.
pub struct Ground(bmo_app_transport::Ground);

impl Ground {
  /// The standing of a call whose caller keeps the machine whole: a path opens where it stands, links and all.
  pub fn whole_machine() -> Self {
    Self(bmo_app_transport::Ground::WholeMachine)
  }

  /// The standing of a call that reaches these folders and nothing else. A folder is answered whether or not it
  /// stands yet; the opening of a path decides by walking beneath it.
  pub fn own(folders: Vec<PathBuf>) -> Self {
    Self(bmo_app_transport::Ground::Own(folders))
  }

  /// The standing of a call its `client` makes, read from the turn the client carries and the ground's answerers
  /// before any file is opened. Where the hand acts for an account, the receiver is asked once: for the turn's
  /// supervisor where the program stands in a turn, and for the deployment's own hand where it stands in none,
  /// which is how an account that keeps the machine is known. Where no receiver is named anywhere, the service answers
  /// the account's standing itself. A hand that needs no asking reaches no answerer at all, so `boundary` is
  /// where a receiver would be found and its absence decides only for such a hand.
  pub async fn of(client: &ArtifactClient) -> Result<Self, String> {
    let turn = client.turn();

    Self::asking(client, client.receiver(), turn.agent.as_deref(), turn.held).await
  }

  /// The same standing, with the turn given from outside the environment: `agent` names the supervisor the call's
  /// turn runs as where it runs in one, and `held` says a run the job runner holds, which is the deployment's own
  /// hand whoever its seat belongs to.
  pub async fn asking(
    client: &ArtifactClient,
    boundary: Option<&Boundary>,
    agent: Option<&str>,
    held: bool,
  ) -> Result<Self, String> {
    if held {
      return Ok(Self::whole_machine());
    }

    let account = match client.acting_for() {
      // A hand naming no owner, or filing under an organisation unit rather than an account, stands for no
      // account of this machine: it is the deployment's own hand, as it has always been, and asks nothing of any
      // receiver.
      ActingFor::Nobody | ActingFor::Unit(_) => return Ok(Self::whole_machine()),
      ActingFor::Account(account) => account.clone(),
    };

    // Where a receiver is named it answers the standing, as it has. Where none is named anywhere, the service
    // itself answers whether the account holds admin on the platform, and any other account is refused rather
    // than reaching the machine.
    let Some(boundary) = boundary else {
      return kept_by_the_service(client, &account).await;
    };

    let answered = acting_account(boundary, agent).await?;

    Self::standing(&answered, &account, agent)
  }

  /// The standing the receiver's answer gives a call acting for `account`: the machine whole where the account
  /// is the one that keeps it, these folders where the answer names the turn's own supervisor's account and
  /// holds folders, and a refusal otherwise. Nothing here guesses: an answer for another account, an answer
  /// naming no folder and an answer naming no account each refuse the call.
  pub fn standing(answered: &Value, account: &str, agent: Option<&str>) -> Result<Self, String> {
    // An answer about another account grants nothing to this one, whoever it was about.
    if !names(answered.get("account"), account) {
      return Err(refused(&format!(
        "the receiver answered an account other than the {account} this call files for, so whose folders are its \
         own is not answered here{}; file the words as `body`",
        agent.map(|name| format!(", whose turn runs as {name}")).unwrap_or_default()
      )));
    }

    if answered.get("administrator").and_then(Value::as_bool) == Some(true) {
      return Ok(Self::whole_machine());
    }

    // Only a turn names a supervisor whose folders the receiver answers; a hand standing in no turn has none.
    let Some(agent) = agent else {
      return Err(refused(&format!(
        "the call acts for account {account} in no turn's environment, so the folders that are its own are not \
         answered here; run the call inside the turn of a supervisor of that account, or file the words as `body`"
      )));
    };

    let folders = folders(answered);

    if folders.is_empty() {
      return Err(refused(&format!(
        "the receiver answered no folder of {agent}'s own, so no file is opened rather than reaching the whole \
         machine"
      )));
    }

    Ok(Self::own(folders))
  }

  /// The whole of a file the call named by path, opened beneath its own ground and nowhere else. The place is
  /// taken from the words the call used without asking the disk what stands there, so the judged file is the
  /// opened file: every `.` and `..` is folded out of the words, and a step through a link is refused.
  pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
    let named = absolute(path)?;
    let said = format!("the file {path} could not be read");
    let mut opened = self.0.open_read(&named).map_err(|why| refusing(&why, &said))?;
    let mut bytes = Vec::new();

    opened.read_to_end(&mut bytes).map_err(|why| refusing(&why, &said))?;

    Ok(bytes)
  }

  /// Every folder of a path the call named, made beneath its own ground and no further: a folder the ground
  /// does not reach is refused with the one sentence and nothing is made for it.
  pub fn create_dir_all(&self, path: &str) -> Result<(), String> {
    let named = absolute(path)?;
    let said = format!("the folder {path} could not be made");

    self.0.create_dir_all(&named).map_err(|why| refusing(&why, &said))
  }

  /// A file the call named by path, written whole beneath its own ground and nowhere else, made where it does
  /// not stand and emptied where it does. The place is folded as the reading's is, so the judged file is the
  /// written file and a path beyond the ground meets the one sentence.
  pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
    let named = absolute(path)?;
    let said = format!("the file {path} could not be written");
    let mut opened = self.0.open_write(&named).map_err(|why| refusing(&why, &said))?;

    opened.write_all(bytes).map_err(|why| refusing(&why, &said))
  }
}

impl std::fmt::Debug for Ground {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match &self.0 {
      bmo_app_transport::Ground::WholeMachine => out.write_str("the machine whole"),
      bmo_app_transport::Ground::Own(folders) => out.debug_tuple("own").field(folders).finish(),
    }
  }
}

/// What a call naming a file of this machine is refused with where its ground is not answered at all.
pub fn unanswered() -> String {
  refused(
    "no receiver is named anywhere this call reads, so the folders that are the caller's own are not answered; \
     file the words as `body`, or name the receiver in [receiver] of the settings",
  )
}

/// The standing of a call acting for `account` where no receiver is named anywhere it reads: the service answers
/// whether the account holds `admin` on `platform:root`, the one standing that keeps the machine whole as it always
/// has (`GET /ground`, `docs/api.md`, "The ground"). An answer about another account, an answer saying no, and no
/// answer that reads each refuse the call rather than reach the machine.
async fn kept_by_the_service(client: &ArtifactClient, account: &str) -> Result<Ground, String> {
  let answered = match client.ground().await {
    Ok(answered) => answered,
    Err(why) => {
      return Err(refused(&format!(
        "no receiver is named anywhere this call reads, and the service did not answer whose standing is \
         {account}'s own: {why}; file the words as `body`, or name the receiver in [receiver] of the settings"
      )));
    }
  };
  let named = answered.account.as_deref().map(|held| Value::String(held.to_owned()));

  if answered.administrator && names(named.as_ref(), account) {
    return Ok(Ground::whole_machine());
  }

  Err(refused(&format!(
    "no receiver is named anywhere this call reads, and the service answers that {account} holds no admin on \
     the platform, so the folders that are its own are not answered; file the words as `body`, or name the \
     receiver in [receiver] of the settings"
  )))
}

/// Where the receiver that answers a call's ground is reached: the settings' own entry first, then the
/// environment, then the env file the receiver writes under the data root `BMO_DATA_DIR` names. A call that
/// names none has the service answer the account's standing in its place.
pub fn boundary(settings: &Settings) -> Result<Boundary, String> {
  if !settings.receiver.address.trim().is_empty() && !settings.receiver.token_file.trim().is_empty() {
    return Ok(Boundary {
      address: settings.receiver.address.trim().to_owned(),
      token: read_token(&settings.receiver.token_file)?,
      old_token: None,
    });
  }

  if let (Some(address), Some(token)) = (variable(RECEIVER_ADDRESS), variable(RECEIVER_TOKEN)) {
    return Ok(Boundary {
      address,
      token,
      old_token: None,
    });
  }

  if let (Some(address), Some(file)) = (variable(RECEIVER_URL_VARIABLE), variable(RECEIVER_TOKEN_VARIABLE))
  {
    return Ok(Boundary {
      address,
      token: read_token(&file)?,
      old_token: None,
    });
  }

  if let Some(root) = variable(DATA_DIR) {
    let kept = env_file(&Path::new(&root).join(RECEIVER_FILE));

    if let (Some(address), Some(token)) = (kept.get(RECEIVER_ADDRESS), kept.get(RECEIVER_TOKEN)) {
      return Ok(Boundary {
        address: address.trim().to_owned(),
        token: token.trim().to_owned(),
        old_token: None,
      });
    }
  }

  Err(refused(&format!(
    "the receiver is named nowhere this call reads, so whose folders are the caller's own cannot be read; it \
     stands in [receiver] of the settings, in {RECEIVER_ADDRESS} and {RECEIVER_TOKEN}, or in {RECEIVER_FILE} \
     under the data root {DATA_DIR} names"
  )))
}

/// The folders the receiver answered for the account a call acts as.
pub fn folders(answer: &Value) -> Vec<PathBuf> {
  answer
    .get("folders")
    .and_then(Value::as_array)
    .map(|held| held.iter().filter_map(Value::as_str).map(PathBuf::from).collect())
    .unwrap_or_default()
}

/// The acting account and ground the receiver answers: for `supervisor` where one is named, and for the
/// deployment's own hand where none is.
async fn acting_account(boundary: &Boundary, supervisor: Option<&str>) -> Result<Value, String> {
  let asked = match supervisor {
    Some(name) => format!("{}/acting-account?supervisor={}", boundary.address, url_escape(name)),
    None => format!("{}/acting-account", boundary.address),
  };
  let client = bmo_app_transport::client(&boundary.address)
    .map_err(|why| refused(&format!("the road to the receiver does not build: {why}")))?;
  let answer = sent_under(client.get(asked).bearer_auth(&boundary.token), boundary.old_token.as_deref())
    .await
    .map_err(|why| refused(&format!("the receiver did not answer: {why}")))?;
  let status = answer.status();
  let answered: Value = answer
    .json()
    .await
    .map_err(|why| refused(&format!("the receiver answered no answer that reads: {why}")))?;

  if status.is_success() {
    return Ok(answered);
  }

  let reason = answered
    .get("error")
    .and_then(Value::as_str)
    .unwrap_or_else(|| answered.as_str().unwrap_or("no sentence"));

  Err(refused(&format!("the receiver answered {status}: {reason}")))
}

/// Whether the account the receiver answered is this one: the same text, or the same number written either way.
fn names(answered: Option<&Value>, account: &str) -> bool {
  let held = match answered {
    Some(Value::String(held)) => held.clone(),
    Some(Value::Number(held)) => held.to_string(),
    _ => return false,
  };

  held == account
    || matches!((held.parse::<i64>(), account.parse::<i64>()), (Ok(one), Ok(other)) if one == other)
}

/// A path of this machine as far as its own words carry it, with every `.` dropped and every `..` taken off the
/// name before it. Nothing of the disk is asked, so no link is followed here and the opening judges every step
/// as it walks.
fn absolute(path: &str) -> Result<PathBuf, String> {
  let named = Path::new(path);
  let whole = if named.is_absolute() {
    named.to_path_buf()
  } else {
    std::env::current_dir()
      .map(|here| here.join(named))
      .map_err(|why| format!("the current folder cannot be read, so {path} is placed nowhere: {why}"))?
  };
  let mut held: Vec<Component<'_>> = Vec::new();

  for part in whole.components() {
    match part {
      Component::CurDir => continue,
      Component::ParentDir => {
        held.pop();
      }
      other => held.push(other),
    }
  }

  Ok(held.iter().collect())
}

/// The token the receiver takes, read as it stands.
fn read_token(file: &str) -> Result<String, String> {
  std::fs::read_to_string(file)
    .map(|token| token.trim().to_owned())
    .map_err(|why| refused(&format!("the receiver's token file {file} does not read: {why}")))
}

/// One variable of the environment the call is handed, blank being none.
fn variable(name: &str) -> Option<String> {
  std::env::var(name)
    .ok()
    .map(|value| value.trim().to_owned())
    .filter(|value| !value.is_empty())
}

/// The values of a `KEY=value` file, each line's key taken before its first `=` and its value after it as it
/// stands: a value holding a `#`, a quote or a `$` is a token, not a directive, so no dotenv reading is put over
/// it. A file that does not stand names nothing.
fn env_file(path: &Path) -> BTreeMap<String, String> {
  let Ok(text) = std::fs::read_to_string(path) else {
    return BTreeMap::new();
  };

  text
    .lines()
    .filter_map(|line| line.split_once('='))
    .map(|(key, value)| (key.trim().to_owned(), value.trim_end_matches('\r').to_owned()))
    .filter(|(key, _)| !key.is_empty())
    .collect()
}

/// The supervisor's name as one segment of a query's value.
fn url_escape(name: &str) -> String {
  let mut out = String::with_capacity(name.len());

  for byte in name.bytes() {
    match byte {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
      other => out.push_str(&format!("%{other:02X}")),
    }
  }

  out
}

/// The refusal of a call whose ground cannot be read, with the reason.
fn refused(why: &str) -> String {
  format!("{UNKNOWN}: {why}")
}

/// Why an opening failed, in the one sentence that tells nothing of the file where the caller's ground does not
/// reach it, and the machine's own reason where it reaches it and the file would not open.
fn refusing(why: &std::io::Error, said: &str) -> String {
  if why.kind() == std::io::ErrorKind::PermissionDenied {
    return OUTSIDE.to_owned();
  }

  format!("{said}: {why}")
}
