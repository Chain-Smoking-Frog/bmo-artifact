//! The harness plugin's MCP server as a harness starts it (`docs/api.md`, "The harness plugin"):
//! `bmo-artifact mcp` answers the handshake at the repository's version and lists exactly its twelve tools;
//! a tool's call reaches the service through the client acting for the owner its environment names, and a refusal
//! comes back as a tool error.

use crate::support;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use support::ROOT;
use support::service::{CALLER, Service, TOKEN};

/// The server started as a harness starts it, its answers read a line at a time; taken down when dropped.
struct Server {
  child: Child,
  lines: mpsc::Receiver<String>,
}

impl Server {
  // Started in a program whose environment names the owner `owner` names, by its variable, and no other, and
  // whose machine holds no receiver but the one `owner` names.
  fn start(address: &str, owner: &[(&str, &str)]) -> Self {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bmo-artifact"))
      .args(["mcp", "--address", address])
      .current_dir(ROOT)
      .env("BMO_ARTIFACT_SERVER__TOKEN", TOKEN)
      .env_remove("BMO_OWNER_ACCOUNT")
      .env_remove("BMO_OWNER_UNIT")
      .env_remove("BMO_AGENT_PLACE")
      .env_remove("BMO_TURN_AGENT")
      .env_remove("BMO_TASK_LOCKED")
      .env_remove("RECEIVER_ADDRESS")
      .env_remove("RECEIVER_TOKEN")
      .env_remove("BMO_RECEIVER_URL")
      .env_remove("BMO_RECEIVER_TOKEN_FILE")
      .env("BMO_DATA_DIR", ROOT)
      .env("HOME", ROOT)
      .envs(owner.iter().copied())
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::null())
      .spawn()
      .expect("the server starts");
    let out = child.stdout.take().expect("its output");
    let (send, lines) = mpsc::channel();

    std::thread::spawn(move || {
      for line in BufReader::new(out).lines().map_while(Result::ok) {
        if send.send(line).is_err() {
          break;
        }
      }
    });

    Self { child, lines }
  }

  fn send(&mut self, message: Value) {
    let input = self.child.stdin.as_mut().expect("its input");

    writeln!(input, "{message}").expect("written");
    input.flush().expect("flushed");
  }

  // The answer to request `id`, waited for at most a few seconds.
  fn answer(&self, id: i64) -> Value {
    loop {
      let line = self.lines.recv_timeout(Duration::from_secs(20)).expect("the server answers");
      let message: Value = serde_json::from_str(&line).expect("a JSON-RPC message");

      if message["id"] == id {
        return message;
      }
    }
  }

  // Started for the account the tests' calls act for.
  fn started(address: &str) -> (Self, Value) {
    Self::started_for(address, &[("BMO_OWNER_ACCOUNT", CALLER)])
  }

  fn started_for(address: &str, owner: &[(&str, &str)]) -> (Self, Value) {
    let mut server = Self::start(address, owner);

    server.send(json!({
      "jsonrpc": "2.0", "id": 1, "method": "initialize",
      "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "tester", "version": "1" } },
    }));

    let initialized = server.answer(1);

    server.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    (server, initialized)
  }
}

impl Drop for Server {
  fn drop(&mut self) {
    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}

#[test]
fn it_lists_exactly_its_tools_at_the_repository_version() {
  let (mut server, initialized) = Server::started("http://[::1]:9");

  assert_eq!(initialized["result"]["serverInfo"]["name"], "bmo-artifact");
  assert_eq!(initialized["result"]["serverInfo"]["version"], bmo_artifact::VERSION);

  server.send(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));

  let listed = server.answer(2);
  let names: Vec<&str> = listed["result"]["tools"]
    .as_array()
    .expect("tools")
    .iter()
    .filter_map(|tool| tool["name"].as_str())
    .collect();

