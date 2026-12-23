//! Who calls the service and how it is judged (`docs/api.md`, "Callers"; `docs/artifact.md`, "Links"): the relations
//! its design declares, a unit's key asked of the account service as the route's relation, the right to act for an
//! account or a unit, and a link judged by the account service.

use crate::support;

use std::sync::Arc;
use std::time::Duration;

use axum::http::{Method, StatusCode};
use bmo_artifact::accounts::Accounts;
use bmo_artifact::designed::{self, declare, declared, key_under, lines};
use bmo_artifact::links;
use bmo_artifact::settings;
use sea_orm::ConnectionTrait;
use serde_json::json;
use support::accounts::{ACCOUNTS_TOKEN, Directory};
use support::service::{CONSOLE_TOKEN, Service, TOKEN};

/// The key the service itself calls the account service under.
const OWN_KEY: &str = "artifact-key";
/// A key of a unit that calls the document routes.
const CALLER_KEY: &str = "agency-key";
/// A key of the console, calling as a unit.
const WEB_KEY: &str = "web-key";

/// The subjects a declared line may name besides an object of a service.
const SUBJECTS: [&str; 3] = ["public:anyone", "user:*", "system:root"];
const RELATIONS: [&str; 6] = ["owner", "editor", "viewer", "member", "admin", "act_for"];
/// What an object standing for a whole kind takes.
const KIND_WIDE: [&str; 4] = ["viewer", "editor", "member", "act_for"];

async fn standing_for(directory: &Arc<Directory>) -> Service {
  Service::with_key(directory, OWN_KEY).await
}

fn directory_with_keys() -> Arc<Directory> {
  let directory = Arc::new(Directory::default());

  directory.key(CALLER_KEY, "agency");
  directory.key(WEB_KEY, "web");
  directory
}

async fn call(
  service: &Service,
  key: Option<&str>,
  method: Method,
  uri: &str,
  headers: &[(&str, &str)],
) -> StatusCode {
  service.call_by(key, method, uri, None, headers).await.status
}

// What the declaration says.

#[test]
fn every_line_of_the_declaration_stands_in_this_services_namespace_under_a_subject_of_a_known_kind() {
  let relations = declared().expect("the declaration reads");

  assert!(!relations.is_empty());

  for line in &relations {
    // What it asks on another's object the account service judges (bmo-app-sdk's docs/attach.md).
    if !line.object.starts_with("artifact/") {
      assert_eq!(line.subject, "service:artifact", "{}", line.object);
      continue;
    }
    // A line opened to a slot names the slot's facet as its subject.
    if ["common/", "agency/", "receiver/", "approved:"]
      .iter()
      .any(|slot| line.subject.starts_with(slot))
    {
      continue;
    }

    let (namespace, rest) = line.object.split_once('/').expect("an object of a service");
    let (kind, id) = rest.split_once(':').expect("a kind and an id");

    assert_eq!(namespace, "artifact", "{line:?}");
    assert!(
      [namespace, kind].iter().all(|part| {
        !part.is_empty()
          && part
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte))
      }),
      "{line:?}"
    );
    assert!(!id.is_empty(), "{line:?}");
    assert!(RELATIONS.contains(&line.relation.as_str()), "{line:?}");
    assert!(id != "*" || KIND_WIDE.contains(&line.relation.as_str()), "{line:?}");
    assert!(
      line.subject.starts_with("service:") && line.subject.len() > "service:".len()
        || SUBJECTS.contains(&line.subject.as_str()),
      "{line:?}"
    );
    assert!(!line.why.trim().is_empty(), "{line:?}");
  }
}

#[test]
fn the_declaration_names_the_callers_the_routes_judge() {
  let relations = declared().expect("the declaration reads");
  let holds = |subject: &str, relation: &str, object: &str| {
    relations.iter().any(|line| {
      (line.subject.as_str(), line.relation.as_str(), line.object.as_str()) == (subject, relation, object)
    })
  };

  assert!(holds("service:web", "viewer", designed::SCREENS));
  assert!(holds("service:web", "editor", designed::SCREENS));
  assert!(holds("service:web", "act_for", &designed::people()));
  assert!(holds("service:agency", "editor", &designed::documents()));
  assert!(holds("service:agency", "act_for", &designed::people()));
  // Every caller that names an organisation unit in Owner-Unit acts for it under its own key.
  for caller in ["agency", "research", "voice", "paint", "news"] {
    assert!(holds(&format!("service:{caller}"), "act_for", "artifact/unit:*"), "{caller}");
  }
  assert!(holds("service:testbed", "viewer", designed::HEALTH));
}

