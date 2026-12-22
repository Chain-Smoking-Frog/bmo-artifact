//! Routes, the calls they answer, their refusals, and the router the server stands them on, behind the
//! bearer token every call presents, the console face's guard and the reach each route gives the console's
//! (`docs/api.md`, "The wire" and "The console").

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRequestParts, MatchedPath, Query, RawPathParams, Request, State};
use axum::http::{Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{MethodFilter, MethodRouter};
use bmo_console_face::{ConsoleFace, OWNER_KEY_HEADER};
use schemars::generate::SchemaGenerator;
use sea_orm::DatabaseConnection;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use tokio::sync::{Mutex, watch};

use crate::accounts::Accounts;
use crate::console;
use crate::designed::{self, relation_for};
use crate::documents::preview::PreviewCache;
use crate::events::Publisher;
use crate::office::{Office, OfficeError};
use crate::places::Places;
use crate::player::Player;
use crate::plumbing::openapi::Operation;
use crate::plumbing::refusal::Refusal;
use crate::pool::Archive;
use crate::reader::{ExplorerReader, PageReader};
use crate::readings::ReadingKey;
use crate::settings::Settings;
use crate::share_passes::{Attempts, PassKey};
use crate::signing::NoServiceToken;
use crate::wire::OWNER_UNIT_HEADER;
use crate::wording::{Wording, WordingError};

pub use inventory;

/// How far the console's token reaches a route (`docs/api.md`, "The console").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleReach {
  /// Not at all: the screens do not use the route.
  Closed,
  /// With no role and no owner key: a share read or the share head the manifest names.
  Open,
  /// As a screen's call, under the role and the owner key the console face's guard holds it to.
  Screen,
}

impl ConsoleReach {
  /// The word the OpenAPI document states it by.
  pub fn word(self) -> &'static str {
    match self {
      Self::Closed => "closed",
      Self::Open => "open",
      Self::Screen => "screen",
    }
  }

  /// Whether the console's token may be refused 403 on the route: where the screens do not use it, or under
  /// the role and the owner key.
  pub fn forbids_console(self) -> bool {
    matches!(self, Self::Closed | Self::Screen)
  }
}

/// What lets a call reach a route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
  /// One of the settings' tokens, or the key of a unit the account service answers holds the relation the route
  /// asks, as the bearer, past the console face's guard.
  Bearer,
  /// A token of the route's own, which the route reads itself: the office engine's calls for a file
  /// (`docs/api.md`, "Office files"). The bearer and the console face's guard stand aside.
  Own,
}

/// Whose token or key a call presents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Credential {
  /// The service's token, or the key of a unit holding a relation on the documents, which reaches every route.
  Service,
  /// The console's token, or the key of a unit holding a relation on the screens, relaying for a reader.
  Console,
}

/// One route the server answers, registered beside its answer with `bmo_artifact::route!`.
pub trait Route: Send + Sync + 'static {
  const METHOD: Method;
  /// The path, in the router's own syntax: `/documents/{documentId}`.
  const PATH: &'static str;
  /// How far the console's token reaches it; a route the screens do not use is closed to it.
  const CONSOLE: ConsoleReach = ConsoleReach::Closed;
  /// What lets a call reach it: the bearer, unless the route reads a token of its own.
  const ADMISSION: Admission = Admission::Bearer;
  /// Whether it only reads under a method that writes: a unit's key is then asked `viewer`.
  const READS: bool = false;
  /// Whether it is a linked read: a unit's key is judged on the linked reads alone, never on acting for its reader.
  const LINK_READ: bool = false;

  fn answer(&self, call: Call) -> impl Future<Output = Result<Response, Refused>> + Send;

  /// The route as the OpenAPI document states it.
  fn operation(&self, generator: &mut SchemaGenerator) -> Operation;
}

type Answering<'a> = Pin<Box<dyn Future<Output = Result<Response, Refused>> + Send + 'a>>;