  assert_eq!(
    names,
    [
      "artifact_attach",
      "artifact_attachments",
      "artifact_content",
      "artifact_document",
      "artifact_documents",
      "artifact_edit",
      "artifact_file",
      "artifact_import",
      "artifact_office_edit",
      "artifact_publish",
      "artifact_remove_attachment",
      "artifact_replace_attachment",
      "artifact_rewrite",
      "artifact_search",
      "artifact_share",
      "artifact_share_password",
      "artifact_shares",
      "artifact_unshare",
    ]
  );
  assert!(
    listed["result"]["tools"]
      .as_array()
      .expect("tools")
      .iter()
      .all(|tool| tool["inputSchema"]["type"] == "object")
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_files_a_document_finds_it_and_shares_it_through_the_tools() {
  let service = Service::new().await;
  let address = service.listening().await;
  let answers = tokio::task::spawn_blocking(move || {
    let (mut server, _) = Server::started(&address);
    let mut call = |id: i64, name: &str, arguments: Value| {
      server.send(json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments },
      }));
      server.answer(id)["result"].clone()
    };
    let filed = call(
      2,
      "artifact_file",
      json!({ "body": { "kind": "record", "title": "Harness notes", "body": "What the harness *found*.", "actorName": "tester", "labels": {} } }),
    );
    let id = filed["structuredContent"]["id"].clone();
    let found = call(3, "artifact_search", json!({ "q": "harness" }));
    let content = call(4, "artifact_content", json!({ "documentId": id }));
    let shared = call(5, "artifact_share", json!({ "documentId": id }));

    (filed, found, content, shared)
  })
  .await
  .expect("the harness ran");
  let (filed, found, content, shared) = answers;

  assert_eq!(filed["structuredContent"]["title"], "Harness notes", "{filed}");
  assert_eq!(
    found["structuredContent"]["items"][0]["id"], filed["structuredContent"]["id"],
    "{found}"
  );
  assert_eq!(
    content["structuredContent"]["content"], "V2hhdCB0aGUgaGFybmVzcyAqZm91bmQqLg==",
    "{content}"
  );
  assert!(
    shared["structuredContent"]["url"]
      .as_str()
      .is_some_and(|url| url.starts_with("https://")),
    "{shared}"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_guards_a_link_with_a_password_and_takes_it_off_through_the_tools() {
  let service = Service::new().await;
  let address = service.listening().await;
  let answers = tokio::task::spawn_blocking(move || {
    let (mut server, _) = Server::started(&address);
    let mut call = |id: i64, name: &str, arguments: Value| {
      server.send(json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments },
      }));
      server.answer(id)["result"].clone()
    };
    let filed = call(
      2,
      "artifact_file",
      json!({ "body": { "kind": "record", "title": "Guarded notes", "body": "Words.", "actorName": "tester", "labels": {} } }),
    );
    let id = filed["structuredContent"]["id"].clone();
    let shared = call(3, "artifact_share", json!({ "documentId": id, "password": "open sesame" }));
    let token = shared["structuredContent"]["token"].clone();
    let short = call(4, "artifact_share_password", json!({ "token": token, "password": "abc" }));
    let changed = call(5, "artifact_share_password", json!({ "token": token, "password": "another one" }));
    let off = call(6, "artifact_share_password", json!({ "token": token }));

    (shared, short, changed, off)
  })
  .await
  .expect("the harness ran");
  let (shared, short, changed, off) = answers;

  assert_eq!(shared["structuredContent"]["password"], true, "{shared}");
  assert_eq!(short["isError"], true, "{short}");
  assert_eq!(changed["structuredContent"]["password"], true, "{changed}");
  assert_eq!(off["structuredContent"]["password"], false, "{off}");
  assert_eq!(off["structuredContent"]["url"], shared["structuredContent"]["url"], "{off}");
}

