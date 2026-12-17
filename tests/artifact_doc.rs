//! `bmo artifact doc` as a job's shell runs it (`docs/api.md`, "The artifact verb"): a document filed with its link
//! printed, a page filed as it stands, one rewritten under its number keeping its link, the files it attaches, the
//! owner its environment names, and the words it refuses.

use crate::support;

use std::path::Path;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::Method;
use axum::routing::get;
use serde_json::{Value, json};
use support::ROOT;
use support::accounts::Directory;
use support::cli::{Ran, cli};
use support::service::{CALLER, SHARE_ADDRESS, Service, TOKEN};

/// The account whose supervisor files in the ground test, and the folder it is answered as its own.
const FILER: &str = "31";

fn file(root: &tempfile::TempDir, name: &str, words: &str) -> String {
  let path = root.path().join(name);

  std::fs::write(&path, words).expect("the file is written");

  path.to_str().expect("a path").to_owned()
}

async fn run(address: &str, args: &[&str]) -> Ran {
  run_for(address, Some(("BMO_OWNER_ACCOUNT", CALLER)), args).await
}

// The verb run as a person's own step on their own machine, which the receiver answers as keeping the machine
// whole: its files are read from wherever they stand, and the filer it prints is the shell's own name.
async fn run_for(address: &str, owner: Option<(&'static str, &str)>, args: &[&str]) -> Ran {
  let filer = owner.map_or(CALLER, |(_, owner)| owner);

  run_named(
    address,
    owner,
    &standing(json!({ "account": filer, "administrator": true })).await,
    None,
    args,
  )
  .await
}

// The verb run with the receiver at `receiver` answering its ground, in `turn`'s supervisor's turn where one is
// named; the receiver's address goes in the environment the call is handed.
async fn run_named(
  address: &str,
  owner: Option<(&'static str, &str)>,
  receiver: &str,
  turn: Option<&str>,
  args: &[&str],
) -> Ran {
  let mut env = vec![
    ("BMO_ARTIFACT_SERVER__LISTEN", address.trim_start_matches("http://").to_owned()),
    ("BMO_ARTIFACT_SERVER__TOKEN", TOKEN.to_owned()),
    ("USER", "tester".to_owned()),
    ("RECEIVER_ADDRESS", receiver.to_owned()),
    ("RECEIVER_TOKEN", "receiver-token".to_owned()),
  ];

  env.extend(turn.map(|name| ("BMO_TURN_AGENT", name.to_owned())));
  env.extend(owner.map(|(variable, owner)| (variable, owner.to_owned())));

  let args: Vec<String> = ["artifact", "doc"]
    .into_iter()
    .map(str::to_owned)
    .chain(args.iter().map(|word| (*word).to_owned()))
    .collect();

  tokio::task::spawn_blocking(move || {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();

    cli(&env, &words, None)
  })
  .await
  .expect("the command ran")
}

/// The receiver standing at an address of the test's own, answering `answer` for the turn's supervisor.
async fn standing(answer: Value) -> String {
  #[derive(Clone)]
  struct Held(Value);

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the receiver stands");
  let address = format!("http://{}", listener.local_addr().expect("its address"));

  tokio::spawn(async move {
    axum::serve(
      listener,
      Router::new()
        .route("/acting-account", get(|State(held): State<Held>| async move { Json(held.0.clone()) }))
        .with_state(Held(answer)),
    )
    .await
    .expect("the receiver answers");
  });

  address
}

/// The receiver answering that the turn of a supervisor of `account` reaches `folder` of this machine and
/// nothing else.
async fn reaches(folder: &Path, account: &str) -> String {
  standing(json!({
    "supervisor": "agent-a",
    "account": account,
    "administrator": false,
    "folders": [folder.to_string_lossy()],
  }))
  .await
}

fn number(ran: &Ran) -> i64 {
  ran
    .out
    .lines()
    .next()
    .and_then(|line| line.strip_prefix("document "))
    .and_then(|rest| rest.split(':').next())
    .and_then(|id| id.parse().ok())
    .unwrap_or_else(|| panic!("no number in {:?}", ran.out))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_document_is_filed_its_link_printed_and_a_rewrite_keeps_the_link() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "note.md", "# Words\n\nThe first words.\n");
  let filed = run(&address, &["--title", "A note", "--body", &body, "--chat", "56"]).await;

  assert!(filed.ok, "{}", filed.err);

  let id = number(&filed);
  let link = filed.out.lines().nth(1).expect("the link").to_owned();

  assert!(link.starts_with(SHARE_ADDRESS), "{link}");

  let document: Value = service.call(Method::GET, &format!("/documents/{id}"), None).await.json();

  assert_eq!(document["kind"], "record");
  assert_eq!(document["scope"], "56");
  assert_eq!(document["actorName"], "tester");

  let again = file(&root, "again.md", "# Words\n\nOther words.\n");
  let id_word = id.to_string();
  let rewritten = run(&address, &["--replace", &id_word, "--body", &again]).await;

  assert!(rewritten.ok, "{}", rewritten.err);
  assert_eq!(number(&rewritten), id);
  assert_eq!(
    rewritten.out.lines().nth(1),
    Some(link.as_str()),
    "the same link serves the newest words"
  );
}

// Whether a password guards the link of document `id`.
async fn guarded(service: &Service, id: i64) -> Value {
  let links: Value = service.call(Method::GET, &format!("/shares?documentId={id}"), None).await.json();

  links["items"][0]["password"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_read_from_a_file_guards_the_link_and_a_rewrite_takes_it_off() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "note.md", "# Words\n\nThe first words.\n");
  let secret = file(&root, "secret.txt", "open sesame\n");
  let filed = run(&address, &["--title", "A note", "--body", &body, "--password-file", &secret]).await;

  assert!(filed.ok, "{}", filed.err);

  let id = number(&filed);
  let link = filed.out.lines().nth(1).expect("the link").to_owned();
  let token = link.rsplit('/').next().expect("a token");

  assert_eq!(guarded(&service, id).await, json!(true));
  assert_eq!(
    service
      .call(Method::GET, &format!("/shares/{token}/pass?password=open%20sesame"), None)
      .await
      .status,
    axum::http::StatusCode::OK,
    "the password is the file's first line, its line end left off"
  );

  let id_word = id.to_string();
  let both = run(
    &address,
    &["--replace", &id_word, "--body", &body, "--password-file", &secret, "--no-password"],
  )
  .await;

  assert!(!both.ok, "{}", both.out);

  let opened = run(&address, &["--replace", &id_word, "--body", &body, "--no-password"]).await;

  assert!(opened.ok, "{}", opened.err);
  assert_eq!(opened.out.lines().nth(1), Some(link.as_str()));
  assert_eq!(guarded(&service, id).await, json!(false));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_of_an_account_files_as_its_user_and_rewrites_only_what_it_owns() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "note.md", "# Words\n\nThe first words.\n");
  let filed =
    run_for(&address, Some(("BMO_OWNER_ACCOUNT", "31")), &["--title", "Mine", "--body", &body]).await;

  assert!(filed.ok, "{}", filed.err);

  let id = number(&filed).to_string();
  let document: Value = service
    .call_with(Method::GET, &format!("/documents/{id}"), None, &[("owner-key", "31")])
    .await
    .json();

  assert_eq!(document["owner"], "31");

  let again = file(&root, "again.md", "# Words\n\nOther words.\n");
  let other =
    run_for(&address, Some(("BMO_OWNER_ACCOUNT", "32")), &["--replace", &id, "--body", &again]).await;

  assert_eq!(
    other.code,
    Some(1),
    "another account's supervisor reaches no such document: {}",
    other.out
  );

  let own =
    run_for(&address, Some(("BMO_OWNER_ACCOUNT", "31")), &["--replace", &id, "--body", &again]).await;

  assert!(own.ok, "{}", own.err);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_of_a_unit_files_as_its_unit_and_one_of_no_owner_files_nothing() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "note.md", "# Words\n\nThe first words.\n");
  let filed =
    run_for(&address, Some(("BMO_OWNER_UNIT", "77")), &["--title", "Ours", "--body", &body]).await;

  assert!(filed.ok, "{}", filed.err);

  let document: Value = service
    .call_with(Method::GET, &format!("/documents/{}", number(&filed)), None, &[("owner-unit", "77")])
    .await
    .json();

  assert_eq!((&document["ownerUnit"], &document["owner"]), (&Value::from(77), &Value::Null));

  let refused = run_for(&address, None, &["--title", "Nobody's", "--body", &body]).await;

  assert_eq!(refused.code, Some(1), "{}", refused.out);
  assert!(refused.err.contains("names no owner"), "{}", refused.err);
  assert!(refused.out.is_empty(), "{}", refused.out);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_filed_as_it_stands_and_what_it_refuses_files_nothing() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let page = file(&root, "page.html", "<!doctype html><title>A page</title><p>Words</p>");
  let filed = run(&address, &["--title", "A page", "--html", &page]).await;

  assert!(filed.ok, "{}", filed.err);

  let document: Value =
    service.call(Method::GET, &format!("/documents/{}", number(&filed)), None).await.json();

  assert_eq!(document["kind"], "page");

  let both = run(&address, &["--title", "Both", "--html", &page, "--body", &page]).await;

  assert_eq!(both.code, Some(1), "{}", both.err);

  let untitled = run(&address, &["--html", &page]).await;

  assert_eq!(untitled.code, Some(1), "{}", untitled.err);

  let gone = run(&address, &["--title", "Gone", "--body", "/no/such/file.md"]).await;

  assert_eq!(gone.code, Some(1), "{}", gone.err);
}

