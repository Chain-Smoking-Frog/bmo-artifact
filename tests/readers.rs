//! The readers a call on the service's token names (`docs/api.md`, "Readers"; `docs/artifact.md`, "Owners"): a call
//! naming no owner reads what a live link opens and nothing else and files and changes nothing; a unit reader files
//! its unit's documents, reaches them wholly and reads what is shared with its unit or a unit above it; the people of
//! the unit reach its documents as the account service's relations answer; a call naming both owners is refused, the
//! console's token never acts for a unit, and the routes that reach every document are the administrator's alone.

use crate::support;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use bmo_artifact::store::unit_shares;
use serde_json::{Value, json};
use support::accounts::Directory;
use support::service::{CALLER, CONSOLE_TOKEN, Service};

/// The company the units stand in.
const COMPANY: i64 = 1;
/// A unit of the company.
const TEAM: i64 = 2;
/// A unit under the team, which the unit reader is.
const PART: i64 = 3;
/// A unit beside the team.
const BESIDE: i64 = 4;
/// Another company.
const ELSEWHERE: i64 = 9;
/// An account standing in the part.
const MEMBER: &str = "11";
/// An account of another company.
const OUTSIDER: &str = "12";

// The service over a company's tree, the administrator `CALLER` and the accounts placed in it.
async fn service() -> Service {
  let directory = Arc::new(Directory::default());

  directory.unit(COMPANY, "Company", None);
  directory.unit(TEAM, "Team", Some(COMPANY));
  directory.unit(PART, "Part", Some(TEAM));
  directory.unit(BESIDE, "Beside", Some(COMPANY));
  directory.unit(ELSEWHERE, "Elsewhere", None);
  directory.place(CALLER, COMPANY);
  directory.administrator(CALLER);
  directory.place(MEMBER, PART);
  directory.place(OUTSIDER, ELSEWHERE);

  Service::with_accounts(&directory.listening().await).await
}

fn record(title: &str) -> Value {
  json!({ "kind": "record", "title": title, "body": "Words.", "actorName": "tester", "labels": {} })
}

// A document filed by a caller naming the owner the headers name.
async fn filed(service: &Service, title: &str, owner: (&str, &str)) -> i64 {
  let made = service.call_with(Method::POST, "/documents", Some(record(title)), &[owner]).await;

  assert_eq!(made.status, StatusCode::CREATED, "{}", made.json());

  made.json()["id"].as_i64().expect("an id")
}

fn ids(page: &Value) -> Vec<i64> {
  page["items"]
    .as_array()
    .expect("items")
    .iter()
    .filter_map(|item| item["id"].as_i64())
    .collect()
}

fn refused_for_no_owner(answered: &support::service::Answered, what: &str) {
  assert_eq!(answered.status, StatusCode::FORBIDDEN, "{what}");
  assert!(
    answered.json()["error"].as_str().is_some_and(|error| error.contains("names no owner")),
    "{what}: {}",
    answered.json()
  );
}

