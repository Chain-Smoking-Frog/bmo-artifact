//! A document changed in place and followed (`docs/api.md`, "Documents" and "Events"; `docs/artifact.md`, "Filing a
//! document"): edits replace and put in words where they stand, all together or not at all, and read the
//! description and the references again; a reader who reads a document alone never edits it; one document's stream
//! tells its readers of its own changes alone, ends once it is let go of, and is not found by anyone else; a share
//! link's stream tells whoever holds the link the same, with no owner and no role, and ends once the link ends.

use crate::support;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use bmo_artifact::store::unit_shares;
use serde_json::{Value, json};
use support::accounts::Directory;
use support::service::{Answered, CALLER, CONSOLE_TOKEN, Service};

/// The company the units stand in.
const COMPANY: i64 = 1;
/// A unit of the company, which a document is shared with.
const TEAM: i64 = 2;
/// A unit under the team.
const PART: i64 = 3;
/// A unit beside the team, which reads nothing of the caller's.
const BESIDE: i64 = 4;

async fn service() -> Service {
  let directory = Arc::new(Directory::default());

  directory.unit(COMPANY, "Company", None);
  directory.unit(TEAM, "Team", Some(COMPANY));
  directory.unit(PART, "Part", Some(TEAM));
  directory.unit(BESIDE, "Beside", Some(COMPANY));
  directory.place(CALLER, COMPANY);

  Service::with_accounts(&directory.listening().await).await
}

async fn filed(service: &Service, body: &str) -> i64 {
  let made = service
    .call(
      Method::POST,
      "/documents",
      Some(json!({ "kind": "record", "title": "Morning report", "body": body, "actorName": "tester", "labels": {} })),
    )
    .await;

  assert_eq!(made.status, StatusCode::CREATED, "{}", made.json());

  made.json()["id"].as_i64().expect("an id")
}

async fn content(service: &Service, id: i64) -> String {
  String::from_utf8(service.call(Method::GET, &format!("/documents/{id}/content"), None).await.bytes)
    .expect("the content is text")
}

async fn edit(service: &Service, id: i64, edits: Value, headers: &[(&str, &str)]) -> Answered {
  service
    .call_with(
      Method::POST,
      &format!("/documents/{id}/edits"),
      Some(json!({ "edits": edits })),
      headers,
    )
    .await
}

fn refused(answered: &Answered, status: StatusCode, words: &str) {
  assert_eq!(answered.status, status, "{}", answered.json());
  assert!(
    answered.json()["error"].as_str().is_some_and(|error| error.contains(words)),
    "{words}: {}",
    answered.json()
  );
}

#[tokio::test]
async fn edits_change_the_words_where_they_stand_and_read_the_description_and_references_again() {
  let service = service().await;
  let id = filed(&service, "First words.\n\nSecond words.\n\nThird words.").await;
  let changed = edit(
    &service,
    id,
    json!([
      { "op": "replace", "find": "First words.", "with": "Opening words, see [one](https://one.example/)." },
      { "op": "insertAfter", "anchor": "Second words.", "text": "\n\n![A chart](chart.png)" },
      { "op": "insertBefore", "anchor": "Third words.", "text": "Before the third. " },
      { "op": "append", "text": "\n\nLast words." },
    ]),
    &[],
  )
  .await;

  assert_eq!(changed.status, StatusCode::OK, "{}", changed.json());
  assert_eq!(changed.json()["id"], id);
  assert_eq!(changed.json()["title"], "Morning report");
  assert!(
    changed.json()["description"]
      .as_str()
      .is_some_and(|description| description.starts_with("Opening words")),
    "{}",
    changed.json()
  );
  assert_eq!(
    content(&service, id).await,
    "Opening words, see [one](https://one.example/).\n\nSecond words.\n\n![A chart](chart.png)\n\nBefore the third. \
     Third words.\n\nLast words."
  );
  assert_eq!(
    service.call(Method::GET, &format!("/documents/{id}/references"), None).await.json()["items"][0]["url"],
    "https://one.example/"
  );
}

#[tokio::test]
async fn edits_are_made_all_together_or_not_at_all() {
  let service = service().await;
  let id = filed(&service, "Again. And again.").await;
  let before = content(&service, id).await;
  let made = |edits: Value| edit(&service, id, edits, &[]);

  refused(
    &made(
      json!([{ "op": "append", "text": " More." }, { "op": "replace", "find": "Absent.", "with": "x" }]),
    )
    .await,
    StatusCode::CONFLICT,
    "edit 2: find stands nowhere",
  );
  refused(
    &made(json!([{ "op": "insertAfter", "anchor": "gain.", "text": "x" }])).await,
    StatusCode::CONFLICT,
    "edit 1: anchor stands more than once",
  );
  refused(
    &made(json!([{ "op": "replace", "find": "", "with": "x" }])).await,
    StatusCode::BAD_REQUEST,
    "edit 1: find is empty",
  );
  refused(&made(json!([])).await, StatusCode::BAD_REQUEST, "edits is empty");
  refused(
    &made(json!([{ "op": "replace", "find": "Again. And again.", "with": "" }])).await,
    StatusCode::BAD_REQUEST,
    "empty",
  );
  assert_eq!(made(json!([{ "op": "move", "text": "x" }])).await.status, StatusCode::BAD_REQUEST);

  assert_eq!(content(&service, id).await, before);
}

