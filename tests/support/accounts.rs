//! A stand-in account service, listening on a port of the test's own: the reads this service makes of it
//! (`docs/api.md`, "What this service calls"), answered from the units, their pictures, the users and the
//! administrators the test places, behind the account service's bearer token; and the relations, written, removed,
//! checked and listed as the account service decides them, owning counted as editing and editing as viewing, a
//! unit's relation reaching the people of the units below it, and a platform administrator viewing, editing and
//! administering everything.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post, put};
use bmo_web_client::{
  CallerAnswer, CallerCheck, DesignedRelation, DesignedRelations, Relation, RelationAnswers,
  RelationChecks, RelationObjects, RelationObjectsAsk, Unit, UnitRef, UserUnit, UserView,
};
use serde_json::json;

/// The token the stand-in takes as its bearer.
pub const ACCOUNTS_TOKEN: &str = "accounts-token";

/// A unit's picture: its bytes, their type and the moment it was set.
#[derive(Clone)]
struct Picture {
  bytes: Vec<u8>,
  kind: String,
  moment: String,
}

/// The units and users the stand-in answers, which a test places and moves.
#[derive(Default)]
pub struct Directory {
  /// Each unit's name and parent, none for a company.
  units: Mutex<HashMap<i64, (String, Option<i64>)>>,
  /// Each unit's picture that keeps one.
  pictures: Mutex<HashMap<i64, Picture>>,
  /// The unit each user stands in.
  users: Mutex<HashMap<String, i64>>,
  /// The users who are the platform administrator.
  administrators: Mutex<HashSet<String>>,
  /// The full name each user that has one goes by.
  full_names: Mutex<HashMap<String, String>>,
  /// The relations written, each (object, relation, subject).
  relations: Mutex<BTreeSet<(String, String, String)>>,
  /// The moment each relation written that ends stops holding, in epoch milliseconds.
  expiries: Mutex<HashMap<(String, String, String), i64>>,
  /// The namespace each key a unit calls under belongs to.
  keys: Mutex<HashMap<String, String>>,
  /// The statuses the next declarations are answered with, in order; one standing past them is accepted.
  declaring: Mutex<VecDeque<u16>>,
  /// The declarations accepted, each under the namespace of its key.
  declared: Mutex<Vec<(String, Vec<DesignedRelation>)>>,
  /// Every key a call carried in `Caller-Key`, in order.
  carried: Mutex<Vec<String>>,
  /// Whether the checks of relations are answered 503, as by an account service that is down.
  failing: AtomicBool,
}

/// The object whose `admin` relation is the platform administrator's standing.
const PLATFORM: &str = "platform:root";

// The relations that grant `relation`: owning counts as editing and viewing, editing as viewing.
fn implying(relation: &str) -> &'static [&'static str] {
  match relation {
    "viewer" => &["viewer", "editor", "owner"],
    "editor" => &["editor", "owner"],
    "owner" => &["owner"],
    "admin" => &["admin"],
    "act_for" => &["act_for"],
    _ => &[],
  }
}

impl Directory {
  /// A unit placed under `parent`, or a company where none is given.
  pub fn unit(&self, id: i64, name: &str, parent: Option<i64>) {
    self.units.lock().expect("the units").insert(id, (name.to_owned(), parent));
  }

  /// A picture `unit` keeps, set at `moment`, replacing the one it kept.
  pub fn picture(&self, unit: i64, bytes: &[u8], kind: &str, moment: &str) {
    let picture = Picture {
      bytes: bytes.to_vec(),
      kind: kind.to_owned(),
      moment: moment.to_owned(),
    };

    self.pictures.lock().expect("the pictures").insert(unit, picture);
  }

  // The address of `unit`'s picture as the account service carries it, none where it keeps none.
  fn picture_address(&self, unit: i64) -> Option<String> {
    let pictures = self.pictures.lock().expect("the pictures");

    pictures.get(&unit).map(|picture| format!("/units/{unit}/picture?v={}", picture.moment))
  }

  /// A user standing in `unit`, moved there where they stood elsewhere.
  pub fn place(&self, user: &str, unit: i64) {
    self.users.lock().expect("the users").insert(user.to_owned(), unit);
  }