// A small picture's bytes, in base64 as the attach tool takes them.
fn picture() -> String {
  let mut bytes = std::io::Cursor::new(Vec::new());

  image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 40, 40, 255]))
    .write_to(&mut bytes, image::ImageFormat::Png)
    .expect("the picture is written");

  base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes.into_inner())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_the_body_names_nowhere_is_refused_by_the_attach_tool_and_one_it_names_is_attached() {
  let service = Service::new().await;
  let address = service.listening().await;
  let answers = tokio::task::spawn_blocking(move || {
    let (mut server, _) = Server::started(&address);
    let mut call = |id: i64, name: &str, arguments: Value| {
      server.send(json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments },
      }));
      server.answer(id)["result"].clone()
    };
    let filed = call(
      2,
      "artifact_file",
      json!({ "body": { "kind": "record", "title": "A report", "body": "The plan:\n\n![The plan](plan.png)\n\nThe site as [read aloud](<site%20notes.ogg>).\n", "actorName": "tester", "labels": {} } }),
    );
    let id = filed["structuredContent"]["id"].clone();
    let attach = |name: &str, media: &str, content: String| json!({ "documentId": id, "name": name, "mediaType": media, "content": content });
    let sound = || "T2dnUwAC".to_owned();
    let mut head = attach("narration.ogg", "audio/ogg", sound());
    head["role"] = json!("head");
    let undrawn = call(3, "artifact_attach", attach("other.png", "image/png", picture()));
    let drawn = call(4, "artifact_attach", attach("plan.png", "image/png", picture()));
    let unlinked = call(5, "artifact_attach", attach("other.ogg", "audio/ogg", sound()));
    let linked = call(6, "artifact_attach", attach("site notes.ogg", "audio/ogg", sound()));
    let heard = call(7, "artifact_attach", head);

    (undrawn, drawn, unlinked, linked, heard)
  })
  .await
  .expect("the harness ran");
  let (undrawn, drawn, unlinked, linked, heard) = answers;

  assert_eq!(undrawn["isError"], true, "{undrawn}");
  assert!(undrawn.to_string().contains("draws or links no file named other.png"), "{undrawn}");
  assert_eq!(drawn["structuredContent"]["name"], "plan.png", "{drawn}");
  assert_eq!(unlinked["isError"], true, "{unlinked}");
  assert!(unlinked.to_string().contains("draws or links no file named other.ogg"), "{unlinked}");
  assert_eq!(linked["structuredContent"]["name"], "site notes.ogg", "{linked}");
  assert_eq!(heard["structuredContent"]["name"], "narration.ogg", "a head sound is attached: {heard}");

  let kept: Value = service.call(reqwest::Method::GET, "/documents/1/attachments", None).await.json();

  assert_eq!(
    kept["items"].as_array().map(Vec::len),
    Some(3),
    "the refused files were not attached: {kept}"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_harness_publishes_a_document_from_a_file_and_answers_its_link() {
  let service = Service::new().await;
  let address = service.listening().await;
  let folder = tempfile::tempdir().expect("a folder of the machine's own");
  let file = folder.path().join("quarterlies.md");

  std::fs::write(&file, "# Quarterlies\n\nWhat the *quarter* came to.\n").expect("the document's file");
  let path = file.display().to_string();
  let answers = tokio::task::spawn_blocking(move || {
    let (mut server, _) = Server::started(&address);
    let mut call = |id: i64, name: &str, arguments: Value| {
      server.send(json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments },
      }));
      server.answer(id)["result"].clone()
    };
    let published = call(
      2,
      "artifact_publish",
      json!({ "title": "Quarterlies", "description": "What the quarter came to.", "path": path, "actorName": "tester" }),
    );
    let both = call(
      3,
      "artifact_publish",
      json!({ "title": "Twice", "body": "Words.", "path": path, "actorName": "tester" }),
    );

    (published, both)
  })
  .await
  .expect("the harness ran");
  let (published, both) = answers;
  let document = &published["structuredContent"]["document"];
  let share = &published["structuredContent"]["share"];

  assert_eq!(document["title"], "Quarterlies", "{published}");
  assert_eq!(document["description"], "What the quarter came to.", "{published}");
  assert_eq!(share["expiresAt"], Value::Null, "{published}");
  assert!(share["url"].as_str().is_some_and(|url| url.starts_with("https://")), "{published}");
  assert_eq!(both["isError"], true, "{both}");
}

