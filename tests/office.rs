//! Office files (`docs/artifact.md`, "Office files"; `docs/api.md`, "Office files"): the engine's discovery read
//! down to the office files, a token that opens one file and nothing once forged or ended, the engine's pages let
//! through and relayed, and the engine's WOPI calls for a file's facts and bytes, saving only under a token that
//! changes it.

use crate::support;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::ws::{self, WebSocket, WebSocketUpgrade};
use axum::http::{Method, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bmo_artifact::links;
use bmo_artifact::office::access::{Access, AccessKey};
use bmo_artifact::office::discovery::Discovery;
use bmo_artifact::office::editor::{admitted, socket_file};
use bmo_artifact::office::steps::{Cell, checked, typed};
use bmo_artifact::office::{Office, engine, modified_time};
use bmo_artifact::readings::now_seconds;
use bmo_artifact::settings::Settings;
use bmo_artifact::signing::Issue;
use bmo_artifact::wire::OfficeStep;
use serde_json::{Value, json};
use support::accounts::Directory;
use support::service::{CALLER, COMPANY, Service};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

// The path the engine's pages stand under, at the public address and at the engine alike.
const ROOT: &str = "/bmo/api/artifact/office/editor";
const PUBLIC: &str = "https://console.invalid/bmo/api/artifact/office/editor";
const CALLBACK: &str = "http://127.0.0.1:3230";
// Another WOPI host the settings list.
const HOST: &str = "http://127.0.0.1:3290";

// What an engine offers: a word processor's file changed in place, an old presentation shown alone, and a text
// file that is no office file.
const DISCOVERY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<wopi-discovery><net-zone name="external-http">
  <app name="writer"><action default="true" ext="docx" name="edit" urlsrc="http://engine.invalid/browser/abc/cool.html?"/></app>
  <app name="writer-view"><action ext="DOC" name="view" urlsrc="http://engine.invalid/browser/abc/cool.html?"/></app>
  <app name="impress"><action ext="ppt" name="view" urlsrc="http://engine.invalid/browser/abc/cool.html?"/></app>
  <app name="text"><action ext="txt" name="edit" urlsrc="http://engine.invalid/browser/abc/cool.html?"/></app>
  <app name="calc"><action ext="xlsx" name="view" urlsrc="http://engine.invalid/view.html?"/><action ext="xlsx" name="edit" urlsrc="http://engine.invalid/edit.html?"/></app>
</net-zone></wopi-discovery>"#;

fn settings(engine: &str, address: &str) -> Settings {
  settings_listing(engine, address, &[])
}

fn settings_listing(engine: &str, address: &str, hosts: &[(&str, &str)]) -> Settings {
  let mut environment = HashMap::from([
    ("BMO_ARTIFACT_OFFICE__ENGINE".to_owned(), engine.to_owned()),
    ("BMO_ARTIFACT_OFFICE__ADDRESS".to_owned(), address.to_owned()),
    ("BMO_ARTIFACT_OFFICE__CALLBACK".to_owned(), CALLBACK.to_owned()),
    ("BMO_ARTIFACT_SERVER__TOKEN".to_owned(), support::service::TOKEN.to_owned()),
  ]);

  for (name, host) in hosts {
    environment.insert(format!("BMO_ARTIFACT_OFFICE__HOSTS__{name}"), (*host).to_owned());
  }

  Settings::read(Path::new(support::ROOT), Some(environment)).expect("the settings read")
}

#[test]
fn the_discovery_keeps_the_office_files_and_tells_which_change_in_place() {
  let discovery = Discovery::read(DISCOVERY).expect("it reads");
  let formats = discovery.formats();

  assert_eq!(formats.edit, ["docx", "xlsx"]);
  assert_eq!(formats.view, ["doc", "ppt"]);
  assert!(discovery.actions("notes.txt").is_none());
  assert_eq!(
    discovery.actions("Report.DOCX").and_then(|actions| actions.page()),
    Some("http://engine.invalid/browser/abc/cool.html?")
  );
  // The editing page is the one a file is opened at where both stand.
  assert_eq!(
    discovery.actions("sheet.xlsx").and_then(|actions| actions.page()),
    Some("http://engine.invalid/edit.html?")
  );
  assert!(Discovery::read("<wopi-discovery>").is_err());
}

#[test]
fn a_token_opens_its_file_until_it_ends_and_nothing_once_forged() {
  let key = AccessKey::of("service-token").expect("a key");
  let access = Access {
    document: 4,
    attachment: 9,
    key: "1".into(),
    unit: None,
    name: Some("Tester".into()),
    write: true,
    until: 1_000,
    issued: Some(100),
  };
  let token = key.issue(&access);

  assert_eq!(access.issue(), Issue::Tracked(100));

  assert_eq!(key.opened(&token, 999), Some(access));
  assert_eq!(key.opened(&token, 1_000), None);
  assert_eq!(AccessKey::of("another-token").expect("a key").opened(&token, 999), None);

  let mut forged = token.into_bytes();
  let last = forged.len() - 1;

  forged[last] = if forged[last] == b'A' { b'B' } else { b'A' };
  assert_eq!(key.opened(&String::from_utf8(forged).expect("text"), 999), None);
}

#[test]
fn only_the_editor_and_this_services_own_files_are_let_through() {
  let office = Office::new(&settings("http://127.0.0.1:9980", PUBLIC)).expect("the office stands");
  let own = urlencoding(&format!("{CALLBACK}/wopi/documents/4/attachments/9"));
  let foreign = urlencoding("http://elsewhere.invalid/wopi/documents/4/attachments/9");

  assert!(admitted(&office, "browser/abc/cool.html", None));
  assert!(!admitted(&office, "browser/abc/admin/admin.html", None));
  assert!(!admitted(&office, "browser/abc/%2e%2e/etc", None));
  assert!(!admitted(&office, "browser", None));
  assert!(!admitted(&office, "hosting/discovery", None));
  assert!(admitted(&office, &format!("cool/{own}/ws"), None));
  assert!(!admitted(&office, &format!("cool/{foreign}/ws"), None));
  // The engine's first socket and its clipboard name the file in the query.
  assert!(admitted(&office, "cool/ws", Some(&format!("WOPISrc={own}&compat="))));
  assert!(admitted(&office, "cool/clipboard", Some(&format!("WOPISrc={own}"))));
  assert!(!admitted(&office, "cool/ws", Some(&format!("WOPISrc={foreign}"))));
  assert!(!admitted(&office, "cool/ws", Some(&format!("WOPISrc={own}&WOPISrc={foreign}"))));
  assert!(!admitted(&office, "cool/ws", None));
  assert!(!admitted(&office, "cool/adminws", Some(&format!("WOPISrc={own}"))));
  assert!(!admitted(&office, "cool/convert-to", Some(&format!("WOPISrc={own}"))));
}

#[test]
fn a_listed_hosts_files_are_let_through_and_counted_as_no_window_of_this_service() {
  let listing = settings_listing("http://127.0.0.1:9980", PUBLIC, &[("TESTER", &format!("{HOST}/"))]);
  let office = Office::new(&listing).expect("the office stands");
  let listed = urlencoding(&format!("{HOST}/wopi/files/abc"));

  assert!(admitted(&office, &format!("cool/{listed}/ws"), None));
  assert!(admitted(&office, "cool/ws", Some(&format!("WOPISrc={listed}"))));
  assert!(socket_file(&office, &format!("cool/{listed}/ws"), None).is_none());

  for unlisted in [
    "http://elsewhere.invalid/wopi/files/abc".to_owned(),
    format!("{HOST}0/wopi/files/abc"),
    format!("{HOST}/places/abc"),
  ] {
    let source = urlencoding(&unlisted);

    assert!(!admitted(&office, &format!("cool/{source}/ws"), None), "{unlisted}");
    assert!(!admitted(&office, "cool/ws", Some(&format!("WOPISrc={source}"))), "{unlisted}");
  }

  let arguments = engine::arguments(&listing).expect("arguments");

  assert!(arguments.contains(&format!("aliasgroup1={CALLBACK}")), "{arguments:?}");
  assert!(arguments.contains(&format!("aliasgroup2={HOST}")), "{arguments:?}");
}

fn urlencoding(text: &str) -> String {
  percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC).to_string()
}