/// A route as the router holds it, whatever its type.
pub trait Answers: Send + Sync {
  fn method(&self) -> Method;
  fn path(&self) -> &'static str;
  fn console(&self) -> ConsoleReach;
  fn admission(&self) -> Admission;
  fn reads(&self) -> bool;
  fn link_read(&self) -> bool;
  fn answer(&self, call: Call) -> Answering<'_>;
  fn operation(&self, generator: &mut SchemaGenerator) -> Operation;
}

impl<R: Route> Answers for R {
  fn method(&self) -> Method {
    R::METHOD
  }

  fn path(&self) -> &'static str {
    R::PATH
  }

  fn console(&self) -> ConsoleReach {
    R::CONSOLE
  }

  fn admission(&self) -> Admission {
    R::ADMISSION
  }

  fn reads(&self) -> bool {
    R::READS
  }

  fn link_read(&self) -> bool {
    R::LINK_READ
  }

  fn answer(&self, call: Call) -> Answering<'_> {
    Box::pin(Route::answer(self, call))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Route::operation(self, generator)
  }
}

/// One registered route.
pub struct Registered(pub &'static dyn Answers);

inventory::collect!(Registered);

/// Registers a route with the server: `bmo_artifact::route!(ReadDocument);`
#[macro_export]
macro_rules! route {
  ($route:expr) => {
    $crate::plumbing::http::inventory::submit! { $crate::plumbing::http::Registered(&$route) }
  };
}

/// Every route linked into this binary.
pub fn routes() -> impl Iterator<Item = &'static dyn Answers> {
  inventory::iter::<Registered>.into_iter().map(|entry| entry.0)
}

/// A route's name as a caller writes it: its method and its path.
pub fn route_name(method: &Method, path: &str) -> String {
  format!("{method} {path}")
}

/// What is wrong with the routes linked in: two answers for one method and path would leave which one
/// answers to the order they were linked, so the server refuses to stand on any.
pub fn route_faults() -> Vec<String> {
  let mut seen = BTreeSet::new();

  routes()
    .map(|route| route_name(&route.method(), route.path()))
    .filter(|name| !seen.insert(name.clone()))
    .map(|name| format!("{name}: registered twice"))
    .collect()
}

/// A refusal: a status, and a body of `code` and `error` (`docs/api.md`, "Codes").
#[derive(Debug, PartialEq, Eq)]
pub struct Refused {
  pub status: StatusCode,
  /// The kebab-case code a caller matches on.
  pub code: String,
  /// The English sentence a person reads.
  pub error: String,
}

impl Refused {
  /// A refusal under the status and the code the route gives it.
  pub fn new(status: StatusCode, code: impl Into<String>, error: impl Into<String>) -> Self {
    Self {
      status,
      code: code.into(),
      error: error.into(),
    }
  }

  /// A request not in the shape the route takes.
  pub fn bad(error: impl Into<String>) -> Self {
    Refusal::bad(error).into()
  }
}

impl IntoResponse for Refused {
  fn into_response(self) -> Response {
    (self.status, Json(json!({ "code": self.code, "error": self.error }))).into_response()
  }
}