  /// A user the account service answers is the platform administrator.
  pub fn full_name(&self, user: &str, name: &str) {
    self.full_names.lock().expect("the full names").insert(user.to_owned(), name.to_owned());
  }

  pub fn administrator(&self, user: &str) {
    self.administrators.lock().expect("the administrators").insert(user.to_owned());
  }

  /// The relations written so far, each (object, relation, subject), in order.
  pub fn relations(&self) -> Vec<(String, String, String)> {
    self.relations.lock().expect("the relations").iter().cloned().collect()
  }

  /// A relation taken away as the account service takes one, outside the service under test.
  pub fn forget(&self, subject: &str, relation: &str, object: &str) {
    self.relations.lock().expect("the relations").remove(&(
      object.to_owned(),
      relation.to_owned(),
      subject.to_owned(),
    ));
  }

  /// A key the account service knows as the unit `namespace`'s own.
  pub fn key(&self, key: &str, namespace: &str) {
    self.keys.lock().expect("the keys").insert(key.to_owned(), namespace.to_owned());
  }

  /// The statuses the next declarations are answered with, in order.
  pub fn decline(&self, statuses: &[u16]) {
    self.declaring.lock().expect("the statuses").extend(statuses.iter().copied());
  }

  /// Makes the checks of relations fail, or answer again.
  pub fn fail_checks(&self, failing: bool) {
    self.failing.store(failing, Ordering::SeqCst);
  }

  /// The declarations accepted, each the namespace of the key it came under and its lines.
  pub fn declarations(&self) -> Vec<(String, Vec<DesignedRelation>)> {
    self.declared.lock().expect("the declarations").clone()
  }

  /// Every key a call carried in `Caller-Key`, in order.
  pub fn carried(&self) -> Vec<String> {
    self.carried.lock().expect("the keys carried").clone()
  }

  /// The moment a relation written stops holding, in epoch milliseconds, none where it never does.
  pub fn expiry(&self, subject: &str, relation: &str, object: &str) -> Option<i64> {
    self
      .expiries
      .lock()
      .expect("the expiries")
      .get(&(object.to_owned(), relation.to_owned(), subject.to_owned()))
      .copied()
  }

  /// A relation written as the account service writes one, outside the service under test.
  pub fn relate(&self, subject: &str, relation: &str, object: &str) {
    self.relations.lock().expect("the relations").insert((
      object.to_owned(),
      relation.to_owned(),
      subject.to_owned(),
    ));
  }