#[test]
fn the_engine_runs_under_the_public_path_framed_by_its_origin_and_reading_only_this_service() {
  let arguments = engine::arguments(&settings("http://127.0.0.1:3231", PUBLIC)).expect("arguments");

  for expected in [
    "--network",
    "--port=3231",
    "--o:net.listen=loopback",
    "--o:server_name=console.invalid",
    "--o:net.service_root=/bmo/api/artifact/office/editor",
    "--o:net.frame_ancestors=https://console.invalid",
    "--o:ssl.termination=true",
    "--o:admin_console.enable=false",
  ] {
    assert!(arguments.iter().any(|argument| argument == expected), "{expected} in {arguments:?}");
  }

  assert!(arguments.contains(&format!("aliasgroup1={CALLBACK}")));
  assert!(engine::arguments(&settings("http://127.0.0.1:3231", "")).is_err());
}

#[test]
fn an_engine_address_with_no_port_and_no_known_scheme_is_refused_naming_it() {
  let refused = engine::arguments(&settings("engine://tester", PUBLIC)).expect_err("no port to run on");

  assert!(refused.contains("engine://tester"), "{refused}");
  assert!(
    engine::arguments(&settings("http://tester", PUBLIC))
      .expect("http has a port")
      .contains(&"--port=80".to_owned())
  );
}

#[test]
fn an_engine_named_with_no_public_address_does_not_stand() {
  assert!(Office::new(&settings("http://127.0.0.1:9980", "")).is_err());
}

// A stand-in engine answering its discovery and its editor's page under the root, every path it is asked written
// down; its address.
async fn stand_in_engine(asked: Arc<Mutex<Vec<String>>>) -> String {
  let app = Router::new().fallback(move |request: axum::extract::Request| {
    let asked = Arc::clone(&asked);

    async move {
      let path = request.uri().path().to_owned();

      asked.lock().expect("the book").push(format!("{} {path}", request.method()));

      match path.strip_prefix(ROOT) {
        Some("/hosting/discovery") => axum::response::Response::new(axum::body::Body::from(DISCOVERY)),
        Some("/browser/abc/cool.html") => axum::response::Response::builder()
          .header("content-type", "text/html")
          .header("set-cookie", "engine=1")
          .body(axum::body::Body::from("<html>editor</html>"))
          .expect("an answer"),
        _ => axum::response::Response::builder()
          .status(StatusCode::NOT_FOUND)
          .body(axum::body::Body::empty())
          .expect("an answer"),
      }
    }
  });
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
  let address = format!("http://{}", listener.local_addr().expect("an address"));

  tokio::spawn(async move { axum::serve(listener, app).await });
  address
}

async fn service_with_engine(engine: &str) -> Service {
  service_naming(engine, None).await
}