/// What the server stands on, which every call carries.
#[derive(Clone)]
pub struct Standing {
  pub settings: Settings,
  /// The database the settings name, opened on the first statement a route asks of it.
  pub archive: Archive,
  /// The document wording the settings name, read when the server starts.
  pub wording: Wording,
  /// Where the web is read: bmo-explorer's client; a test hands a reader of its own.
  pub reader: Arc<dyn PageReader>,
  /// The account service the settings name, where a reader's units and a share's company are asked.
  pub accounts: Accounts,
  /// Where documents' files are kept (`docs/artifact.md`, "Places").
  pub places: Places,
  /// The previews of the pages a document refers to, read through the reader and kept under the file root.
  pub previews: Arc<PreviewCache>,
  /// Where events are published.
  pub events: Publisher,
  /// The console face the settings' console stands on, built when the server starts: none where they name no
  /// console token, or why the face refused what it was handed.
  pub console: Result<Option<ConsoleFace>, String>,
  /// bmo-ui's audio player the settings' player folder holds, read when the server starts.
  pub player: Arc<Player>,
  /// The key reading tokens are signed with (`docs/artifact.md`, "Readings").
  pub readings: ReadingKey,
  /// The key passes to links with a password are signed with (`docs/artifact.md`, "Share links").
  pub passes: PassKey,
  /// The tries at each link's password, kept for this process.
  pub attempts: Arc<Attempts>,
  /// The office engine the settings name (`docs/artifact.md`, "Office files").
  pub office: Arc<Office>,
  // The server's stop, raised once when it is asked to end.
  stop: Arc<watch::Sender<bool>>,
  /// Held while the relations the documents call for are written to the account service, so one pass at a time
  /// reads what is written (`crate::relations`).
  pub relations: Arc<Mutex<()>>,
}

impl std::fmt::Debug for Standing {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter
      .debug_struct("Standing")
      .field("settings", &self.settings)
      .finish_non_exhaustive()
  }
}