fn picture(root: &tempfile::TempDir, name: &str) -> String {
  let path = root.path().join(name);

  image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 40, 40, 255]))
    .save_with_format(&path, image::ImageFormat::Png)
    .expect("the picture is written");

  path.to_str().expect("a path").to_owned()
}

async fn kept(service: &Service, id: i64) -> Vec<(String, String)> {
  let page: Value = service.call(Method::GET, &format!("/documents/{id}/attachments"), None).await.json();

  page["items"]
    .as_array()
    .expect("a page of attachments")
    .iter()
    .map(|one| {
      (
        one["name"].as_str().unwrap_or_default().to_owned(),
        one["kind"].as_str().unwrap_or_default().to_owned(),
      )
    })
    .collect()
}

async fn filed(service: &Service) -> usize {
  let page: Value = service.call(Method::GET, "/documents", None).await.json();

  page["items"].as_array().map_or(0, Vec::len)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_files_it_is_handed_are_attached_under_their_own_names_a_kept_name_is_replaced_and_one_is_removed()
 {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "report.md", "# Report\n\n![The plan](plan.png)\n\n[What was noted](notes.md)\n");
  let plan = picture(&root, "plan.png");
  let notes = file(&root, "notes.md", "Notes.\n");
  let filed_one =
    run(&address, &["--title", "A report", "--body", &body, "--file", &plan, "--file", &notes]).await;

  assert!(filed_one.ok, "{}", filed_one.err);

  let id = number(&filed_one);
  let lines: Vec<&str> = filed_one.out.lines().collect();

  assert_eq!(lines.len(), 4, "{}", filed_one.out);
  assert!(lines[2].starts_with("attachment ") && lines[2].ends_with(": plan.png"), "{}", lines[2]);
  assert!(lines[3].ends_with(": notes.md"), "{}", lines[3]);
  assert_eq!(
    kept(&service, id).await,
    [("plan.png".to_owned(), "image".to_owned()), ("notes.md".to_owned(), "text".to_owned())]
  );

  let id_word = id.to_string();
  let again = file(&root, "again.md", "# Report\n\n![The plan](plan.png)\n\nOther words.\n");
  let missing = run(&address, &["--replace", &id_word, "--body", &again, "--remove", "nowhere.png"]).await;

  assert_eq!(missing.code, Some(1), "{}", missing.out);
  assert!(missing.err.contains("keeps no file named nowhere.png"), "{}", missing.err);

  let kept_name = run(
    &address,
    &["--replace", &id_word, "--title", "Renamed", "--body", &again, "--file", &plan],
  )
  .await;

  assert!(kept_name.ok, "{}", kept_name.err);
  assert_eq!(
    kept_name.out.lines().nth(2),
    Some(format!("{} replaced", lines[2]).as_str()),
    "the kept file is replaced under its own number and name"
  );
  assert_eq!(kept(&service, id).await.len(), 2);

  let second = picture(&root, "plan-2.png");
  let redrawn = file(&root, "redrawn.md", "# Report\n\n![The plan, again](plan-2.png)\n");
  let rewritten = run(
    &address,
    &["--replace", &id_word, "--body", &redrawn, "--file", &second, "--remove", "plan.png"],
  )
  .await;

  assert!(rewritten.ok, "{}", rewritten.err);
  assert!(
    rewritten.out.lines().nth(2).is_some_and(|line| line.ends_with(": plan-2.png")),
    "{}",
    rewritten.out
  );
  assert!(
    rewritten.out.lines().nth(3).is_some_and(|line| line.ends_with(": plan.png removed")),
    "{}",
    rewritten.out
  );
  assert_eq!(
    kept(&service, id).await,
    [
      ("notes.md".to_owned(), "text".to_owned()),
      ("plan-2.png".to_owned(), "image".to_owned())
    ]
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_a_figure_block_marks_is_one_the_body_draws() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let plan = picture(&root, "plan.png");
  let figure = |x: &str| {
    format!(
      "# Report\n\n```figure\n{{\"image\": \"plan.png\", \"marks\": [{{\"x\": {x}, \"y\": 0.5, \"label\": \"door\"}}]}}\n```\n"
    )
  };
  // A block with a mark off its picture is drawn as code, so it draws no picture.
  let off = file(&root, "off.md", &figure("1.2"));
  let refused = run(&address, &["--title", "A report", "--body", &off, "--file", &plan]).await;

  assert!(refused.err.contains("draws or links no file named plan.png"), "{}", refused.err);

  let marked = file(&root, "marked.md", &figure("0.4"));
  let taken = run(&address, &["--title", "A report", "--body", &marked, "--file", &plan]).await;

  assert!(taken.ok, "{}", taken.err);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_the_body_does_not_draw_is_refused_and_nothing_is_filed() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "report.md", "# Report\n\nThe plan is attached: [plan.png](plan.png).\n");
  let plan = picture(&root, "plan.png");
  let notes = file(&root, "notes.md", "Notes.\n");
  let undrawn =
    run(&address, &["--title", "A report", "--body", &body, "--file", &plan, "--file", &notes]).await;

  assert_eq!(undrawn.code, Some(1), "{}", undrawn.out);
  assert!(undrawn.err.contains("draws or links no file named plan.png"), "{}", undrawn.err);
  assert!(undrawn.err.contains("![caption](name)"), "{}", undrawn.err);
  assert!(undrawn.err.contains("[what it is](name)"), "{}", undrawn.err);
  assert_eq!(filed(&service).await, 0, "nothing is filed for a refusal");

  // A file that is no picture is one the body links, and a page is held to nothing here.
  let unlinked = run(&address, &["--title", "A report", "--body", &body, "--file", &notes]).await;

  assert!(unlinked.err.contains("draws or links no file named notes.md"), "{}", unlinked.err);
  assert_eq!(filed(&service).await, 0, "nothing is filed for a refusal");

  let linking = file(&root, "linking.md", "# Report\n\n- [What was noted](notes.md)\n");
  let linked = run(&address, &["--title", "A report", "--body", &linking, "--file", &notes]).await;

  assert!(linked.ok, "{}", linked.err);

  let page = file(&root, "page.html", "<!doctype html><title>A page</title><p>Words.</p>");
  let hosted = run(&address, &["--title", "A page", "--html", &page, "--file", &plan]).await;

  assert!(hosted.ok, "{}", hosted.err);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_cannot_be_attached_files_nothing() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "note.md", "# Words\n");
  let one = file(&root, "one.txt", "One.\n");
  let other = tempfile::tempdir().expect("another folder");
  let same_name = file(&other, "one.txt", "Another.\n");
  let missing =
    run(&address, &["--title", "Missing", "--body", &body, "--file", "/no/such/picture.png"]).await;

  assert_eq!(missing.code, Some(1), "{}", missing.err);

  let twice =
    run(&address, &["--title", "Twice", "--body", &body, "--file", &one, "--file", &same_name]).await;

  assert_eq!(twice.code, Some(1), "{}", twice.err);
  assert_eq!(filed(&service).await, 0, "nothing is filed for a refusal");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_beyond_the_folders_the_receiver_answers_is_refused_without_filing() {
  let service = Service::new().await;
  let address = service.listening().await;
  let own = tempfile::tempdir().expect("the account's own folder");
  let elsewhere = tempfile::tempdir().expect("a folder of somebody else's");
  let inside = file(&own, "note.md", "# Mine\n\nThe account's own words.\n");
  let outside = file(&elsewhere, "secret.md", "# Theirs\n\nWhat the owner wrote.\n");
  let receiver = reaches(own.path(), FILER).await;
  let owner = Some(("BMO_OWNER_ACCOUNT", FILER));

  let filed =
    run_named(&address, owner, &receiver, Some("agent-a"), &["--title", "A note", "--body", &inside]).await;

  assert!(filed.ok, "a file of the answered folder is filed: {}", filed.err);

  let refused =
    run_named(&address, owner, &receiver, Some("agent-a"), &["--title", "Theirs", "--body", &outside])
      .await;

  assert!(!refused.ok, "a file beyond the answered folders is refused");
  assert_eq!(
    refused.err.matches("path-outside: the path is not one of the caller's own").count(),
    1,
    "the refusal says the one sentence and nothing of the file: {}",
    refused.err
  );
  assert!(
    std::fs::read_to_string(&outside).expect("the owner's file stands")
      == "# Theirs\n\nWhat the owner wrote.\n",
    "nothing of it was read"
  );

  let unturned = run_named(
    &address,
    owner,
    &no_answer().await,
    Some("agent-a"),
    &["--title", "Theirs", "--body", &inside],
  )
  .await;

  assert!(!unturned.ok, "a ground that cannot be answered files nothing");
  assert!(unturned.err.contains("ground-unknown"), "{}", unturned.err);
}