// A harness's program outlives its turns: the server reads the turn its agent's place records at each call, so a
// file named by `path` is judged for the supervisor of the turn the call is made in, and for none before any turn
// stands.
#[tokio::test(flavor = "multi_thread")]
async fn a_path_is_judged_for_the_turn_the_agents_place_records_at_each_call() {
  let service = Service::new().await;
  let address = service.listening().await;
  let folder = tempfile::tempdir().expect("the account's own folder");
  let place = tempfile::tempdir().expect("the agent's place");
  let file = folder.path().join("notes.md");

  std::fs::write(&file, "# Notes\n\nWords of the turn.\n").expect("the document's file");

  let (receiver, asked) = crate::ground::receiver(json!({
    "account": CALLER,
    "administrator": false,
    "folders": [folder.path().to_string_lossy()],
  }))
  .await;
  let path = file.display().to_string();
  let place_path = place.path().to_path_buf();
  let answers = tokio::task::spawn_blocking(move || {
    let held = place_path.display().to_string();
    let (mut server, _) = Server::started_for(
      &address,
      &[
        ("BMO_OWNER_ACCOUNT", CALLER),
        ("BMO_AGENT_PLACE", &held),
        ("RECEIVER_ADDRESS", &receiver),
        ("RECEIVER_TOKEN", "receiver-token"),
      ],
    );
    let mut call = |id: i64| {
      server.send(json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {
          "name": "artifact_publish",
          "arguments": { "title": "Notes", "path": path, "actorName": "tester" },
        },
      }));
      server.answer(id)["result"].clone()
    };
    let turn = |agent: &str| {
      let record = json!({ "person": false, "endedAt": 1, "env": { "BMO_TURN_AGENT": agent } });

      std::fs::write(place_path.join("run.json"), record.to_string()).expect("the turn is recorded");
    };
    let before = call(2);

    turn("agent-a");

    let first = call(3);

    turn("agent-b");

    let second = call(4);

    (before, first, second)
  })
  .await
  .expect("the harness ran");
  let (before, first, second) = answers;

  assert_eq!(before["isError"], true, "{before}");
  assert!(before.to_string().contains("ground-unknown"), "{before}");
  assert!(first["structuredContent"]["document"]["id"].is_i64(), "{first}");
  assert!(second["structuredContent"]["document"]["id"].is_i64(), "{second}");
  assert_eq!(
    *asked.lock().expect("the asks"),
    [
      "/acting-account",
      "/acting-account?supervisor=agent-a",
      "/acting-account?supervisor=agent-b"
    ]
  );
}

// The structured answer, or the text of a refusal, of one tool call to a server started for `owner`.
async fn filed_for(owner: &'static [(&'static str, &'static str)]) -> Value {
  let service = Service::new().await;
  let address = service.listening().await;

  tokio::task::spawn_blocking(move || {
    let (mut server, _) = Server::started_for(&address, owner);

    server.send(json!({
      "jsonrpc": "2.0", "id": 2, "method": "tools/call",
      "params": { "name": "artifact_file", "arguments": { "body": { "kind": "record", "title": "Notes", "body": "Words.", "actorName": "tester", "labels": {} } } },
    }));
    server.answer(2)["result"].clone()
  })
  .await
  .expect("the harness ran")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_started_for_a_unit_files_the_units_document() {
  let filed = filed_for(&[("BMO_OWNER_UNIT", "77")]).await;

  assert_eq!(filed["structuredContent"]["ownerUnit"], 77, "{filed}");
  assert_eq!(filed["structuredContent"]["owner"], Value::Null, "{filed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_started_for_no_owner_is_refused_a_filing_saying_so() {
  let refused = filed_for(&[]).await;

  assert_eq!(refused["isError"], true, "{refused}");
  assert!(refused.to_string().contains("names no owner"), "{refused}");
}

#[test]
fn a_tool_whose_service_does_not_answer_is_a_tool_error_and_bad_arguments_are_a_bad_request() {
  let (mut server, _) = Server::started("http://[::1]:9");

  server.send(json!({
    "jsonrpc": "2.0", "id": 2, "method": "tools/call",
    "params": { "name": "artifact_document", "arguments": { "documentId": 1 } },
  }));

  let unreached = server.answer(2);

  assert_eq!(unreached["result"]["isError"], true, "{unreached}");

  server.send(json!({
    "jsonrpc": "2.0", "id": 3, "method": "tools/call",
    "params": { "name": "artifact_document", "arguments": { "documentId": "one" } },
  }));

  let refused = server.answer(3);
  let text: Value =
    serde_json::from_str(refused["result"]["content"][0]["text"].as_str().expect("a text")).expect("JSON");

  assert_eq!(
    (refused["result"]["isError"].clone(), text["code"].clone()),
    (json!(true), json!("bad-request"))
  );
}