// The service with the caller going by this full name at the account service, where one is given.
async fn service_naming(engine: &str, full_name: Option<&str>) -> Service {
  let directory = Arc::new(Directory::default());

  directory.unit(COMPANY, "Company", None);
  directory.place(CALLER, COMPANY);
  directory.administrator(CALLER);

  if let Some(name) = full_name {
    directory.full_name(CALLER, name);
  }

  Service::with_settings(
    &directory.listening().await,
    &[
      ("BMO_ARTIFACT_OFFICE__ENGINE", engine.to_owned()),
      ("BMO_ARTIFACT_OFFICE__ADDRESS", PUBLIC.to_owned()),
      ("BMO_ARTIFACT_OFFICE__CALLBACK", CALLBACK.to_owned()),
      ("BMO_ARTIFACT_OFFICE__HOSTS__TESTER", HOST.to_owned()),
    ],
  )
  .await
}

// A record with a file of this name kept on it; the record's number and the file's.
async fn kept(service: &Service, name: &str, bytes: &[u8]) -> (i64, i64) {
  let id = service
    .call(
      Method::POST,
      "/documents",
      Some(json!({ "kind": "record", "title": "Files", "body": "Words.", "actorName": "tester", "labels": {} })),
    )
    .await
    .json()["id"]
    .as_i64()
    .expect("a record");
  let file = service
    .call(
      Method::POST,
      &format!("/documents/{id}/attachments"),
      Some(
        json!({ "name": name, "mediaType": "application/octet-stream", "content": STANDARD.encode(bytes) }),
      ),
    )
    .await;

  (id, file.json()["id"].as_i64().unwrap_or_else(|| panic!("a file: {}", file.json())))
}

async fn open(service: &Service, id: i64, file: i64) -> Value {
  let opened = service
    .call(
      Method::POST,
      &format!("/documents/{id}/attachments/{file}/office"),
      Some(json!({ "name": "Tester", "language": "ko" })),
    )
    .await;

  assert_eq!(opened.status, StatusCode::OK, "{}", opened.json());
  opened.json()
}

// The name the engine is told for the caller, where the screen opening the file names none.
async fn told_name(full_name: Option<&str>) -> Value {
  let asked = Arc::new(Mutex::new(Vec::new()));
  let service = service_naming(&stand_in_engine(asked).await, full_name).await;
  let (id, file) = kept(&service, "Plan.docx", b"bytes").await;
  let opened = service
    .call(Method::POST, &format!("/documents/{id}/attachments/{file}/office"), Some(json!({})))
    .await;
  let token = opened.json()["accessToken"].as_str().expect("a token").to_owned();
  let address = service.listening().await;
  let info: Value =
    reqwest::get(format!("{address}/wopi/documents/{id}/attachments/{file}?access_token={token}"))
      .await
      .expect("an answer")
      .json()
      .await
      .expect("JSON");

  info["UserFriendlyName"].clone()
}

#[tokio::test]
async fn a_reader_the_screen_names_not_goes_by_their_name_at_the_account_service() {
  assert_eq!(told_name(Some("Tester Person")).await, "Tester Person");
  assert_eq!(told_name(None).await, format!("user-{CALLER}"));
}