#[test]
fn a_line_missing_a_field_or_naming_another_is_refused() {
  assert!(
    lines("[[relation]]\nsubject = \"service:a\"\nrelation = \"viewer\"\nobject = \"artifact/x:*\"\n")
      .is_err()
  );
  assert!(
    lines(
      "[[relation]]\nsubject = \"service:a\"\nrelation = \"viewer\"\nobject = \"artifact/x:*\"\nwhy = \"w\"\nextra = 1\n"
    )
    .is_err()
  );
}

#[test]
fn the_key_is_read_from_the_identity_folder_of_the_data_root() {
  let root = tempfile::tempdir().expect("a data root");

  assert!(key_under(root.path()).is_err());

  std::fs::create_dir_all(root.path().join("env/identity")).expect("the folder");
  std::fs::write(root.path().join("env/identity/artifact.token"), "  \n").expect("an empty key");

  assert!(key_under(root.path()).is_err());

  std::fs::write(root.path().join("env/identity/artifact.token"), "a-key\n").expect("a key");

  assert_eq!(key_under(root.path()).as_deref(), Ok("a-key"));
}

// Declaring.

fn accounts_at(address: &str) -> Accounts {
  Accounts::of(&settings::Accounts {
    address: address.to_owned(),
    token: ACCOUNTS_TOKEN.to_owned(),
  })
  .with_key(OWN_KEY)
}

#[tokio::test(start_paused = true)]
async fn the_declaration_is_asked_again_where_the_account_service_does_not_answer_and_made_under_the_key() {
  let directory = directory_with_keys();

  directory.key(OWN_KEY, "artifact");
  directory.decline(&[503, 500]);

  let address = directory.listening().await;

  declare(&accounts_at(&address), declared().expect("the lines"), Duration::from_secs(5))
    .await
    .expect("it is declared once the service answers");

  let made = directory.declarations();

  assert_eq!(made.len(), 1);
  assert_eq!(made[0].0, "artifact");
  assert_eq!(made[0].1, declared().expect("the lines"));
}

#[tokio::test(start_paused = true)]
async fn a_refused_declaration_is_not_asked_again() {
  let directory = directory_with_keys();

  directory.key(OWN_KEY, "artifact");
  directory.decline(&[400]);

  let address = directory.listening().await;
  let refused =
    declare(&accounts_at(&address), declared().expect("the lines"), Duration::from_secs(5)).await;

  assert!(refused.is_err());
  assert!(directory.declarations().is_empty());
}

#[tokio::test]
async fn nothing_is_declared_where_no_account_service_is_named() {
  let accounts = Accounts::of(&settings::Accounts::default());

  declare(&accounts, declared().expect("the lines"), Duration::from_secs(5))
    .await
    .expect("nothing to do");
}

// A key asked of the account service.

#[tokio::test]
async fn a_key_the_account_service_answers_holds_nothing_is_refused_403_and_a_call_with_none_401() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;

  directory.relate("service:agency", "viewer", "artifact/health:root");

  assert_eq!(
    call(&service, Some(CALLER_KEY), Method::GET, "/documents", &[("owner-key", "5")]).await,
    StatusCode::FORBIDDEN
  );
  assert_eq!(
    call(&service, Some("no-such-key"), Method::GET, "/documents", &[]).await,
    StatusCode::FORBIDDEN
  );
  assert_eq!(call(&service, None, Method::GET, "/documents", &[]).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_declared_key_reaches_the_routes_its_relations_ask_acting_only_for_whom_it_may() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;

  directory.relate("service:agency", "viewer", "artifact/document:*");
  directory.relate("service:agency", "act_for", "artifact/user:*");

  let asked = |method: Method, headers: &'static [(&'static str, &'static str)]| {
    let service = &service;

    async move { call(service, Some(CALLER_KEY), method, "/documents", headers).await }
  };

  // It reads for an account it may act for.
  assert_eq!(asked(Method::GET, &[("owner-key", "5")]).await, StatusCode::OK);
  // A read asks `viewer`, and a write asks `editor`, which it does not hold.
  assert_eq!(asked(Method::POST, &[("owner-key", "5")]).await, StatusCode::FORBIDDEN);
  // It holds no right to act for a unit.
  assert_eq!(asked(Method::GET, &[("owner-unit", "7")]).await, StatusCode::FORBIDDEN);

  directory.relate("service:agency", "act_for", "artifact/unit:*");

  assert_eq!(asked(Method::GET, &[("owner-unit", "7")]).await, StatusCode::OK);

  // Naming no one it acts for, it reads only what a link opens, and holds nothing else by itself.
  assert_eq!(asked(Method::GET, &[]).await, StatusCode::OK);
  assert_eq!(
    service.call_by(Some(CALLER_KEY), Method::GET, "/documents", None, &[]).await.json()["items"],
    json!([])
  );
}