#[tokio::test]
async fn a_call_naming_no_owner_reads_what_a_live_link_opens_alone_and_files_and_changes_nothing() {
  let service = service().await;
  let shared = filed(&service, "Shared", ("owner-key", CALLER)).await;
  let kept = filed(&service, "Kept", ("owner-key", CALLER)).await;
  let ended = filed(&service, "Ended", ("owner-key", CALLER)).await;

  service.call(Method::POST, "/shares", Some(json!({ "documentId": shared }))).await;
  service.call(Method::POST, "/shares", Some(json!({ "documentId": ended }))).await;
  // A link whose time has passed opens nothing, whether or not it was swept yet.
  service
    .scratch
    .run(
      r#"UPDATE "web_search_shares" SET "expires_at" = 1 WHERE "search_id" = $1"#,
      vec![ended.into()],
    )
    .await;

  let read = service.call_naming_no_owner(Method::GET, &format!("/documents/{shared}"), None).await;

  assert_eq!(read.status, StatusCode::OK);
  assert_eq!(read.json()["permission"], "read");
  assert_eq!(
    service
      .call_naming_no_owner(Method::GET, &format!("/documents/{shared}/content"), None)
      .await
      .status,
    StatusCode::OK
  );

  for unread in [kept, ended] {
    let absent = service.call_naming_no_owner(Method::GET, &format!("/documents/{unread}"), None).await;

    assert_eq!(absent.status, StatusCode::NOT_FOUND, "{unread}");
  }

  let listed = service.call_naming_no_owner(Method::GET, "/documents", None).await.json();

  assert_eq!(ids(&listed), [shared]);

  let path = format!("/documents/{shared}");

  for (method, route, body) in [
    (Method::POST, "/documents".to_owned(), Some(record("Mine"))),
    (Method::POST, "/publications".to_owned(), Some(record("Mine"))),
    (
      Method::POST,
      "/imports".to_owned(),
      Some(json!({ "url": "https://pages.invalid/a", "actorName": "tester" })),
    ),
    (Method::PATCH, path.clone(), Some(json!({ "title": "Changed", "labels": {} }))),
    (Method::DELETE, path.clone(), None),
    (Method::POST, "/shares".to_owned(), Some(json!({ "documentId": shared }))),
    (Method::POST, format!("{path}/units"), Some(json!({ "units": [TEAM] }))),
  ] {
    let what = format!("{method} {route}");

    refused_for_no_owner(&service.call_naming_no_owner(method, &route, body).await, &what);
  }

  assert_eq!(service.call(Method::GET, &path, None).await.json()["title"], "Shared");
}

#[tokio::test]
async fn a_call_naming_no_owner_reads_nothing_a_link_with_a_password_opens() {
  let service = service().await;
  let shared = filed(&service, "Shared", ("owner-key", CALLER)).await;
  let guarded = filed(&service, "Guarded", ("owner-key", CALLER)).await;

  service.call(Method::POST, "/shares", Some(json!({ "documentId": shared }))).await;
  service
    .call(
      Method::POST,
      "/shares",
      Some(json!({ "documentId": guarded, "password": "open-sesame" })),
    )
    .await;

  assert_eq!(
    ids(&service.call_naming_no_owner(Method::GET, "/documents", None).await.json()),
    [shared]
  );

  for path in [format!("/documents/{guarded}"), format!("/documents/{guarded}/content")] {
    assert_eq!(
      service.call_naming_no_owner(Method::GET, &path, None).await.status,
      StatusCode::NOT_FOUND,
      "{path}"
    );
  }
}