#[tokio::test]
async fn a_file_opened_in_the_engine_is_read_and_saved_over_wopi_under_its_token() {
  let asked = Arc::new(Mutex::new(Vec::new()));
  let service = service_with_engine(&stand_in_engine(Arc::clone(&asked)).await).await;
  let formats = service.call(Method::GET, "/office/formats", None).await;

  assert_eq!(formats.json(), json!({ "edit": ["docx", "xlsx"], "view": ["doc", "ppt"] }));

  let (id, file) = kept(&service, "Plan.docx", b"first bytes").await;
  let session = open(&service, id, file).await;
  let source = urlencoding(&format!("{CALLBACK}/wopi/documents/{id}/attachments/{file}"));

  assert_eq!(session["editable"], true);
  assert_eq!(
    session["action"],
    format!("http://engine.invalid/browser/abc/cool.html?WOPISrc={source}&lang=ko")
  );

  let token = session["accessToken"].as_str().expect("a token");
  let address = service.listening().await;
  let client = reqwest::Client::new();
  let wopi = format!("{address}/wopi/documents/{id}/attachments/{file}");
  let info: Value = client
    .get(format!("{wopi}?access_token={token}"))
    .send()
    .await
    .expect("an answer")
    .json()
    .await
    .expect("JSON");

  assert_eq!(info["BaseFileName"], "Plan.docx");
  assert_eq!(info["Size"], 11);
  assert_eq!(info["UserId"], CALLER);
  assert_eq!(info["UserFriendlyName"], "Tester");
  assert_eq!(info["UserCanWrite"], true);
  assert_eq!(info["PostMessageOrigin"], "https://console.invalid");

  let contents = client
    .get(format!("{wopi}/contents?access_token={token}"))
    .send()
    .await
    .expect("an answer");

  assert_eq!(contents.status(), reqwest::StatusCode::OK);
  assert_eq!(contents.bytes().await.expect("bytes").as_ref(), b"first bytes");

  // A save hands back the moment the engine was told the file was last written; one without it, or with one the
  // file has since moved past, is WOPI's conflict and saves nothing.
  let stamp = info["LastModifiedTime"].as_str().expect("a moment").to_owned();

  assert!(chrono::DateTime::parse_from_rfc3339(&stamp).is_ok(), "{stamp}");

  let save = |stamp: Option<String>, bytes: &'static str| {
    let mut asked = client.post(format!("{wopi}/contents?access_token={token}")).body(bytes);

    if let Some(stamp) = stamp {
      asked = asked.header("x-cool-wopi-timestamp", stamp);
    }

    asked.send()
  };
  let saved = save(Some(stamp.clone()), "changed bytes").await.expect("an answer");

  assert_eq!(saved.status(), reqwest::StatusCode::OK);

  let written: Value = saved.json().await.expect("JSON");
  let written = written["LastModifiedTime"].as_str().expect("the new moment").to_owned();

  assert_ne!(written, stamp);

  for stale in [Some(stamp), None] {
    let refused = save(stale.clone(), "stale bytes").await.expect("an answer");

    assert_eq!(refused.status(), reqwest::StatusCode::CONFLICT, "{stale:?}");
    assert_eq!(refused.json::<Value>().await.expect("JSON"), json!({ "COOLStatusCode": 1010 }));
  }

  let reread = client
    .get(format!("{wopi}/contents?access_token={token}"))
    .send()
    .await
    .expect("an answer");

  assert_eq!(reread.bytes().await.expect("bytes").as_ref(), b"changed bytes");
  assert!(
    service.event_kinds().await.iter().any(|kind| kind == "attachment.replaced"),
    "{:?}",
    service.event_kinds().await
  );

  // No token, a token of another file and a forged one open nothing.
  for query in [String::new(), "?access_token=nothing".to_owned()] {
    let refused = client.get(format!("{wopi}/contents{query}")).send().await.expect("an answer");

    assert!(refused.status().is_client_error(), "{query}: {}", refused.status());
  }

  let (_, other) = kept(&service, "Other.docx", b"other").await;
  let elsewhere = client
    .get(format!(
      "{address}/wopi/documents/{id}/attachments/{other}/contents?access_token={token}"
    ))
    .send()
    .await
    .expect("an answer");

  assert_eq!(elsewhere.status(), reqwest::StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_listed_hosts_file_is_answered_the_engines_page_and_no_others() {
  let service = service_with_engine(&stand_in_engine(Arc::default()).await).await;
  let source = format!("{HOST}/wopi/files/abc");
  let ask = async |source: &str, name: &str| {
    service
      .call(
        Method::POST,
        "/office/hosted",
        Some(json!({ "source": source, "name": name, "language": "ko" })),
      )
      .await
  };
  let opened = ask(&source, "Plan.docx").await;

  assert_eq!(opened.status, StatusCode::OK, "{}", opened.json());
  assert_eq!(
    opened.json(),
    json!({
      "action": format!("http://engine.invalid/browser/abc/cool.html?WOPISrc={}&lang=ko", urlencoding(&source)),
      "edits": true,
    })
  );
  assert_eq!(ask(&source, "Deck.ppt").await.json()["edits"], false);

  let own = format!("{CALLBACK}/wopi/documents/4/attachments/9");

  for (source, name) in [
    ("http://elsewhere.invalid/wopi/files/abc", "Plan.docx"),
    (own.as_str(), "Plan.docx"),
    (source.as_str(), "notes.txt"),
  ] {
    let refused = ask(source, name).await;

    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{source} {name}");
    assert_eq!(refused.json()["code"], "bad-request", "{source} {name}");
  }

  let unset = Service::new()
    .await
    .call(Method::POST, "/office/hosted", Some(json!({ "source": source, "name": "Plan.docx" })))
    .await;

  assert_eq!(unset.status, StatusCode::SERVICE_UNAVAILABLE);
  assert_eq!(unset.json()["code"], "not-ready");
}

#[tokio::test]
async fn a_file_the_engine_shows_alone_is_never_saved() {
  let service = service_with_engine(&stand_in_engine(Arc::default()).await).await;
  let (id, file) = kept(&service, "Deck.ppt", b"slides").await;
  let session = open(&service, id, file).await;

  assert_eq!(session["editable"], false);

  let token = session["accessToken"].as_str().expect("a token");
  let address = service.listening().await;
  let wopi = format!("{address}/wopi/documents/{id}/attachments/{file}");
  let client = reqwest::Client::new();
  let refused = client
    .post(format!("{wopi}/contents?access_token={token}"))
    .body("changed")
    .send()
    .await
    .expect("an answer");

  assert_eq!(refused.status(), reqwest::StatusCode::FORBIDDEN);

  let kept = client
    .get(format!("{wopi}/contents?access_token={token}"))
    .send()
    .await
    .expect("an answer");

  assert_eq!(kept.bytes().await.expect("bytes").as_ref(), b"slides");

  // A file that is no office file opens in no engine.
  let (id, text) = self::kept(&service, "notes.txt", b"words").await;
  let opened = service
    .call(Method::POST, &format!("/documents/{id}/attachments/{text}/office"), Some(json!({})))
    .await;

  assert_eq!(opened.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_engines_editor_is_relayed_without_its_cookies_and_its_other_pages_are_not() {
  let asked = Arc::new(Mutex::new(Vec::new()));
  let service = service_with_engine(&stand_in_engine(Arc::clone(&asked)).await).await;
  let page = service.call(Method::GET, "/office/editor/browser/abc/cool.html?lang=ko", None).await;

  assert_eq!(page.status, StatusCode::OK);
  assert_eq!(page.bytes, b"<html>editor</html>");
  assert_eq!(page.header("content-type"), "text/html");
  assert_eq!(page.header("set-cookie"), "");

  // The engine never answers a head, so it is asked as a read.
  let head = service.call(Method::HEAD, "/office/editor/browser/abc/cool.html", None).await;

  assert_eq!(head.status, StatusCode::OK);
  assert!(head.bytes.is_empty());

  for refused in ["/office/editor/browser/abc/admin/admin.html", "/office/editor/hosting/discovery"] {
    assert_eq!(
      service.call(Method::GET, refused, None).await.status,
      StatusCode::NOT_FOUND,
      "{refused}"
    );
  }

  let asked = asked.lock().expect("the book").clone();

  assert_eq!(
    asked,
    [format!("GET {ROOT}/browser/abc/cool.html"), format!("GET {ROOT}/browser/abc/cool.html")]
  );
}

#[tokio::test]
async fn with_no_engine_set_up_no_file_opens_and_no_format_is_offered() {
  let service = Service::new().await;
  let formats = service.call(Method::GET, "/office/formats", None).await;

  assert_eq!(formats.json(), json!({ "edit": [], "view": [] }));

  let (id, file) = kept(&service, "Plan.docx", b"bytes").await;
  let opened = service
    .call(Method::POST, &format!("/documents/{id}/attachments/{file}/office"), Some(json!({})))
    .await;

  assert_eq!(opened.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn the_engines_verb_runs_none_and_ends_well_where_the_settings_name_no_engine() {
  let ran = support::cli::cli(&[], &["office-engine"], None);

  assert!(ran.ok, "{} {}", ran.out, ran.err);
  assert!(ran.out.contains("no office engine is set up"), "{}", ran.out);

  let dry = support::cli::cli(
    &[
      ("BMO_ARTIFACT_OFFICE__ENGINE", "http://127.0.0.1:3231".to_owned()),
      ("BMO_ARTIFACT_OFFICE__ADDRESS", PUBLIC.to_owned()),
    ],
    &["office-engine", "--dry-run"],
    None,
  );

  assert!(dry.ok, "{} {}", dry.out, dry.err);
  assert!(dry.out.starts_with("docker run --rm --name bmo-artifact-office"), "{}", dry.out);
}

#[test]
fn a_files_moment_is_its_second_kept_with_a_fraction_of_its_version() {
  let moment = modified_time(1_700_000_000_123, "v1").expect("a moment");

  assert!(moment.starts_with("2023-11-14T22:13:20."), "{moment}");
  assert!(chrono::DateTime::parse_from_rfc3339(&moment).is_ok(), "{moment}");
  assert_ne!(moment, modified_time(1_700_000_000_123, "v2").expect("a moment"));
  assert_eq!(moment, modified_time(1_700_000_000_999, "v1").expect("a moment"));
}

#[test]
fn a_kept_time_no_date_reads_is_refused_naming_it() {
  let refused = modified_time(i64::MAX, "v1").expect_err("no date holds it");

  assert!(refused.contains(&i64::MAX.to_string()), "{refused}");
}

#[test]
fn cells_are_named_as_a_sheet_names_them_and_text_is_typed_a_word_at_a_time() {
  for (name, column, row) in [
    ("A1", 1, 1),
    ("B2", 2, 2),
    ("Z9", 26, 9),
    ("AA10", 27, 10),
    ("XFD1048576", 16_384, 1_048_576),
  ] {
    let cell = Cell::named(name).unwrap_or_else(|| panic!("{name} is a cell"));

    assert_eq!((cell.column, cell.row), (column, row), "{name}");
    assert_eq!(cell.name(), name);
  }

  for name in ["", "A", "1", "a1", "A0", "A01", "Sheet1.A1", "$A$1", "XFE1", "A1048577", "AAAA1"] {
    assert_eq!(Cell::named(name), None, "{name}");
  }

  assert_eq!(
    Cell::named("Z1").and_then(|cell| cell.moved(1, 1)).map(Cell::name).as_deref(),
    Some("AA2")
  );
  assert_eq!(
    typed("two words\nnext"),
    [
      "textinput id=0 text=two%20",
      "textinput id=0 text=words",
      "key type=input char=13 key=1280",
      "key type=up char=0 key=1280",
      "textinput id=0 text=next",
    ]
  );
}

#[test]
fn changes_that_fit_no_file_are_refused_before_the_engine_is_asked() {
  let step = |step: Value| -> OfficeStep { serde_json::from_value(step).expect("a step") };
  let fine = [step(json!({ "kind": "cells", "at": "B2", "rows": [["1"]] }))];

  assert!(checked("tester", &fine).is_ok());

  for name in ["", "  ", "two\nlines"] {
    assert!(checked(name, &fine).is_err(), "{name:?}");
  }

  assert!(checked("tester", &[]).is_err());

  for wrong in [
    json!({ "kind": "cells", "at": "Sheet1.B2", "rows": [["1"]] }),
    json!({ "kind": "cells", "at": "B2", "rows": [] }),
    json!({ "kind": "cells", "at": "XFD1", "rows": [["1", "2"]] }),
    json!({ "kind": "cells", "sheet": " ", "at": "B2", "rows": [["1"]] }),
    json!({ "kind": "replace", "find": "", "with": "x" }),
    json!({ "kind": "replace", "find": "a", "with": "aa", "all": true }),
    json!({ "kind": "part", "number": 0 }),
    json!({ "kind": "uno", "command": "Bold" }),
    json!({ "kind": "uno", "command": ".uno:Bold Italic" }),
  ] {
    assert!(checked("tester", &[step(wrong.clone())]).is_err(), "{wrong}");
  }
}

// What a stand-in engine plays: the status it answers a load with, and how many searches it finds before it finds
// none; every line the service sends it, and the name it is told for whoever works the file, written down.
#[derive(Clone)]
struct Playing {
  status: Value,
  found: usize,
  // Whether the engine saves over a moment that is not the file's, as over one written since it read it.
  stale: bool,
  service: Arc<Mutex<String>>,
  heard: Arc<Mutex<Vec<String>>>,
}

// A stand-in engine answering its discovery and a file's socket the way the engine does, loading the file over
// the service's WOPI routes and saving it back the same way; its address.
async fn stand_in_live_engine(playing: Playing) -> String {
  let app = Router::new()
    .route(&format!("{ROOT}/hosting/discovery"), axum::routing::get(|| async { DISCOVERY }))
    .route(
      &format!("{ROOT}/cool/{{source}}/ws"),
      axum::routing::get(move |upgrade: WebSocketUpgrade| {
        let playing = playing.clone();

        async move { upgrade.on_upgrade(move |socket| play(socket, playing)) }
      }),
    );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
  let address = format!("http://{}", listener.local_addr().expect("an address"));

  tokio::spawn(async move { axum::serve(listener, app).await });
  address
}

async fn play(mut socket: WebSocket, playing: Playing) {
  let client = reqwest::Client::new();
  let service = playing.service.lock().expect("the address").clone();
  let mut file = String::new();
  let mut stamp = String::new();
  let mut searched = 0;

  while let Some(Ok(ws::Message::Text(line))) = socket.recv().await {
    let line = line.to_string();

    playing.heard.lock().expect("the book").push(line.clone());

    let answer = if let Some(rest) = line.strip_prefix("load url=") {
      let source = rest.split(' ').next().unwrap_or_default();
      let source = percent_encoding::percent_decode_str(source).decode_utf8().expect("UTF-8");

      file = source.strip_prefix(CALLBACK).expect("the service's own file").to_owned();

      let info: Value = client
        .get(format!("{service}{file}"))
        .send()
        .await
        .expect("an answer")
        .json()
        .await
        .expect("JSON");

      stamp = info["LastModifiedTime"].as_str().expect("a moment").to_owned();
      playing
        .heard
        .lock()
        .expect("the book")
        .push(format!("told {}", info["UserFriendlyName"]));

      Some(format!("status: {}", playing.status))
    } else if line.starts_with("uno .uno:ExecuteSearch") {
      searched += 1;

      Some(if searched <= playing.found {
        r#"searchresultselection: { "searchResultSelection": [] }"#.to_owned()
      } else {
        "searchnotfound: x".to_owned()
      })
    } else if line.starts_with("save ") {
      let (path, query) = file.split_once('?').expect("a token");
      // The engine says it saved, whatever the WOPI route answers the file it hands back.
      client
        .post(format!("{service}{path}/contents?{query}"))
        .header("x-cool-wopi-timestamp", if playing.stale { "2000-01-01T00:00:00Z" } else { &stamp })
        .body("saved by the engine")
        .send()
        .await
        .expect("an answer");

      Some(format!(
        "unocommandresult: {}",
        json!({ "commandName": ".uno:Save", "success": true, "wasModified": true })
      ))
    } else {
      None
    };

    if let Some(answer) = answer
      && socket.send(ws::Message::text(answer)).await.is_err()
    {
      break;
    }
  }
}

// The service beside a stand-in engine playing this status; what it heard, and the service.
async fn live_service(status: Value, found: usize, stale: bool) -> (Arc<Mutex<Vec<String>>>, Service) {
  let heard = Arc::new(Mutex::new(Vec::new()));
  let address = Arc::new(Mutex::new(String::new()));
  let engine = stand_in_live_engine(Playing {
    status,
    found,
    stale,
    service: Arc::clone(&address),
    heard: Arc::clone(&heard),
  })
  .await;
  let directory = Arc::new(Directory::default());

  directory.unit(COMPANY, "Company", None);
  directory.place(CALLER, COMPANY);

  let service = Service::with_settings(
    &directory.listening().await,
    &[
      ("BMO_ARTIFACT_OFFICE__ENGINE", engine),
      ("BMO_ARTIFACT_OFFICE__ADDRESS", PUBLIC.to_owned()),
      ("BMO_ARTIFACT_OFFICE__CALLBACK", CALLBACK.to_owned()),
      ("BMO_ARTIFACT_OFFICE__PACE", "0".to_owned()),
    ],
  )
  .await;

  *address.lock().expect("the address") = service.listening().await;

  (heard, service)
}

fn cell_lines(cell: &str, value: Option<&str>) -> Vec<String> {
  let mut lines = vec![format!(
    "uno .uno:GoToCell {}",
    json!({ "ToPoint": { "type": "string", "value": cell } })
  )];

  match value {
    Some(value) => lines.push(format!(
      "uno .uno:EnterString {}",
      json!({ "StringName": { "type": "string", "value": value } })
    )),
    None => {
      lines.extend(["key type=input char=46 key=1286".to_owned(), "key type=up char=0 key=1286".to_owned()])
    }
  }

  lines
}

#[tokio::test]
async fn a_spreadsheet_is_changed_in_the_engine_as_one_more_window_and_saved_over_wopi() {
  let status = json!({ "type": "spreadsheet", "partscount": 2, "parts": [{ "name": "Sheet1" }, { "name": "Totals" }] });
  let (heard, service) = live_service(status, 2, false).await;
  let (id, file) = kept(&service, "Scores.xlsx", b"first bytes").await;
  let edited = service
    .call(
      Method::POST,
      &format!("/documents/{id}/attachments/{file}/office/edits"),
      Some(json!({
        "actorName": "tester",
        "steps": [
          { "kind": "cells", "sheet": "Totals", "at": "B2", "rows": [["1", "=B2*2"], [null, ""]] },
          { "kind": "replace", "find": "Kim", "with": "Kang", "all": true },
          { "kind": "part", "number": 1 },
          { "kind": "uno", "command": ".uno:Bold" },
        ],
      })),
    )
    .await;

  assert_eq!(edited.status, StatusCode::OK, "{}", edited.json());
  assert_eq!(
    edited.json()["steps"],
    json!([{ "changed": 3 }, { "changed": 2 }, { "changed": 0 }, { "changed": 1 }])
  );
  assert_eq!(edited.json()["attachment"]["byteCount"], 19);

  let heard = heard.lock().expect("the book").clone();
  let search = |line: &String| {
    line.starts_with("uno .uno:ExecuteSearch")
      && line.contains(r#""SearchItem.ReplaceString":{"type":"string","value":"Kang"}"#)
      && line.contains(r#""SearchItem.Command":{"type":"long","value":2}"#)
  };

  assert_eq!(heard[0], "coolclient 0.1");
  assert!(heard[1].starts_with("load url=") && heard[1].ends_with(" lang=en-US"), "{}", heard[1]);
  assert_eq!(heard[2], r#"told "tester""#);
  assert!(heard[12..15].iter().all(search), "{heard:#?}");

  let mut expected = vec!["setclientpart part=1".to_owned()];

  expected.extend(cell_lines("B2", Some("1")));
  expected.extend(cell_lines("C2", Some("=B2*2")));
  expected.extend(cell_lines("C3", None));
  expected.push(cell_lines("A1", None)[0].clone());
  assert_eq!(heard[3..12], expected[..], "{heard:#?}");
  assert_eq!(
    heard[15..],
    [
      "setclientpart part=0",
      "uno .uno:Bold",
      "save dontTerminateEdit=1 dontSaveIfUnmodified=1"
    ],
    "{heard:#?}"
  );

  let session = open(&service, id, file).await;
  let token = session["accessToken"].as_str().expect("a token");
  let address = service.listening().await;
  let saved = reqwest::get(format!(
    "{address}/wopi/documents/{id}/attachments/{file}/contents?access_token={token}"
  ))
  .await
  .expect("an answer");

  assert_eq!(saved.bytes().await.expect("bytes").as_ref(), b"saved by the engine");
}

#[tokio::test]
async fn a_text_document_is_typed_over_where_the_text_is_found_and_has_no_cells() {
  let (heard, service) = live_service(json!({ "type": "text", "partscount": 1 }), 1, false).await;
  let (id, file) = kept(&service, "Plan.docx", b"first bytes").await;
  let edits = format!("/documents/{id}/attachments/{file}/office/edits");
  let refused = service
    .call(
      Method::POST,
      &edits,
      Some(json!({ "actorName": "tester", "steps": [{ "kind": "cells", "at": "A1", "rows": [["1"]] }] })),
    )
    .await;

  assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.json());
  assert!(!heard.lock().expect("the book").iter().any(|line| line.starts_with("save ")));
  heard.lock().expect("the book").clear();

  let edited = service
    .call(
      Method::POST,
      &edits,
      Some(json!({ "actorName": "tester", "steps": [{ "kind": "replace", "find": "old", "with": "new words\nnext" }] })),
    )
    .await;

  assert_eq!(edited.status, StatusCode::OK, "{}", edited.json());
  assert_eq!(edited.json()["steps"], json!([{ "changed": 1 }]));

  let heard = heard.lock().expect("the book").clone();

  assert_eq!(heard[3], "uno .uno:GoToStartOfDoc", "{heard:#?}");
  assert!(heard[4].contains(r#""SearchItem.Command":{"type":"long","value":0}"#), "{}", heard[4]);
  assert_eq!(
    heard[5..],
    [
      "textinput id=0 text=new%20",
      "textinput id=0 text=words",
      "key type=input char=13 key=1280",
      "key type=up char=0 key=1280",
      "textinput id=0 text=next",
      "save dontTerminateEdit=1 dontSaveIfUnmodified=1",
    ],
    "{heard:#?}"
  );
}

#[tokio::test]
async fn an_edit_whose_save_the_wopi_route_refuses_fails_and_keeps_the_file_as_it_was() {
  let (_, service) = live_service(json!({ "type": "text", "partscount": 1 }), 1, true).await;
  let (id, file) = kept(&service, "Plan.docx", b"first bytes").await;
  let refused = service
    .call(
      Method::POST,
      &format!("/documents/{id}/attachments/{file}/office/edits"),
      Some(
        json!({ "actorName": "tester", "steps": [{ "kind": "replace", "find": "old", "with": "new" }] }),
      ),
    )
    .await;

  assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{}", refused.json());
  assert_eq!(refused.json()["code"], "upstream-failed");
  assert!(
    refused.json()["error"].as_str().is_some_and(|error| error.contains("refused")),
    "{}",
    refused.json()
  );

  let kept = service.call(Method::GET, &format!("/documents/{id}/attachments/{file}"), None).await;

  assert_eq!(kept.bytes, b"first bytes");
}

async fn replace(service: &Service, id: i64, file: i64) -> support::service::Answered {
  service
    .call(
      Method::PUT,
      &format!("/documents/{id}/attachments/{file}"),
      Some(json!({ "mediaType": "application/octet-stream", "content": STANDARD.encode(b"other bytes") })),
    )
    .await
}

#[tokio::test]
async fn a_file_open_in_a_window_is_not_replaced_under_it() {
  let (_, service) = live_service(json!({ "type": "text" }), 0, false).await;
  let (id, file) = kept(&service, "Plan.docx", b"first bytes").await;
  let own = urlencoding(&format!("{CALLBACK}/wopi/documents/{id}/attachments/{file}?access_token=x"));
  let address = service.listening().await.replacen("http://", "ws://", 1);
  let mut request = format!("{address}/office/editor/cool/{own}/ws")
    .into_client_request()
    .expect("a request");

  request
    .headers_mut()
    .insert("authorization", "Bearer service-token".parse().expect("a header"));
  request.headers_mut().insert("owner-key", CALLER.parse().expect("a header"));

  let (mut window, _) = tokio_tungstenite::connect_async(request).await.expect("a window");
  let refused = replace(&service, id, file).await;

  assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.json());
  assert_eq!(refused.json()["code"], "conflict");

  window.close(None).await.expect("closed");

  // The window counts as closed once the relay has seen it go, which takes no time of the clock's.
  let mut replaced = replace(&service, id, file).await;

  for _ in 0..1_000 {
    if replaced.status != StatusCode::CONFLICT {
      break;
    }

    tokio::task::yield_now().await;
    replaced = replace(&service, id, file).await;
  }

  assert_eq!(replaced.status, StatusCode::OK, "{}", replaced.json());
}

// A token as the service issues it now, with the second it was issued; `issued: None` is one signed before tokens
// were written as links (`docs/artifact.md`, "Links").
fn access_to(id: i64, file: i64, write: bool, issued: Option<i64>, until: i64) -> Access {
  Access {
    document: id,
    attachment: file,
    key: CALLER.to_owned(),
    unit: None,
    name: Some("Tester".to_owned()),
    write,
    until,
    issued,
  }
}

#[tokio::test]
async fn an_office_token_signed_before_links_opens_its_file_as_signed_until_it_ends() {
  let service = service_with_engine(&stand_in_engine(Arc::default()).await).await;
  let (id, file) = kept(&service, "Plan.docx", b"first bytes").await;
  let (_, other) = kept(&service, "Other.docx", b"other").await;
  let key = &service.standing.office.key;
  let now = now_seconds();
  let address = service.listening().await;
  let wopi = format!("{address}/wopi/documents/{id}/attachments/{file}");
  let client = reqwest::Client::new();
  let editing = key.issue(&access_to(id, file, true, None, now + 600));
  let reading = key.issue(&access_to(id, file, false, None, now + 600));

  assert_eq!(key.opened(&editing, now).map(|access| access.issue()), Some(Issue::Legacy));
  // No tuple stands for either at the account service.
  assert!(!links::holds(&service.standing, &editing, "editor", id).await.expect("asked"));
  assert!(!links::holds(&service.standing, &reading, "viewer", id).await.expect("asked"));

  let info = |token: String| {
    let (client, wopi) = (client.clone(), wopi.clone());

    async move {
      let answered = client.get(format!("{wopi}?access_token={token}")).send().await.expect("an answer");
      let status = answered.status();

      (status, answered.json::<Value>().await.unwrap_or_default())
    }
  };
  let (status, edits) = info(editing.clone()).await;

  assert_eq!(status, reqwest::StatusCode::OK);
  assert_eq!(edits["UserCanWrite"], true);

  let (status, reads) = info(reading.clone()).await;

  assert_eq!(status, reqwest::StatusCode::OK);
  assert_eq!(reads["UserCanWrite"], false);

  // Each is as signed: the editing one saves, the reading one does not, and neither opens another file.
  let saved = client
    .post(format!("{wopi}/contents?access_token={editing}"))
    .header("x-cool-wopi-timestamp", edits["LastModifiedTime"].as_str().expect("a moment"))
    .body("changed")
    .send()
    .await
    .expect("an answer");

  assert_eq!(saved.status(), reqwest::StatusCode::OK);

  let refused = client
    .post(format!("{wopi}/contents?access_token={reading}"))
    .body("changed")
    .send()
    .await
    .expect("an answer");

  assert_eq!(refused.status(), reqwest::StatusCode::FORBIDDEN);

  let elsewhere = client
    .get(format!("{address}/wopi/documents/{id}/attachments/{other}?access_token={editing}"))
    .send()
    .await
    .expect("an answer");

  assert_eq!(elsewhere.status(), reqwest::StatusCode::UNAUTHORIZED);

  // Past its end it opens nothing.
  let ended = key.issue(&access_to(id, file, true, None, now - 1));

  assert_eq!(info(ended).await.0, reqwest::StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn an_office_token_carrying_its_issue_second_is_judged_by_its_link_never_by_its_signature_alone() {
  let service = service_with_engine(&stand_in_engine(Arc::default()).await).await;
  let (id, file) = kept(&service, "Plan.docx", b"first bytes").await;
  let key = &service.standing.office.key;
  let now = now_seconds();
  let wopi = format!("{}/wopi/documents/{id}/attachments/{file}", service.listening().await);
  let client = reqwest::Client::new();
  let status = |token: String| {
    let (client, wopi) = (client.clone(), wopi.clone());

    async move {
      client
        .get(format!("{wopi}?access_token={token}"))
        .send()
        .await
        .expect("an answer")
        .status()
    }
  };

  // Signed and unexpired, but no tuple stands for it.
  let unwritten = key.issue(&access_to(id, file, true, Some(now), now + 600));

  assert_eq!(status(unwritten).await, reqwest::StatusCode::UNAUTHORIZED);

  // Its tuple has ended at the account service.
  let ended = key.issue(&access_to(id, file, true, Some(now + 1), now + 600));

  links::issued(&service.standing, &ended, "editor", id, 1).await.expect("written");

  assert_eq!(status(ended).await, reqwest::StatusCode::UNAUTHORIZED);

  // Its tuple stands as the relation it was signed for.
  let written = key.issue(&access_to(id, file, true, Some(now + 2), now + 600));

  links::issued(&service.standing, &written, "editor", id, now + 600)
    .await
    .expect("written");

  assert_eq!(status(written).await, reqwest::StatusCode::OK);

  // A tuple that is only a viewer's does not open a token that was signed to change the file.
  let short = key.issue(&access_to(id, file, true, Some(now + 3), now + 600));

  links::issued(&service.standing, &short, "viewer", id, now + 600)
    .await
    .expect("written");

  assert_eq!(status(short).await, reqwest::StatusCode::UNAUTHORIZED);
}