#[tokio::test]
async fn a_reader_who_reads_a_document_alone_never_edits_it_and_nobody_else_finds_it() {
  let service = service().await;
  let id = filed(&service, "Words.").await;
  let db = service.standing.db().expect("the database");
  let more = json!([{ "op": "append", "text": " More." }]);

  unit_shares::add(db, id, &[TEAM], 0).await.expect("the unit share is kept");

  let shared = edit(&service, id, more.clone(), &[("owner-unit", &PART.to_string())]).await;
  let stranger = edit(&service, id, more.clone(), &[("owner-unit", &BESIDE.to_string())]).await;

  assert_eq!((shared.status, stranger.status), (StatusCode::FORBIDDEN, StatusCode::NOT_FOUND));
  assert_eq!(edit(&service, id + 100, more, &[]).await.status, StatusCode::NOT_FOUND);
  assert_eq!(content(&service, id).await, "Words.");
}

// The next event a stream sends, its keep-alive comments passed over; none once it ended.
async fn told(stream: &mut axum::body::BodyDataStream) -> Option<Value> {
  use futures_util::StreamExt;

  while let Some(chunk) = stream.next().await {
    let text = String::from_utf8_lossy(&chunk.expect("a frame")).into_owned();

    if let Some(data) = text.lines().find_map(|line| line.strip_prefix("data: ")) {
      return Some(serde_json::from_str(data).expect("an event's data is JSON"));
    }
  }

  None
}

#[tokio::test]
async fn a_documents_stream_tells_its_readers_of_its_own_changes_and_ends_once_it_is_let_go_of() {
  let service = service().await;
  let id = filed(&service, "Words.").await;
  let other = filed(&service, "Other words.").await;
  let db = service.standing.db().expect("the database");
  let part = PART.to_string();

  unit_shares::add(db, id, &[TEAM], 0).await.expect("the unit share is kept");

  let path = format!("/documents/{id}/events?after=0");
  let (status, mut owned) = service.opened(&path, &[]).await;
  let (_, mut shared) = service.opened(&path, &[("owner-unit", &part)]).await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(
    service
      .call_with(Method::GET, &path, None, &[("owner-unit", &BESIDE.to_string())])
      .await
      .status,
    StatusCode::NOT_FOUND
  );

  let created = told(&mut owned).await.expect("the filing is told");

  assert_eq!((&created["kind"], &created["data"]["id"]), (&json!("document.created"), &json!(id)));

  // The other document's change is never told; this one's is, as each reader reads the document now.
  edit(&service, other, json!([{ "op": "append", "text": " More." }]), &[]).await;
  edit(&service, id, json!([{ "op": "append", "text": " More." }]), &[]).await;

  let changed = told(&mut owned).await.expect("the change is told");

  assert_eq!(changed["kind"], "document.changed");
  assert_eq!(changed["data"]["description"], "Words. More.");
  assert!(changed["data"].get("permission").is_none(), "{changed}");

  let created = told(&mut shared).await.expect("the filing is told");
  let changed = told(&mut shared).await.expect("the change is told");

  assert_eq!(
    (&created["kind"], &changed["kind"]),
    (&json!("document.created"), &json!("document.changed"))
  );
  assert_eq!(changed["data"]["permission"], "read");

  assert_eq!(
    service.call(Method::DELETE, &format!("/documents/{id}"), None).await.status,
    StatusCode::NO_CONTENT
  );

  assert_eq!(told(&mut owned).await.expect("the removal is told")["kind"], "document.deleted");
  assert_eq!(told(&mut owned).await, None);
  assert_eq!(told(&mut shared).await.expect("the removal is told")["kind"], "document.deleted");
  assert_eq!(told(&mut shared).await, None);
}

#[tokio::test]
async fn a_documents_stream_opened_with_no_cursor_starts_at_what_comes_next() {
  let service = service().await;
  let id = filed(&service, "Words.").await;
  let (_, mut stream) = service.opened(&format!("/documents/{id}/events"), &[]).await;

  edit(&service, id, json!([{ "op": "append", "text": " More." }]), &[]).await;

  assert_eq!(told(&mut stream).await.expect("the change is told")["kind"], "document.changed");
}

#[tokio::test]
async fn the_console_follows_a_document_its_reader_reads() {
  let service = service().await;
  let id = filed(&service, "Words.").await;
  let reader = [("owner-role", "member"), ("owner-key", CALLER)];
  let (status, mut stream) = service
    .opened_by(CONSOLE_TOKEN, &format!("/documents/{id}/events?after=0"), &reader)
    .await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(told(&mut stream).await.expect("the filing is told")["kind"], "document.created");
}

#[tokio::test]
async fn a_share_links_stream_tells_its_holder_of_the_documents_changes_and_ends_with_the_link() {
  let service = service().await;
  let id = filed(&service, "Words.").await;
  let other = filed(&service, "Other words.").await;
  let made = service.call(Method::POST, "/shares", Some(json!({ "documentId": id }))).await;
  let token = made.json()["token"].as_str().expect("a token").to_owned();
  let path = format!("/shares/{token}/events");

  // Whoever serves the page relays the stream as every share read, with no owner key and no role.
  let (status, mut held) = service.opened_by(CONSOLE_TOKEN, &path, &[]).await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(
    service.opened_by(CONSOLE_TOKEN, "/shares/never-made/events", &[]).await.0,
    StatusCode::NOT_FOUND
  );

  edit(&service, other, json!([{ "op": "append", "text": " More." }]), &[]).await;
  edit(&service, id, json!([{ "op": "append", "text": " More." }]), &[]).await;

  let changed = told(&mut held).await.expect("the change is told");

  assert_eq!((&changed["kind"], &changed["data"]["id"]), (&json!("document.changed"), &json!(id)));
  assert_eq!(changed["data"]["description"], "Words. More.");

  assert_eq!(
    service.call(Method::DELETE, &format!("/shares/{token}"), None).await.status,
    StatusCode::NO_CONTENT
  );

  assert_eq!(told(&mut held).await, None);
  assert_eq!(service.opened_by(CONSOLE_TOKEN, &path, &[]).await.0, StatusCode::GONE);
}