/// Why the server could not stand on the settings it was handed.
#[derive(Debug, thiserror::Error)]
pub enum StandingError {
  #[error(transparent)]
  Wording(#[from] WordingError),
  #[error(transparent)]
  Token(#[from] NoServiceToken),
  #[error(transparent)]
  Office(#[from] OfficeError),
}

impl Standing {
  /// What the settings name, the web read through bmo-explorer's client, the account service called under `key`
  /// where one is given.
  pub fn new(settings: Settings, key: Option<&str>) -> Result<Self, StandingError> {
    let reader = Arc::new(ExplorerReader::open(&settings.explorer.data_root));

    Self::build(settings, reader, key)
  }

  /// What the settings name, the web read through `reader`, the account service called under `key` where one is
  /// given.
  pub fn build(
    settings: Settings,
    reader: Arc<dyn PageReader>,
    key: Option<&str>,
  ) -> Result<Self, StandingError> {
    let archive = Archive::new(settings.database.url.clone());
    let wording = Wording::read(settings.wording.file.as_deref())?;
    let previews = Arc::new(PreviewCache::new(settings.files.root.join("web-cache"), Arc::clone(&reader)));
    let player = Arc::new(Player::read(&settings.player.folder));
    let readings = ReadingKey::of(&settings.server.token)?;
    let passes = PassKey::of(&settings.server.token)?;
    let office = Arc::new(Office::new(&settings)?);
    let accounts = match key {
      Some(key) => Accounts::of(&settings.accounts).with_key(key),
      None => Accounts::of(&settings.accounts),
    };
    let console =
      console::face(&settings.console, &accounts, &settings.server.token).map_err(|why| why.to_string());
    let places = Places::new(&settings, &accounts, key);

    Ok(Self {
      settings,
      archive,
      wording,
      reader,
      accounts,
      places,
      previews,
      events: Publisher::default(),
      console,
      player,
      readings,
      passes,
      attempts: Arc::default(),
      office,
      stop: Arc::new(watch::channel(false).0),
      relations: Arc::default(),
    })
  }

  /// The console face, where one stands.
  pub fn face(&self) -> Option<&ConsoleFace> {
    self.console.as_ref().ok().and_then(Option::as_ref)
  }

  /// The server's stop raised: every stream open ends, so the shutdown waits for nothing that never ends.
  pub fn stop(&self) {
    self.stop.send_replace(true);
  }

  /// Ends once the server's stop is raised.
  pub fn stopped(&self) -> impl Future<Output = ()> + Send + 'static {
    let mut heard = self.stop.subscribe();

    async move {
      let _ = heard.wait_for(|raised| *raised).await;
    }
  }

  /// The database, opened on the first statement asked of it.
  pub fn db(&self) -> Result<&DatabaseConnection, Refused> {
    Ok(self.archive.db().map_err(Refusal::from)?)
  }
}

/// One request a route answers.
pub struct Call {
  pub request: Request,
  standing: Arc<Standing>,
}

/// The most a body read whole may carry: an attachment's ceiling in base64, and room beside it. A harness tool
/// that reads a file to send it is held to the same ceiling.
pub const BODY_LIMIT: usize = 96 * 1024 * 1024;

impl Call {
  pub fn new(request: Request, standing: Arc<Standing>) -> Self {
    Self { request, standing }
  }

  /// What the server stands on.
  pub fn standing(&self) -> &Standing {
    &self.standing
  }

  /// What the server stands on, shared, for work that outlives the call.
  pub fn shared(&self) -> Arc<Standing> {
    Arc::clone(&self.standing)
  }

  /// The parameters the route's path names, by name.
  pub async fn path_params(&mut self) -> Result<HashMap<String, String>, Refused> {
    let (mut parts, body) = std::mem::take(&mut self.request).into_parts();
    let read = RawPathParams::from_request_parts(&mut parts, &()).await;

    self.request = Request::from_parts(parts, body);

    let params = read.map_err(|why| Refused::bad(why.to_string()))?;

    Ok(params.iter().map(|(name, value)| (name.to_owned(), value.to_owned())).collect())
  }

  /// One path parameter as text.
  pub async fn path_text(&mut self, name: &str) -> Result<String, Refused> {
    self
      .path_params()
      .await?
      .remove(name)
      .ok_or_else(|| Refused::bad(format!("the path names no {name}")))
  }

  /// One path parameter as a member's id: a whole number.
  pub async fn path_id(&mut self, name: &str) -> Result<i64, Refused> {
    let text = self.path_text(name).await?;

    text
      .parse()
      .map_err(|_| Refused::bad(format!("{name} is a whole number, not {text:?}")))
  }

  /// One header's value, where it is given and reads as text.
  pub fn header(&self, name: &str) -> Option<String> {
    self
      .request
      .headers()
      .get(name)
      .and_then(|value| value.to_str().ok())
      .map(str::to_owned)
  }

  /// The query read as its type; a query not of that shape is refused.
  pub fn query<Asked: DeserializeOwned>(&self) -> Result<Asked, Refused> {
    Query::<Asked>::try_from_uri(self.request.uri())
      .map(|Query(asked)| asked)
      .map_err(|why| Refused::bad(format!("the query does not read: {}", why.body_text())))
  }

  /// The body read as its type; a body that is not JSON of that shape is refused, and one over the ceiling
  /// is too large. A route reads it once.
  pub async fn json<Sent: DeserializeOwned>(&mut self) -> Result<Sent, Refused> {
    let body = std::mem::take(self.request.body_mut());
    let bytes = axum::body::to_bytes(body, BODY_LIMIT)
      .await
      .map_err(|_| Refused::from(Refusal::too_large(format!("the body is over {BODY_LIMIT} bytes"))))?;

    serde_json::from_slice(&bytes).map_err(|why| Refused::bad(format!("the body does not read: {why}")))
  }
}

/// An answer: a member or a page as JSON under a status.
pub fn answer(status: StatusCode, body: &impl Serialize) -> Response {
  (status, Json(body)).into_response()
}

// A call's bearer, none where it presents none.
fn presented(request: &Request) -> Option<&str> {
  request
    .headers()
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .filter(|presented| !presented.is_empty())
}

// Whose of the settings' tokens a bearer is; an empty token lets nobody in by it, and the console's lets the
// console in only while a console face stands.
fn token_of(standing: &Standing, presented: &str) -> Option<Credential> {
  let settings = &standing.settings;
  let face_stands = standing.face().is_some();

  [
    (&settings.server.token, Credential::Service, true),
    (&settings.console.token, Credential::Console, face_stands),
  ]
  .into_iter()
  .find(|(token, _, admits)| *admits && !token.is_empty() && presented == token.as_str())
  .map(|(_, credential, _)| credential)
}

fn forbidden(error: &str) -> Refused {
  Refused::new(StatusCode::FORBIDDEN, "forbidden", error)
}

// The registered route a call matched.
fn route_of(request: &Request) -> Option<&'static dyn Answers> {
  let matched = request.extensions().get::<MatchedPath>().map(MatchedPath::as_str);

  routes().find(|route| route.method() == *request.method() && Some(route.path()) == matched)
}

// The relation a call asks of a unit's key: its method's, or `viewer` where the route it matched only reads.
fn relation_of(request: &Request) -> &'static str {
  if route_of(request).is_some_and(Answers::reads) {
    "viewer"
  } else {
    relation_for(request.method())
  }
}