/// The receiver answering a supervisor it knows nothing of: the body names no account and no folder.
async fn no_answer() -> String {
  standing(json!({ "code": "unknown-supervisor", "error": "no such supervisor" })).await
}

// A supervisor's program carries no turn variable: the turn stands in its agent's place, which names the
// supervisor the receiver is asked for and the name the document is filed by.
#[tokio::test(flavor = "multi_thread")]
async fn a_supervisors_turn_is_read_from_its_place_and_files_by_its_name() {
  let service = Service::new().await;
  let address = service.listening().await;
  let own = tempfile::tempdir().expect("the account's own folder");
  let place = tempfile::tempdir().expect("the agent's place");
  let body = file(&own, "note.md", "# Mine\n\nThe supervisor's words.\n");
  let (receiver, asked) = crate::ground::receiver(json!({
    "account": FILER,
    "administrator": false,
    "folders": [own.path().to_string_lossy()],
  }))
  .await;

  std::fs::write(
    place.path().join("run.json"),
    json!({ "person": false, "endedAt": 1, "env": { "BMO_TURN_AGENT": "agent-a" } }).to_string(),
  )
  .expect("the turn is recorded");

  let env = vec![
    ("BMO_ARTIFACT_SERVER__LISTEN", address.trim_start_matches("http://").to_owned()),
    ("BMO_ARTIFACT_SERVER__TOKEN", TOKEN.to_owned()),
    ("USER", "tester".to_owned()),
    ("RECEIVER_ADDRESS", receiver),
    ("RECEIVER_TOKEN", "receiver-token".to_owned()),
    ("BMO_OWNER_ACCOUNT", FILER.to_owned()),
    ("BMO_AGENT_PLACE", place.path().to_string_lossy().into_owned()),
  ];
  let ran = tokio::task::spawn_blocking(move || {
    cli(&env, &["artifact", "doc", "--title", "A note", "--body", &body], None)
  })
  .await
  .expect("the command ran");

  assert!(ran.ok, "{}", ran.err);
  assert_eq!(*asked.lock().expect("the asks"), ["/acting-account?supervisor=agent-a"]);

  let document: Value = service
    .call_with(Method::GET, &format!("/documents/{}", number(&ran)), None, &[("owner-key", FILER)])
    .await
    .json();

  assert_eq!(document["actorName"], "agent-a");
}

