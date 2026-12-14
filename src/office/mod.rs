//! Office files (`docs/artifact.md`, "Office files"): a kept word-processor, spreadsheet or presentation file shown
//! and changed in place in the office engine, a Collabora Online server this service starts beside itself. The
//! engine reads and writes the file over WOPI through this service's own routes, under a token that opens that one
//! file, and a browser reaches the engine's pages through this service, under the path the settings' office address
//! names. The other WOPI hosts the settings list share the engine and these pages.

pub mod access;
pub mod discovery;
pub mod editor;
pub mod engine;
pub mod live;
pub mod steps;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, SecondsFormat};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, watch};
use url::Url;

use crate::settings::Settings;
use crate::signing::NoServiceToken;
use access::AccessKey;
use discovery::Discovery;

/// How long the engine's discovery is kept before it is asked again.
const DISCOVERY_KEPT: Duration = Duration::from_secs(10 * 60);
/// How long a discovery the engine did not answer is kept as empty before it is asked again.
const DISCOVERY_MISSED: Duration = Duration::from_secs(30);

/// Why the office engine the settings name could not be stood up.
#[derive(Debug, thiserror::Error)]
pub enum OfficeError {
  #[error(transparent)]
  Token(#[from] NoServiceToken),
  #[error(
    "office.engine is set but office.address is not an address; name the address a browser reaches the engine at"
  )]
  NoAddress,
}

/// The office engine as the service reaches it.
pub struct Office {
  /// The engine's own address, with no closing slash; empty where the settings name none.
  engine: String,
  /// The path the engine's pages stand under, both at the engine and at the public address, with no closing slash.
  root: String,
  /// The public address's origin, which the engine is framed by and talks to.
  origin: String,
  /// The address the engine reaches this service at, with no closing slash.
  callback: String,
  /// The other WOPI hosts' addresses, with no closing slash.
  hosts: Vec<String>,
  /// The key the engine's tokens are signed with.
  pub key: AccessKey,
  client: reqwest::Client,
  discovery: Mutex<Option<(Instant, Arc<Discovery>)>>,
  /// How long a change made in an open file waits after each thing it shows.
  pace: Duration,
  /// The windows open on each kept file, by document and attachment: the browsers' sockets relayed to the engine and
  /// the edit route's own.
  windows: Arc<std::sync::Mutex<HashMap<(i64, i64), usize>>>,
  /// The engine's saves of each kept file, as they reach its WOPI route.
  saves: watch::Sender<HashMap<(i64, i64), Saves>>,
}

/// How the engine's saves of one kept file went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saves {
  /// How many reached the WOPI route.
  pub count: u64,
  /// Whether the last one was kept.
  pub kept: bool,
}

/// The next save of one kept file to reach the WOPI route, watched for from the moment it was made.
pub struct NextSave {
  file: (i64, i64),
  before: u64,
  saves: watch::Receiver<HashMap<(i64, i64), Saves>>,
}

impl NextSave {
  /// Whether the next save was kept, once it reaches the route; none where the engine is gone.
  pub async fn kept(mut self) -> Option<bool> {
    let file = self.file;
    let before = self.before;
    let saves = self
      .saves
      .wait_for(|saves| saves.get(&file).is_some_and(|saves| saves.count > before))
      .await
      .ok()?;

    saves.get(&file).map(|saves| saves.kept)
  }
}

/// One window open on a kept file, counted while it stands.
#[derive(Debug)]
pub struct Window {
  file: (i64, i64),
  windows: Arc<std::sync::Mutex<HashMap<(i64, i64), usize>>>,
}

impl Drop for Window {
  fn drop(&mut self) {
    let mut windows = self.windows.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    if let Some(count) = windows.get_mut(&self.file) {
      *count = count.saturating_sub(1);

      if *count == 0 {
        windows.remove(&self.file);
      }
    }
  }
}

impl std::fmt::Debug for Office {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("Office")
      .field("engine", &self.engine)
      .field("root", &self.root)
      .finish_non_exhaustive()
  }
}

/// Where a public office address puts the engine's pages: its origin and its path, with no closing slash; none
/// where it does not read as an address.
pub fn public_parts(address: &str) -> Option<(String, String)> {
  let address = Url::parse(address.trim()).ok()?;
  let origin = address.origin();

  origin
    .is_tuple()
    .then(|| (origin.ascii_serialization(), address.path().trim_end_matches('/').to_owned()))
}

impl Office {
  /// The engine the settings name; none with no service token to sign its tokens with, or with an engine named
  /// and no public address it is reached at.
  pub fn new(settings: &Settings) -> Result<Self, OfficeError> {
    let office = &settings.office;
    let engine = office.engine.trim().trim_end_matches('/');
    let (origin, root) = match public_parts(&office.address) {
      Some(parts) => parts,
      None if engine.is_empty() => Default::default(),
      None => return Err(OfficeError::NoAddress),
    };

    Ok(Self {
      engine: engine.to_owned(),
      root,
      origin,
      callback: callback(settings),
      hosts: office.host_addresses().map(str::to_owned).collect(),
      key: AccessKey::of(&settings.server.token)?,
      // The engine's answers are handed on as they come, so none is asked for encoded: its encoded files do not
      // decode whole, and the console's relay asks for none either.
      client: reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .build()
        .unwrap_or_default(),
      discovery: Mutex::new(None),
      pace: Duration::from_millis(office.pace),
      windows: Arc::default(),
      saves: watch::Sender::new(HashMap::new()),
    })
  }

  /// How long a change made in an open file waits after each thing it shows.
  pub fn pace(&self) -> Duration {
    self.pace
  }