#[tokio::test]
async fn the_project_units_declared_lines_reach_the_source_reads_and_write_nothing() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let reader = [("owner-key", "5")];

  directory.key("project-key", "project");
  for line in declared().unwrap().iter().filter(|line| line.subject == "service:project") {
    directory.relate(&line.subject, &line.relation, &line.object);
  }

  let find = call(&service, Some("project-key"), Method::GET, "/project-source/find", &reader).await;
  let resolve = service
    .call_by(
      Some("project-key"),
      Method::POST,
      "/project-source/resolve",
      Some(json!({ "refs": [] })),
      &reader,
    )
    .await
    .status;

  assert_eq!((find, resolve), (StatusCode::OK, StatusCode::OK));
  assert_eq!(
    call(&service, Some("project-key"), Method::POST, "/documents", &reader).await,
    StatusCode::FORBIDDEN
  );
}

#[tokio::test]
async fn any_registered_units_key_reads_the_named_readers_documents_under_links_and_nothing_else() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;

  // A unit no line of the declaration names.
  directory.key("unnamed-key", "unnamed");
  for line in declared().unwrap().iter().filter(|line| line.subject == "service:*") {
    directory.relate(&line.subject, &line.relation, &line.object);
  }

  let filed = |owner: &'static str| {
    let service = &service;
    let document = json!({ "kind": "record", "title": "Launch plan", "body": "Words.", "actorName": "tester", "labels": {} });

    async move {
      service.filed(document, &[("owner-key", owner)]).await["id"]
        .as_i64()
        .expect("an id")
        .to_string()
    }
  };
  let mine = filed("5").await;
  let theirs = filed("6").await;
  let reader = [("owner-key", "5")];
  let asked = |method: Method, uri: String, body: Option<serde_json::Value>| {
    let service = &service;

    async move { service.call_by(Some("unnamed-key"), method, &uri, body, &[("owner-key", "5")]).await }
  };

  let found = asked(Method::GET, "/links/find?kind=artifact".to_owned(), None).await.json();
  let resolved = asked(Method::POST, "/links/resolve".to_owned(), Some(json!({ "refs": [mine, theirs] })))
    .await
    .json();

  assert_eq!(found["items"].as_array().expect("items").len(), 1);
  assert_eq!(found["items"][0]["ref"], mine.as_str());
  assert_eq!(resolved["items"][0]["state"], "ok");
  assert_eq!(resolved["items"][1]["state"], "refused");
  assert_eq!(asked(Method::GET, format!("/links/read?ref={mine}"), None).await.status, StatusCode::OK);
  assert_eq!(
    asked(Method::GET, format!("/links/read?ref={theirs}"), None).await.status,
    StatusCode::NOT_FOUND
  );

  let find = "/links/find";

  for (key, headers) in [
    ("no-such-key", &reader[..]),
    ("unnamed-key", &[][..]),
    ("unnamed-key", &[("owner-key", "five")][..]),
    ("unnamed-key", &[("owner-unit", "7")][..]),
  ] {
    assert_eq!(
      call(&service, Some(key), Method::GET, find, headers).await,
      StatusCode::FORBIDDEN,
      "{headers:?}"
    );
  }

  for path in ["/documents", "/project-source/find"] {
    assert_eq!(
      call(&service, Some("unnamed-key"), Method::GET, path, &reader).await,
      StatusCode::FORBIDDEN,
      "{path}"
    );
  }
}

#[test]
fn the_attachment_offers_the_documents_as_a_kind_with_a_tab() {
  let offer = bmo_artifact::attach::offer().expect("every language holds its words");

  assert!(offer.name.contains_key("en"));
  assert_eq!(offer.links.len(), 1);
  assert_eq!((offer.links[0].kind.as_str(), offer.links[0].tab), ("artifact", true));
}