// A supervisor of another account stands in a room's own program, whose place is named after the room and not the
// supervisor: its turn is the agent its `run.json` names, the receiver is asked for that agent, and the answer is
// judged against the account its program holds. An answer for another account refuses the filing.
#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_of_another_account_in_a_rooms_own_place_is_known_by_its_turns_agent() {
  const OTHER: &str = "42";

  let service = Service::new().await;
  let address = service.listening().await;
  let own = tempfile::tempdir().expect("the account's own folder");
  let places = tempfile::tempdir().expect("the agent places");
  let place = places.path().join("own--141_agent-b");
  let body = file(&own, "note.md", "# Mine\n\nThe other supervisor's words.\n");
  let answer = |account: &str| json!({ "account": account, "administrator": false, "folders": [own.path().to_string_lossy()] });

  std::fs::create_dir_all(&place).expect("the place stands");
  std::fs::write(
    place.join("run.json"),
    json!({ "person": false, "endedAt": 1, "env": { "BMO_TURN_AGENT": "agent-b" } }).to_string(),
  )
  .expect("the turn is recorded");

  let run = |receiver: String| {
    let env = vec![
      ("BMO_ARTIFACT_SERVER__LISTEN", address.trim_start_matches("http://").to_owned()),
      ("BMO_ARTIFACT_SERVER__TOKEN", TOKEN.to_owned()),
      ("RECEIVER_ADDRESS", receiver),
      ("RECEIVER_TOKEN", "receiver-token".to_owned()),
      ("BMO_OWNER_ACCOUNT", OTHER.to_owned()),
      ("BMO_AGENT_PLACE", place.to_string_lossy().into_owned()),
    ];
    let body = body.clone();

    tokio::task::spawn_blocking(move || {
      cli(&env, &["artifact", "doc", "--title", "A note", "--body", &body], None)
    })
  };
  let (receiver, asked) = crate::ground::receiver(answer(OTHER)).await;
  let ran = run(receiver).await.expect("the command ran");

  assert!(ran.ok, "{}", ran.err);
  assert_eq!(*asked.lock().expect("the asks"), ["/acting-account?supervisor=agent-b"]);

  let document: Value = service
    .call_with(Method::GET, &format!("/documents/{}", number(&ran)), None, &[("owner-key", OTHER)])
    .await
    .json();

  assert_eq!(document["actorName"], "agent-b");
  assert_eq!(document["owner"], OTHER);

  let (receiver, _) = crate::ground::receiver(answer(FILER)).await;
  let refused = run(receiver).await.expect("the command ran");

  assert!(!refused.ok, "an answer for another account files nothing");
  assert!(refused.err.contains("other than the 42"), "{}", refused.err);
}