  /// A window on a kept file, counted until it is dropped.
  pub fn open_window(&self, document: i64, attachment: i64) -> Window {
    let file = (document, attachment);

    *self
      .windows
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .entry(file)
      .or_default() += 1;

    Window {
      file,
      windows: Arc::clone(&self.windows),
    }
  }

  /// Whether a window stands open on a kept file.
  pub fn window_open(&self, document: i64, attachment: i64) -> bool {
    self
      .windows
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .get(&(document, attachment))
      .is_some_and(|count| *count > 0)
  }

  /// A save of a kept file reaching the WOPI route, kept or refused.
  pub fn note_save(&self, document: i64, attachment: i64, kept: bool) {
    self.saves.send_modify(|saves| {
      let saves = saves.entry((document, attachment)).or_default();

      saves.count += 1;
      saves.kept = kept;
    });
  }

  /// The next save of a kept file to reach the WOPI route from now on.
  pub fn next_save(&self, document: i64, attachment: i64) -> NextSave {
    let file = (document, attachment);
    let saves = self.saves.subscribe();
    let before = saves.borrow().get(&file).map_or(0, |saves| saves.count);

    NextSave {
      file,
      before,
      saves,
    }
  }

  /// The engine's socket address of a path under its pages' root, with its query.
  pub fn socket_address(&self, rest: &str) -> String {
    let address = self.engine_address(rest);

    match address.split_once("://") {
      Some(("https", rest)) => format!("wss://{rest}"),
      Some((_, rest)) => format!("ws://{rest}"),
      None => address,
    }
  }

  /// Whether an engine stands: the settings name its address and the public address its pages stand under.
  pub fn stands(&self) -> bool {
    !self.engine.is_empty()
  }

  /// The public origin the engine's pages are framed by.
  pub fn origin(&self) -> &str {
    &self.origin
  }

  /// The engine's address of a path under its pages' root, with its query.
  pub fn engine_address(&self, rest: &str) -> String {
    format!("{}{}/{}", self.engine, self.root, rest.trim_start_matches('/'))
  }

  /// The WOPI address the engine reads one kept file at.
  pub fn source(&self, document: i64, attachment: i64) -> String {
    format!("{}{}", self.callback, wopi_path(document, attachment))
  }

  /// Whether a WOPI address names a file of one of the other hosts the settings list.
  pub fn hosted_source(&self, source: &str) -> bool {
    self
      .hosts
      .iter()
      .any(|host| source.strip_prefix(host.as_str()).is_some_and(|rest| rest.starts_with("/wopi/")))
  }

  /// Whether a browser is let through to a WOPI address the engine names: one of this service's or a listed host's.
  pub fn admits_source(&self, source: &str) -> bool {
    let own = source
      .strip_prefix(&self.callback)
      .is_some_and(|rest| rest.starts_with("/wopi/documents/"));

    own || self.hosted_source(source)
  }

  /// The kept file one of this service's WOPI addresses names, by document and attachment.
  pub fn file_of(&self, source: &str) -> Option<(i64, i64)> {
    let rest = source.strip_prefix(&self.callback)?.strip_prefix("/wopi/documents/")?;
    let (document, rest) = rest.split_once("/attachments/")?;
    let attachment = rest.split(['/', '?']).next()?;

    Some((document.parse().ok()?, attachment.parse().ok()?))
  }

  /// The client the engine is asked with.
  pub fn client(&self) -> &reqwest::Client {
    &self.client
  }

  /// What the engine offers, asked again once the kept answer is old; an engine that does not answer offers
  /// nothing for a while.
  pub async fn discovery(&self) -> Arc<Discovery> {
    if !self.stands() {
      return Arc::default();
    }

    let mut kept = self.discovery.lock().await;

    if let Some((until, discovery)) = kept.as_ref()
      && Instant::now() < *until
    {
      return Arc::clone(discovery);
    }

    let (read, lasts) = match self.ask_discovery().await {
      Ok(discovery) => (discovery, DISCOVERY_KEPT),
      Err(why) => {
        eprintln!("bmo-artifact: the office engine's discovery: {why}");
        (Discovery::default(), DISCOVERY_MISSED)
      }
    };
    let read = Arc::new(read);

    *kept = Some((Instant::now() + lasts, Arc::clone(&read)));

    read
  }

  async fn ask_discovery(&self) -> Result<Discovery, String> {
    let answer = self
      .client
      .get(self.engine_address("hosting/discovery"))
      .timeout(Duration::from_secs(10))
      .send()
      .await
      .and_then(reqwest::Response::error_for_status)
      .map_err(|why| why.to_string())?;
    let text = answer.text().await.map_err(|why| why.to_string())?;

    Discovery::read(&text)
  }
}

/// The moment a kept file was last written, as the engine is told it and hands it back when it saves: the second
/// it was kept, its fraction drawn from the version its place keeps, so a file written anew within one second, or
/// at its place without this service, reads as changed all the same.
pub fn modified_time(kept_ms: i64, version: &str) -> Result<String, String> {
  let digest = Sha256::digest(version.as_bytes());
  let fraction = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000_000;

  DateTime::from_timestamp(kept_ms.div_euclid(1000), fraction)
    .map(|moment| moment.to_rfc3339_opts(SecondsFormat::Nanos, true))
    .ok_or_else(|| format!("the kept time {kept_ms} ms is no moment a date reads"))
}

/// The path of one kept file's WOPI route.
pub fn wopi_path(document: i64, attachment: i64) -> String {
  format!("/wopi/documents/{document}/attachments/{attachment}")
}

/// The address the engine reaches the service at: the settings' callback, else the server's own listen address,
/// an unspecified one read as the loopback one.
pub fn callback(settings: &Settings) -> String {
  let named = settings.office.callback.trim().trim_end_matches('/');

  if !named.is_empty() {
    return named.to_owned();
  }

  format!("http://{}", crate::console::loopback(settings.server.listen))
}