#[tokio::test]
async fn a_key_may_not_act_for_an_account_it_holds_no_right_for() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;

  directory.relate("service:agency", "viewer", "artifact/document:*");
  directory.relate("service:agency", "act_for", "artifact/user:5");

  assert_eq!(
    call(&service, Some(CALLER_KEY), Method::GET, "/documents", &[("owner-key", "5")]).await,
    StatusCode::OK
  );
  assert_eq!(
    call(&service, Some(CALLER_KEY), Method::GET, "/documents", &[("owner-key", "6")]).await,
    StatusCode::FORBIDDEN
  );
}

#[tokio::test]
async fn the_health_route_alone_is_open_to_a_key_holding_the_health_relation() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;

  directory.key("testbed-key", "testbed");
  directory.relate("service:testbed", "viewer", "artifact/health:root");

  assert_eq!(call(&service, Some("testbed-key"), Method::GET, "/health", &[]).await, StatusCode::OK);
  assert_eq!(
    call(&service, Some("testbed-key"), Method::GET, "/documents", &[]).await,
    StatusCode::FORBIDDEN
  );
}

#[tokio::test]
async fn the_console_by_a_key_is_the_consoles_under_the_faces_guard_and_never_reaches_a_closed_route() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;

  directory.relate("service:web", "viewer", designed::SCREENS);
  directory.relate("service:web", "act_for", "artifact/user:*");

  let role = [("owner-key", "5"), ("owner-role", "member")];

  assert_eq!(call(&service, Some(WEB_KEY), Method::GET, "/documents", &role).await, StatusCode::OK);
  // The face's guard holds the key to the role the manifest asks.
  assert_eq!(
    call(&service, Some(WEB_KEY), Method::GET, "/documents", &[("owner-key", "5")]).await,
    StatusCode::FORBIDDEN
  );
  // A route the screens do not use is closed to the console.
  assert_eq!(
    call(&service, Some(WEB_KEY), Method::GET, "/events", &role).await,
    StatusCode::FORBIDDEN
  );
  // A write asks `editor`, which it does not hold.
  assert_eq!(
    call(&service, Some(WEB_KEY), Method::POST, "/shares", &role).await,
    StatusCode::FORBIDDEN
  );
}

#[tokio::test]
async fn the_old_tokens_are_still_taken_beside_keys() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;

  assert_eq!(
    call(&service, Some(TOKEN), Method::GET, "/documents", &[("owner-key", "5")]).await,
    StatusCode::OK
  );
  assert_eq!(
    call(
      &service,
      Some(CONSOLE_TOKEN),
      Method::GET,
      "/documents",
      &[("owner-key", "5"), ("owner-role", "member")]
    )
    .await,
    StatusCode::OK
  );
}

#[tokio::test]
async fn a_key_the_account_service_does_not_answer_for_is_refused_never_allowed() {
  let service = Service::with_accounts("http://127.0.0.1:1").await;

  assert_eq!(
    call(&service, Some("some-key"), Method::GET, "/documents", &[]).await,
    StatusCode::BAD_GATEWAY
  );
}

#[tokio::test]
async fn what_the_service_writes_to_the_account_service_carries_its_key() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let made = service
    .call(
      Method::POST,
      "/documents",
      Some(
        json!({ "kind": "record", "title": "Own", "body": "Words.", "actorName": "tester", "labels": {} }),
      ),
    )
    .await;

  assert_eq!(made.status, StatusCode::CREATED, "{}", made.json());

  // The next decision writes the owner's relation.
  service.call(Method::GET, "/documents", None).await;

  assert!(directory.carried().iter().all(|key| key == OWN_KEY));
  assert!(!directory.carried().is_empty());
}

// A link judged by the account service.

async fn filed(service: &Service) -> i64 {
  service
    .call(
      Method::POST,
      "/documents",
      Some(json!({ "kind": "record", "title": "Linked", "body": "Words.", "actorName": "tester", "labels": {} })),
    )
    .await
    .json()["id"]
    .as_i64()
    .expect("an id")
}