// What a call says of itself that a key is judged by: the relation it asks and its path, and the account or the
// unit it names it acts for. Taken whole before the account service is asked, so nothing of the request is held
// across the asking.
struct Asked {
  relation: &'static str,
  path: String,
  /// The account named in `Owner-Key`, where it is a whole number; any other is the route's to refuse.
  account: Option<String>,
  /// The unit named in `Owner-Unit`, where it is a positive whole number.
  unit: Option<i64>,
  link_read: bool,
}

impl Asked {
  fn of(request: &Request) -> Self {
    let headers = request.headers();
    let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());

    Self {
      relation: relation_of(request),
      path: request.uri().path().to_owned(),
      account: text(OWNER_KEY_HEADER)
        .filter(|key| !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_digit()))
        .map(str::to_owned),
      unit: text(OWNER_UNIT_HEADER)
        .and_then(|unit| unit.trim().parse().ok())
        .filter(|unit| *unit > 0),
      link_read: route_of(request).is_some_and(Answers::link_read),
    }
  }
}

// A bearer that is no token of the settings, taken as the key of a unit: the credential of the first relation the
// account service answers it holds, the screens' for the console, the document routes' for a service, the health
// route's for the one route; and where the call names an account or a unit it acts for, that the unit holds the right
// to act for it. A key the account service does not know holds nothing and is refused 403.
async fn keyed(standing: &Standing, key: &str, asked: Asked) -> Result<Credential, Refused> {
  let accounts = &standing.accounts;
  // A linked read is the key's own to make, for whatever reader it names: the service decides what that reader sees.
  if asked.link_read {
    if !accounts.caller_holds(key, "viewer", designed::LINK_READS).await? {
      return Err(forbidden("the key holds no relation that reaches this route"));
    }

    return match asked.account {
      Some(_) => Ok(Credential::Service),
      None => Err(forbidden("a linked read names its reader in Owner-Key")),
    };
  }

  let relation = asked.relation;
  let documents = designed::documents();
  let mut classes = Vec::new();

  if asked.path == "/health" {
    classes.push((designed::HEALTH, Credential::Service));
  }

  if standing.face().is_some() {
    classes.push((designed::SCREENS, Credential::Console));
  }

  classes.push((documents.as_str(), Credential::Service));

  let mut admitted = None;

  for (object, credential) in classes {
    if accounts.caller_holds(key, relation, object).await? {
      admitted = Some(credential);
      break;
    }
  }

  let credential =
    admitted.ok_or_else(|| forbidden("the key holds no relation that reaches this route"))?;

  if let Some(account) = &asked.account
    && !accounts.caller_holds(key, "act_for", &designed::person(account)).await?
  {
    return Err(forbidden("the key may not act for the account the call names"));
  }

  // The console never acts for a unit: on it `Owner-Unit` is not read.
  if credential == Credential::Service
    && let Some(unit) = asked.unit
    && !accounts.caller_holds(key, "act_for", &designed::unit(unit)).await?
  {
    return Err(forbidden("the key may not act for the unit the call names"));
  }

  Ok(credential)
}