// A filing that no --by, no turn's agent and no USER names is refused naming those three, and nothing is filed.
#[tokio::test(flavor = "multi_thread")]
async fn a_filing_with_no_filer_named_anywhere_is_refused_naming_where_one_is_named() {
  let service = Service::new().await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a folder");
  let body = file(&root, "note.md", "# Mine\n\nWords.\n");
  let receiver = standing(json!({ "account": CALLER, "administrator": true })).await;
  let env = vec![
    ("BMO_ARTIFACT_SERVER__LISTEN", address.trim_start_matches("http://").to_owned()),
    ("BMO_ARTIFACT_SERVER__TOKEN", TOKEN.to_owned()),
    ("USER", String::new()),
    ("RECEIVER_ADDRESS", receiver),
    ("RECEIVER_TOKEN", "receiver-token".to_owned()),
    ("BMO_OWNER_ACCOUNT", CALLER.to_owned()),
  ];
  let ran = tokio::task::spawn_blocking(move || {
    cli(&env, &["artifact", "doc", "--title", "A note", "--body", &body], None)
  })
  .await
  .expect("the command ran");

  assert_eq!(ran.code, Some(1), "{}", ran.err);

  for name in ["--by", "BMO_TURN_AGENT", "USER"] {
    assert!(ran.err.contains(name), "{name} in {}", ran.err);
  }

  assert_eq!(filed(&service).await, 0);
}