#[tokio::test]
async fn a_share_link_is_written_with_its_end_and_judged_as_a_link_on_every_read() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let id = filed(&service).await;
  let ends = 4_102_444_800_000_i64;
  let made = service
    .call(Method::POST, "/shares", Some(json!({ "documentId": id, "expiresAt": ends })))
    .await;
  let token = made.json()["token"].as_str().expect("a token").to_owned();
  let subject = links::subject(&token);
  let object = format!("artifact/document:{id}");

  assert_eq!(subject.len(), "link:".len() + 64);
  assert!(directory.relations().contains(&(object.clone(), "viewer".to_owned(), subject.clone())));
  assert_eq!(directory.expiry(&subject, "viewer", &object), Some(ends));

  let read = |path: String| {
    let service = &service;

    async move { service.call_by(Some(CONSOLE_TOKEN), Method::GET, &path, None, &[]).await.status }
  };

  assert_eq!(read(format!("/shares/{token}/document")).await, StatusCode::OK);

  // The account service no longer holds the link, so it opens nothing, though its row stands.
  directory.forget(&subject, "viewer", &object);

  assert_eq!(read(format!("/shares/{token}/document")).await, StatusCode::NOT_FOUND);
  assert_eq!(read(format!("/shares/{token}")).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_call_naming_no_owner_reads_a_linked_document_as_its_link_is_judged() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let id = filed(&service).await;
  let token =
    service.call(Method::POST, "/shares", Some(json!({ "documentId": id }))).await.json()["token"]
      .as_str()
      .expect("a token")
      .to_owned();
  let read = || async {
    service
      .call_naming_no_owner(Method::GET, &format!("/documents/{id}"), None)
      .await
      .status
  };

  assert_eq!(read().await, StatusCode::OK);

  directory.forget(&links::subject(&token), "viewer", &format!("artifact/document:{id}"));

  assert_eq!(read().await, StatusCode::NOT_FOUND);
}

// A call naming no owner lists as the links of the documents are judged.

async fn linked(service: &Service, title: &str) -> (i64, String) {
  let id = service
    .call(
      Method::POST,
      "/documents",
      Some(
        json!({ "kind": "record", "title": title, "body": "Words.", "actorName": "tester", "labels": {} }),
      ),
    )
    .await
    .json()["id"]
    .as_i64()
    .expect("an id");
  let token =
    service.call(Method::POST, "/shares", Some(json!({ "documentId": id }))).await.json()["token"]
      .as_str()
      .expect("a token")
      .to_owned();

  (id, token)
}

async fn listed(service: &Service, path: &str, key: &str) -> Vec<i64> {
  let answer = service.call_naming_no_owner(Method::GET, path, None).await;

  assert_eq!(answer.status, StatusCode::OK, "{path}");

  answer.json()["items"]
    .as_array()
    .expect("items")
    .iter()
    .map(|item| item[key].as_i64().expect("a number"))
    .collect()
}

#[tokio::test]
async fn a_call_naming_no_owner_lists_only_the_documents_whose_link_the_account_service_holds() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let (first, _) = linked(&service, "First").await;
  let (second, token) = linked(&service, "Second").await;

  assert_eq!(listed(&service, "/documents", "id").await.len(), 2);

  // The second link is no longer one the account service holds, though its row stands.
  directory.forget(&links::subject(&token), "viewer", &format!("artifact/document:{second}"));

  assert_eq!(listed(&service, "/documents", "id").await, vec![first]);
  assert_eq!(listed(&service, "/shares", "documentId").await, vec![first]);
  assert_eq!(
    service.call_naming_no_owner(Method::GET, "/documents", None).await.json()["items"][0]["permission"],
    "read"
  );
}

#[tokio::test]
async fn a_link_the_account_service_holds_on_another_document_lists_nothing() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let (id, token) = linked(&service, "Linked").await;
  let other = id + 1_000;

  directory.forget(&links::subject(&token), "viewer", &format!("artifact/document:{id}"));
  directory.relate(&links::subject(&token), "viewer", &format!("artifact/document:{other}"));

  assert!(listed(&service, "/documents", "id").await.is_empty());
  assert!(listed(&service, "/shares", "documentId").await.is_empty());
}

#[tokio::test]
async fn a_link_that_has_ended_lists_nothing() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let (id, token) = linked(&service, "Ending").await;

  assert_eq!(listed(&service, "/documents", "id").await, vec![id]);

  // The account service ends the link's tuple while the row still stands.
  links::issued(&service.standing, &token, "viewer", id, 1).await.expect("written");

  assert!(listed(&service, "/documents", "id").await.is_empty());
  assert!(listed(&service, "/shares", "documentId").await.is_empty());
}

