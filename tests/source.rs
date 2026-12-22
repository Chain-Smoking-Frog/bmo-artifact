//! The service as a project's source (`docs/api.md`, "As a project's source"): the three reads answer the account
//! reader `Owner-Key` names, over the documents that reader reaches, and nothing for a call naming no reader.

use crate::support;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use support::service::Service;

async fn filed(service: &Service, title: &str, owner: &str) -> String {
  let document = json!({ "kind": "record", "title": title, "body": "The plan says ship.", "actorName": "tester", "labels": {} });

  service.filed(document, &[("owner-key", owner)]).await["id"]
    .as_i64()
    .expect("an id")
    .to_string()
}

#[tokio::test]
async fn a_reader_finds_resolves_and_reads_their_own_documents_and_nothing_of_anothers() {
  let service = Service::new().await;
  let mine = filed(&service, "Launch plan", "11").await;
  let theirs = filed(&service, "Launch secrets", "12").await;
  let reader = [("owner-key", "11")];

  let found = service
    .call_with(Method::GET, "/project-source/find?kind=artifact&q=launch", None, &reader)
    .await;
  let resolved = service
    .call_with(
      Method::POST,
      "/project-source/resolve",
      Some(json!({ "refs": [mine, theirs] })),
      &reader,
    )
    .await;
  let read = service
    .call_with(Method::GET, &format!("/project-source/read?ref={mine}"), None, &reader)
    .await;
  let unread = service
    .call_with(Method::GET, &format!("/project-source/read?ref={theirs}"), None, &reader)
    .await;
  let nobody = service
    .call_naming_no_owner(Method::GET, "/project-source/find?kind=artifact", None)
    .await;

  let refs: Vec<String> = found.json()["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|item| item["ref"].as_str().unwrap().to_owned())
    .collect();
  assert_eq!(refs, vec![mine.clone()]);
  let resolved: Value = resolved.json();
  assert_eq!(resolved["items"][0]["state"], "ok");
  assert_eq!(resolved["items"][0]["title"], "Launch plan");
  assert_eq!(resolved["items"][0]["path"], format!("/artifact/{mine}"));
  assert_eq!(resolved["items"][1], json!({ "ref": theirs, "state": "refused" }));
  assert_eq!(read.status, StatusCode::OK);
  assert!(read.json()["text"].as_str().unwrap().contains("The plan says ship."));
  assert_eq!(unread.status, StatusCode::NOT_FOUND);
  assert_eq!(nobody.status, StatusCode::FORBIDDEN);
}