#[tokio::test]
async fn a_unit_files_and_owns_its_documents_and_reads_what_is_shared_with_a_unit_above_it() {
  let service = service().await;
  let part = ("owner-unit", "3");
  let ours = filed(&service, "Ours", part).await;
  let read = service
    .call_with(Method::GET, &format!("/documents/{ours}"), None, &[part])
    .await
    .json();

  assert_eq!((&read["ownerUnit"], &read["owner"]), (&json!(PART), &Value::Null), "{read}");
  assert!(read.get("permission").is_none(), "the unit reaches its own wholly: {read}");

  let changed = service
    .call_with(
      Method::PATCH,
      &format!("/documents/{ours}"),
      Some(json!({ "title": "Ours, changed", "labels": {} })),
      &[part],
    )
    .await;

  assert_eq!(changed.status, StatusCode::OK, "{}", changed.json());

  // Its documents stay within its company: a unit of it is taken, one of another company refused.
  let units = format!("/documents/{ours}/units");
  let within = service
    .call_with(Method::POST, &units, Some(json!({ "units": [BESIDE] })), &[part])
    .await;
  let outside = service
    .call_with(Method::POST, &units, Some(json!({ "units": [ELSEWHERE] })), &[part])
    .await;

  assert_eq!(within.status, StatusCode::OK, "{}", within.json());
  assert_eq!(outside.json()["code"], "other-company");

  // A document shared with the team above it reads to it alone; one shared beside it, and one of nobody's, not at all.
  let above = filed(&service, "Above", ("owner-key", CALLER)).await;
  let beside = filed(&service, "Beside", ("owner-key", CALLER)).await;
  let db = service.standing.db().await.expect("the database");

  unit_shares::add(db, above, &[TEAM], 0).await.expect("the unit share is kept");
  unit_shares::add(db, beside, &[BESIDE], 0).await.expect("the unit share is kept");

  let listed = service.call_with(Method::GET, "/documents", None, &[part]).await.json();

  assert_eq!(ids(&listed), [above, ours]);
  assert_eq!(listed["items"][0]["permission"], "read");

  let rewrite = service
    .call_with(
      Method::PATCH,
      &format!("/documents/{above}"),
      Some(json!({ "title": "x", "labels": {} })),
      &[part],
    )
    .await;

  assert_eq!(rewrite.status, StatusCode::FORBIDDEN);
  assert_eq!(
    service
      .call_with(Method::GET, &format!("/documents/{beside}"), None, &[part])
      .await
      .status,
    StatusCode::NOT_FOUND
  );

  // The unit's own member and the administrator reach the unit's document wholly; one of another company does not.
  for account in [CALLER, MEMBER] {
    let read = service
      .call_with(Method::GET, &format!("/documents/{ours}"), None, &[("owner-key", account)])
      .await;

    assert_eq!(read.status, StatusCode::OK, "{account}");
    assert!(read.json().get("permission").is_none(), "{account}: {}", read.json());
  }

  let absent = service
    .call_with(Method::GET, &format!("/documents/{ours}"), None, &[("owner-key", OUTSIDER)])
    .await;

  assert_eq!(absent.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_call_naming_both_owners_or_a_key_of_no_number_is_refused_and_the_console_never_acts_for_a_unit()
{
  let service = service().await;
  let ours = filed(&service, "Ours", ("owner-unit", "3")).await;

  for headers in [
    [("owner-key", MEMBER), ("owner-unit", "3")],
    [("owner-unit", "three"), ("owner-role", "member")],
    [("owner-key", "seven"), ("owner-role", "member")],
  ] {
    let refused = service.call_with(Method::GET, "/documents", None, &headers).await;

    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{headers:?}");
  }

  let console = service
    .call_by(
      Some(CONSOLE_TOKEN),
      Method::GET,
      &format!("/documents/{ours}"),
      None,
      &[("owner-role", "member"), ("owner-key", OUTSIDER), ("owner-unit", "3")],
    )
    .await;

  assert_eq!(console.status, StatusCode::NOT_FOUND, "the console reads for its account alone");

  let keyless_console = service
    .call_by(
      Some(CONSOLE_TOKEN),
      Method::GET,
      &format!("/documents/{ours}"),
      None,
      &[("owner-role", "member"), ("owner-unit", "3")],
    )
    .await;

  assert_eq!(
    keyless_console.status,
    StatusCode::NOT_FOUND,
    "a unit named on the console is passed over"
  );
}

#[tokio::test]
async fn the_routes_that_reach_every_document_are_the_administrators_alone() {
  let service = service().await;

  for path in ["/events?limit=1", "/scopes/anything"] {
    let nobody = service.call_naming_no_owner(Method::GET, path, None).await;
    let unit = service.call_with(Method::GET, path, None, &[("owner-unit", "3")]).await;
    let administrator = service.call_with(Method::GET, path, None, &[("accept", "application/json")]).await;

    assert_eq!((nobody.status, unit.status), (StatusCode::FORBIDDEN, StatusCode::FORBIDDEN), "{path}");
    assert_ne!(administrator.status, StatusCode::FORBIDDEN, "{path}");
  }
}