#[tokio::test]
async fn a_call_naming_no_owner_is_refused_where_the_account_service_does_not_answer_a_listing() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let (id, _) = linked(&service, "Linked").await;

  assert_eq!(listed(&service, "/documents", "id").await, vec![id]);

  directory.fail_checks(true);

  for path in ["/documents", "/shares", "/label-values?key=x", "/document-reads"] {
    let answer = service.call_naming_no_owner(Method::GET, path, None).await;

    assert_eq!(answer.status, StatusCode::BAD_GATEWAY, "{path}");
  }
}

#[tokio::test]
async fn a_service_naming_no_account_service_lists_what_a_live_link_opens_by_its_row() {
  let service = Service::with_accounts("").await;

  for (title, token) in [("Linked", "l".repeat(32)), ("Alone", String::new())] {
    let id = service
      .scratch
      .count(
        r#"INSERT INTO "searches" ("query", "title", "document", "started_depth", "status", "started_at", "documented", "kind")
           VALUES ($1, $1, 'file.md', 'search', 'done', 1700000000, 1, 'record') RETURNING "id""#,
        vec![title.into()],
      )
      .await;

    if !token.is_empty() {
      service
        .scratch
        .run(
          r#"INSERT INTO "web_search_shares" ("share_token", "search_id", "created_by", "created_at")
             VALUES ($1, $2, '', 1)"#,
          vec![token.into(), id.into()],
        )
        .await;
    }
  }

  let titles = service.call_naming_no_owner(Method::GET, "/documents", None).await.json()["items"]
    .as_array()
    .expect("items")
    .iter()
    .map(|item| item["title"].as_str().expect("a title").to_owned())
    .collect::<Vec<_>>();

  assert_eq!(titles, ["Linked"]);
}

#[tokio::test]
async fn a_link_made_before_its_relation_stood_is_written_at_its_first_use() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let id = filed(&service).await;
  let token =
    service.call(Method::POST, "/shares", Some(json!({ "documentId": id }))).await.json()["token"]
      .as_str()
      .expect("a token")
      .to_owned();
  let (object, subject) = (format!("artifact/document:{id}"), links::subject(&token));

  // As though the link predated the relations: neither the account service nor the record of what was written
  // holds it.
  directory.forget(&subject, "viewer", &object);
  service
    .scratch
    .db()
    .execute_unprepared(&format!(r#"DELETE FROM "artifact_relation_writes" WHERE "subject" = '{subject}'"#))
    .await
    .expect("the record");

  let read = service
    .call_by(Some(CONSOLE_TOKEN), Method::GET, &format!("/shares/{token}/document"), None, &[])
    .await;

  assert_eq!(read.status, StatusCode::OK);
  assert!(directory.relations().contains(&(object, "viewer".to_owned(), subject)));
}

#[tokio::test]
async fn a_token_issued_for_a_page_or_a_file_is_written_as_a_link_and_judged_on_use() {
  let directory = directory_with_keys();
  let service = standing_for(&directory).await;
  let id = filed(&service).await;
  let token = service.standing.readings.issue(id, bmo_artifact::readings::now_seconds());
  let object = format!("artifact/document:{id}");

  // Not written: the account service holds no such link.
  assert!(!links::holds(&service.standing, &token, "viewer", id).await.expect("asked"));

  links::issued(&service.standing, &token, "viewer", id, bmo_artifact::readings::now_seconds() + 60)
    .await
    .expect("written");

  assert!(links::holds(&service.standing, &token, "viewer", id).await.expect("asked"));
  assert!(!links::holds(&service.standing, &token, "editor", id).await.expect("asked"));
  assert!(directory.relations().contains(&(object, "viewer".to_owned(), links::subject(&token))));
}

#[tokio::test]
async fn a_service_naming_no_account_service_takes_a_token_by_its_own_check_alone() {
  let service = Service::with_accounts("").await;

  assert!(links::holds(&service.standing, "any-token", "viewer", 1).await.expect("taken"));
  assert_eq!(links::issued(&service.standing, "any-token", "viewer", 1, 1).await, Ok(()));
  // A bearer that is none of the settings' tokens is no key either, and is refused 401.
  assert_eq!(
    call(&service, Some("some-key"), Method::GET, "/documents", &[]).await,
    StatusCode::UNAUTHORIZED
  );
}