  // Whether `subject` names a user or a unit by its number. The stand-in writes a relation for any such subject,
  // placed or not, so a test files as any account or unit without placing it first.
  fn stands(subject: &str) -> bool {
    match subject.split_once(':') {
      Some(("user" | "unit", id)) => id.parse::<i64>().is_ok(),
      Some(("link", hash)) => hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()),
      _ => false,
    }
  }

  // What `subject` is checked as: a user as themselves and every unit from their own up to their company, a unit as
  // itself and every unit above it.
  fn keys(&self, subject: &str) -> Vec<String> {
    let (mut keys, unit) = match subject.split_once(':') {
      Some(("user", user)) => {
        (vec![subject.to_owned()], self.users.lock().expect("the users").get(user).copied())
      }
      Some(("unit", unit)) => (vec![subject.to_owned()], unit.parse().ok()),
      Some(("link" | "service", _)) => (vec![subject.to_owned()], None),
      _ => (Vec::new(), None),
    };

    if let Some(path) = unit.and_then(|unit| self.path(unit)) {
      let above = path.iter().map(|unit| format!("unit:{}", unit.id));

      keys.extend(above.filter(|key| key != subject));
    }

    keys
  }

  // Whether `subject` is a platform administrator.
  fn superuser(&self, subject: &str) -> bool {
    subject
      .strip_prefix("user:")
      .is_some_and(|user| self.administrators.lock().expect("the administrators").contains(user))
  }

  // Whether `subject` holds `relation` on `object`, as the account service answers it.
  fn holds(&self, subject: &str, relation: &str, object: &str) -> bool {
    if ["admin", "editor", "viewer"].contains(&relation) && self.superuser(subject) {
      return true;
    }

    let keys = self.keys(subject);
    let granting = implying(relation);
    // A relation given on the object standing for a kind holds on every object of it.
    let kind = object.rsplit_once(':').map(|(kind, _)| format!("{kind}:*"));
    let now = chrono::Utc::now().timestamp_millis();

    self.relations.lock().expect("the relations").iter().any(|(on, held, by)| {
      let ends = self.expiry(by, held, on);

      (on == object || Some(on) == kind.as_ref())
        && granting.contains(&held.as_str())
        && keys.contains(by)
        && ends.is_none_or(|ends| ends > now)
    })
  }

  // The units from the company down to `unit`, none where it does not stand.
  fn path(&self, unit: i64) -> Option<Vec<UnitRef>> {
    let units = self.units.lock().expect("the units");
    let mut path = Vec::new();
    let mut at = Some(unit);

    while let Some(id) = at {
      let (name, parent) = units.get(&id)?;

      path.push(UnitRef {
        id,
        name: name.clone(),
        picture: None,
      });
      at = *parent;
    }

    path.reverse();
    Some(path)
  }

  // The units standing directly under `unit`, by number.
  fn children(&self, unit: i64) -> Vec<UnitRef> {
    let units = self.units.lock().expect("the units");
    let mut children: Vec<UnitRef> = units
      .iter()
      .filter(|(_, (_, parent))| *parent == Some(unit))
      .map(|(id, (name, _))| UnitRef {
        id: *id,
        name: name.clone(),
        picture: None,
      })
      .collect();

    children.sort_by_key(|child| child.id);
    children
  }

  /// The stand-in listening on a port of its own until the test ends; its address.
  pub async fn listening(self: &Arc<Self>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    let router = Router::new()
      .route("/users/{user}", get(user_view))
      .route("/users/{user}/unit", get(user_unit))
      .route("/units/{unit}", get(unit))
      .route("/units/{unit}/picture", get(unit_picture))
      .with_state(Arc::clone(self))
      .merge(self.relation_routes());

    tokio::spawn(async move { axum::serve(listener, router).await });
    address
  }

  /// The relation routes alone, for a stand-in of the account service a test builds around other reads.
  pub fn relation_routes(self: &Arc<Self>) -> Router {
    Router::new()
      .route("/relations", put(write_relation).delete(remove_relation))
      .route("/relations/checks", post(check_relations))
      .route("/relations/designed", put(declare_relations))
      .route("/callers/check", post(check_caller))
      .route("/relations/objects", post(relation_objects))
      .with_state(Arc::clone(self))
  }
}

fn refused(status: StatusCode, code: &str) -> Response {
  (status, Json(json!({ "code": code, "error": code }))).into_response()
}

fn admitted(headers: &HeaderMap) -> bool {
  headers.get("authorization").and_then(|value| value.to_str().ok())
    == Some(format!("Bearer {ACCOUNTS_TOKEN}").as_str())
}

async fn user_unit(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Path(user): Path<String>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  let standing = directory.users.lock().expect("the users").get(&user).copied();
  let Some(path) = standing.and_then(|unit| directory.path(unit)) else {
    return refused(StatusCode::NOT_FOUND, "not-found");
  };

  Json(UserUnit {
    user,
    unit: path.last().cloned().expect("a unit"),
    company: path.first().cloned().expect("a company"),
    path,
  })
  .into_response()
}

async fn user_view(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Path(user): Path<String>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  let administrator = directory.administrators.lock().expect("the administrators").contains(&user);
  let placed = directory.users.lock().expect("the users").contains_key(&user);

  if !administrator && !placed {
    return refused(StatusCode::NOT_FOUND, "not-found");
  }

  Json(UserView {
    name: format!("user-{user}"),
    full_name: directory
      .full_names
      .lock()
      .expect("the full names")
      .get(&user)
      .cloned()
      .unwrap_or_default(),
    user,
    administrator,
    senders: Vec::new(),
  })
  .into_response()
}

async fn unit(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Path(unit): Path<i64>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  let Some(path) = directory.path(unit) else {
    return refused(StatusCode::NOT_FOUND, "not-found");
  };
  let parent = directory.units.lock().expect("the units").get(&unit).and_then(|(_, parent)| *parent);

  Json(Unit {
    id: unit,
    name: path.last().map(|unit| unit.name.clone()).unwrap_or_default(),
    parent,
    company: path.first().cloned().expect("a company"),
    path,
    children: directory.children(unit),
    heads: Vec::new(),
    members: Vec::new(),
    picture: directory.picture_address(unit),
  })
  .into_response()
}