// Every call presents a bearer and is marked with whose it is: one of the settings' tokens, which stay accepted,
// or the key of a unit the account service answers holds the relation the call asks. A call presenting none is
// refused 401, and where an account service is named a bearer that is no token of the settings is asked of it as a
// key. The console's token while no face stands is such a token: it is refused 401 and never sent on as a key.
async fn bearer(State(standing): State<Arc<Standing>>, mut request: Request, next: Next) -> Response {
  let Some(presented) = presented(&request).map(str::to_owned) else {
    return unauthorized().into_response();
  };
  let may_be_key = standing.accounts.named() && presented != standing.settings.console.token;
  let credential = match token_of(&standing, &presented) {
    Some(credential) => Ok(credential),
    None if may_be_key => keyed(&standing, &presented, Asked::of(&request)).await,
    None => Err(unauthorized()),
  };

  match credential {
    Ok(credential) => {
      request.extensions_mut().insert(credential);
      next.run(request).await
    }
    Err(refused) => refused.into_response(),
  }
}

fn unauthorized() -> Refused {
  Refused::new(StatusCode::UNAUTHORIZED, "unauthorized", "the bearer token is missing or wrong")
}

// Whether a call reaches a route: the service's token reaches every one, the console's every one but those the
// screens do not use, past the console face's guard.
fn admitted(reach: ConsoleReach, request: &Request) -> Result<(), Refused> {
  if reach == ConsoleReach::Closed && request.extensions().get::<Credential>() == Some(&Credential::Console)
  {
    return Err(Refused::new(
      StatusCode::FORBIDDEN,
      "forbidden",
      "the console's token does not reach this route",
    ));
  }

  Ok(())
}

async fn no_route(request: Request) -> Response {
  Refused::new(
    StatusCode::NOT_FOUND,
    "no-route",
    format!("no route answers {} {}", request.method(), request.uri().path()),
  )
  .into_response()
}

/// The router answering every registered route behind the bearer token and the console face's guard, beside the
/// face's own routes, or what is wrong with the routes linked in.
pub fn router(standing: Standing) -> Result<Router, Vec<String>> {
  let faults = route_faults();

  if !faults.is_empty() {
    return Err(faults);
  }

  let mut by_path: BTreeMap<&'static str, MethodRouter<Arc<Standing>>> = BTreeMap::new();
  let mut own: BTreeMap<&'static str, MethodRouter<Arc<Standing>>> = BTreeMap::new();
  let mut faults = Vec::new();

  for route in routes() {
    let Ok(filter) = MethodFilter::try_from(route.method()) else {
      faults.push(format!("{}: the method cannot be routed", route_name(&route.method(), route.path())));
      continue;
    };
    let handler = move |State(standing): State<Arc<Standing>>, request: Request| async move {
      if let Err(refused) = admitted(route.console(), &request) {
        return refused.into_response();
      }

      route
        .answer(Call::new(request, standing))
        .await
        .unwrap_or_else(IntoResponse::into_response)
    };
    let paths = match route.admission() {
      Admission::Bearer => &mut by_path,
      Admission::Own => &mut own,
    };
    let methods = paths.remove(route.path()).unwrap_or_default();

    paths.insert(route.path(), methods.on(filter, handler));
  }

  if !faults.is_empty() {
    return Err(faults);
  }

  let face = standing.face().cloned();
  let standing = Arc::new(standing);
  let routes = by_path
    .into_iter()
    .fold(Router::new(), |router, (path, methods)| router.route(path, methods.fallback(no_route)));
  let routes = match &face {
    Some(face) => face.guard_screens(routes),
    None => routes,
  };
  let mut router = routes
    .fallback(no_route)
    .layer(middleware::from_fn_with_state(Arc::clone(&standing), bearer));

  // The face's routes stand behind its own guard alone, which takes the console's token, or the key of a unit
  // holding a relation on the screens, and no other bearer.
  if let Some(face) = &face {
    router = router.merge(face.router());
  }

  // A route reading a token of its own stands outside the bearer and the face's guard.
  router = own
    .into_iter()
    .fold(router, |router, (path, methods)| router.route(path, methods.fallback(no_route)));

  Ok(router.with_state(standing))
}