// A relative path of a call whose current folder cannot be read is refused naming the path and the folder, not
// read as if it stood at the root.
#[tokio::test(flavor = "multi_thread")]
async fn a_relative_file_is_refused_naming_it_where_the_current_folder_cannot_be_read() {
  let service = Service::new().await;
  let address = service.listening().await;
  let receiver = standing(json!({ "account": CALLER, "administrator": true })).await;
  let root = tempfile::tempdir().expect("a folder");
  let gone = root.path().join("gone");
  // The binary stands in a release of its own with the committed settings beside it, so it finds them from no folder.
  let release = root.path().join("release");

  std::fs::create_dir_all(release.join("bin")).expect("the release is made");
  std::fs::copy(Path::new(ROOT).join("settings.toml"), release.join("settings.toml"))
    .expect("the settings are laid");
  std::fs::copy(env!("CARGO_BIN_EXE_bmo-artifact"), release.join("bin/bmo-artifact"))
    .expect("the binary is laid");

  let binary = release.join("bin/bmo-artifact");
  let done = tokio::task::spawn_blocking(move || {
    std::process::Command::new("sh")
      .args([
        "-c",
        r#"mkdir "$1" && cd "$1" && rmdir "$1" && shift && exec "$@""#,
        "sh",
        gone.to_str().expect("a path"),
        binary.to_str().expect("a path"),
        "artifact",
        "doc",
        "--title",
        "A note",
        "--body",
        "note.md",
      ])
      .env("BMO_ARTIFACT_SERVER__LISTEN", address.trim_start_matches("http://"))
      .env("BMO_ARTIFACT_SERVER__TOKEN", TOKEN)
      .env("USER", "tester")
      .env("RECEIVER_ADDRESS", receiver)
      .env("RECEIVER_TOKEN", "receiver-token")
      .env("BMO_OWNER_ACCOUNT", CALLER)
      .stdin(std::process::Stdio::null())
      .output()
      .expect("the command ran")
  })
  .await
  .expect("the command ran");
  let err = String::from_utf8_lossy(&done.stderr);

  assert_eq!(done.status.code(), Some(1), "{err}");
  assert!(err.contains("note.md") && err.contains("current folder"), "{err}");
  assert_eq!(filed(&service).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_acting_for_an_owner_files_under_the_agencys_key() {
  let directory = std::sync::Arc::new(Directory::default());

  directory.key("agency-key", "agency");
  directory.relate("service:agency", "editor", "artifact/document:*");
  directory.relate("service:agency", "viewer", "artifact/document:*");
  directory.relate("service:agency", "act_for", &format!("artifact/user:{CALLER}"));

  let service = Service::with_key(&directory, "artifact-key").await;
  let address = service.listening().await;
  let root = tempfile::tempdir().expect("a data root");

  std::fs::create_dir_all(root.path().join("env/identity")).expect("the folder");
  std::fs::write(root.path().join("env/identity/agency.token"), "agency-key\n").expect("the key");

  let env = [
    ("BMO_ARTIFACT_SERVER__LISTEN", address.trim_start_matches("http://").to_owned()),
    ("BMO_ARTIFACT_SERVER__TOKEN", "no-such-token".to_owned()),
    ("BMO_OWNER_ACCOUNT", CALLER.to_owned()),
    ("BMO_DATA_DIR", root.path().to_str().expect("a path").to_owned()),
    ("RECEIVER_ADDRESS", standing(json!({ "account": CALLER, "administrator": true })).await),
    ("RECEIVER_TOKEN", "receiver-token".to_owned()),
    ("USER", "tester".to_owned()),
  ];
  let body = file(&root, "body.md", "Filed under the key.");
  let ran = tokio::task::spawn_blocking(move || {
    cli(&env, &["artifact", "doc", "--title", "Keyed", "--body", &body], None)
  })
  .await
  .expect("the command ran");

  assert!(ran.ok, "{} {}", ran.out, ran.err);
}