async fn unit_picture(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Path(unit): Path<i64>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  let kept = directory.pictures.lock().expect("the pictures").get(&unit).cloned();

  match kept {
    Some(picture) => ([(header::CONTENT_TYPE, picture.kind)], picture.bytes).into_response(),
    None => refused(StatusCode::NOT_FOUND, "not-found"),
  }
}

// What a call carried in `Caller-Key`, written down.
fn carried(directory: &Directory, headers: &HeaderMap) {
  if let Some(key) = headers.get("caller-key").and_then(|value| value.to_str().ok()) {
    directory.carried.lock().expect("the keys carried").push(key.to_owned());
  }
}

async fn write_relation(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Json(asked): Json<Relation>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  carried(&directory, &headers);

  if asked.object == PLATFORM {
    return refused(StatusCode::FORBIDDEN, "forbidden");
  }

  if !Directory::stands(&asked.subject) {
    return refused(StatusCode::NOT_FOUND, "not-found");
  }

  directory.relate(&asked.subject, &asked.relation, &asked.object);

  if let Some(ends) = asked.expires_at {
    directory
      .expiries
      .lock()
      .expect("the expiries")
      .insert((asked.object, asked.relation, asked.subject), ends);
  }

  StatusCode::NO_CONTENT.into_response()
}

async fn remove_relation(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Json(asked): Json<Relation>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  directory
    .relations
    .lock()
    .expect("the relations")
    .remove(&(asked.object, asked.relation, asked.subject));
  StatusCode::NO_CONTENT.into_response()
}

async fn check_relations(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Json(asked): Json<RelationChecks>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  if directory.failing.load(Ordering::SeqCst) {
    return refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
  }

  let allowed = asked
    .checks
    .iter()
    .map(|check| directory.holds(&check.subject, &check.relation, &check.object))
    .collect();

  Json(RelationAnswers { allowed }).into_response()
}

async fn relation_objects(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Json(asked): Json<RelationObjectsAsk>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  if ["admin", "editor", "viewer"].contains(&asked.relation.as_str()) && directory.superuser(&asked.subject)
  {
    return Json(RelationObjects {
      every: true,
      objects: Vec::new(),
    })
    .into_response();
  }

  let prefix = format!("{}:", asked.kind);
  let named: BTreeSet<String> = directory
    .relations
    .lock()
    .expect("the relations")
    .iter()
    .filter(|(object, _, _)| object.starts_with(&prefix))
    .map(|(object, _, _)| object.clone())
    .collect();
  let objects = named
    .into_iter()
    .filter(|object| directory.holds(&asked.subject, &asked.relation, object))
    .collect();

  Json(RelationObjects {
    every: false,
    objects,
  })
  .into_response()
}

async fn declare_relations(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Json(asked): Json<DesignedRelations>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  carried(&directory, &headers);

  let key = headers.get("caller-key").and_then(|value| value.to_str().ok()).unwrap_or_default();
  let namespace = directory.keys.lock().expect("the keys").get(key).cloned();
  let Some(namespace) = namespace else {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  };

  if let Some(status) = directory.declaring.lock().expect("the statuses").pop_front() {
    return refused(StatusCode::from_u16(status).expect("a status"), "declined");
  }

  directory.declared.lock().expect("the declarations").push((namespace, asked.relations));
  StatusCode::NO_CONTENT.into_response()
}

async fn check_caller(
  State(directory): State<Arc<Directory>>,
  headers: HeaderMap,
  Json(asked): Json<CallerCheck>,
) -> Response {
  if !admitted(&headers) {
    return refused(StatusCode::UNAUTHORIZED, "unauthorized");
  }

  let caller = directory.keys.lock().expect("the keys").get(&asked.key).cloned();
  // A line for `service:*` holds for every registered unit, never to act for one.
  let holds = caller.as_ref().is_some_and(|namespace| {
    directory.holds(&format!("service:{namespace}"), &asked.relation, &asked.object)
      || asked.relation != "act_for" && directory.holds("service:*", &asked.relation, &asked.object)
  });

  Json(CallerAnswer { caller, holds }).into_response()
}
