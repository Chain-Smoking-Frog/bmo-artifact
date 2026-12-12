//! Whom one call reaches on this machine, and how the file its `path` names is opened (`docs/api.md`,
//! 「The artifact verb」 and 「The harness plugin」): the folders the receiver answers as the account's own, the
//! machine whole for the hand that keeps it, and the one sentence for a path beyond that ground.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use bmo_artifact::client::{ActingFor, ArtifactClient};
use bmo_artifact::ground::{self, Boundary, Ground, OUTSIDE, UNKNOWN};
use bmo_artifact::mcp::tool::{ToolFailure, tools};
use bmo_artifact::settings::{SETTINGS_FILE, Settings};

use crate::support::ROOT;
use crate::support::cli::{Ran, cli};
use crate::support::service::{CALLER, Service};

const MINE: &str = "what the account wrote";
const PRIVATE: &str = "what the owner wrote";
const ACCOUNT: &str = "60";

/// A folder of the test's own, one account's home inside it, and the owner's file outside that home.
struct Scratch {
  root: PathBuf,
  home: PathBuf,
}

impl Scratch {
  fn new(name: &str) -> Self {
    let made = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ground-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).expect("the scratch folder stands");

    let root = std::fs::canonicalize(&made).expect("the scratch folder is reached");
    let home = root.join("home");

    std::fs::create_dir_all(&home).expect("the home folder stands");
    std::fs::create_dir_all(root.join("owner")).expect("the owner's folder stands");
    std::fs::write(home.join("notes.md"), MINE).expect("the account's file is written");
    std::fs::write(root.join("owner/secret.md"), PRIVATE).expect("the owner's file is written");

    Self { root, home }
  }

  fn mine(&self) -> PathBuf {
    self.home.join("notes.md")
  }

  fn private(&self) -> PathBuf {
    self.root.join("owner/secret.md")
  }

  /// The standing of a call that reaches this account's home and nothing else.
  fn own(&self) -> Ground {
    Ground::own(vec![self.home.clone()])
  }
}

impl Drop for Scratch {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.root);
  }
}

fn word(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

/// Why a call was refused, as its caller reads it.
fn why(failure: ToolFailure) -> String {
  match failure {
    ToolFailure::Arguments(why) => why,
    ToolFailure::Client(why) => format!("the service: {why}"),
  }
}

/// The receiver standing at an address of the test's own, answering one acting-account body and keeping every
/// path it was asked for.
pub(crate) async fn receiver(answer: Value) -> (String, Arc<Mutex<Vec<String>>>) {
  #[derive(Clone)]
  struct Held {
    answer: Value,
    asked: Arc<Mutex<Vec<String>>>,
  }

  let asked: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
  let held = Held {
    answer,
    asked: asked.clone(),
  };
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the receiver stands");
  let address = format!("http://{}", listener.local_addr().expect("its address"));

  tokio::spawn(async move {
    axum::serve(
      listener,
      Router::new()
        .route(
          "/acting-account",
          get(|State(held): State<Held>, uri: Uri| async move {
            held.asked.lock().expect("the asks").push(
              uri
                .path_and_query()
                .map(|held| held.as_str().to_owned())
                .unwrap_or_else(|| uri.path().to_owned()),
            );

            Json(held.answer.clone())
          }),
        )
        .with_state(held),
    )
    .await
    .expect("the receiver answers");
  });

  (address, asked)
}

/// The receiver answering nothing of the supervisor it is asked for.
async fn unknown_receiver() -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the receiver stands");
  let address = format!("http://{}", listener.local_addr().expect("its address"));

  tokio::spawn(async move {
    axum::serve(
      listener,
      Router::new().route(
        "/acting-account",
        get(|| async {
          (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": "unknown-supervisor", "error": "no such supervisor" })),
          )
        }),
      ),
    )
    .await
    .expect("the receiver answers");
  });

  address
}

/// The service keeping every body it was filed with, answering nothing of its own, and answering `standing` of
/// `GET /ground` where one is given and nothing where none is.
async fn service(standing: Option<Value>) -> (String, Arc<Mutex<Vec<Value>>>) {
  #[derive(Clone)]
  struct Held {
    filed: Arc<Mutex<Vec<Value>>>,
    standing: Option<Value>,
  }

  let filed: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
  let held = Held {
    filed: filed.clone(),
    standing,
  };
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("the service stands");
  let address = format!("http://{}", listener.local_addr().expect("its address"));

  tokio::spawn(async move {
    axum::serve(
      listener,
      Router::new()
        .route(
          "/publications",
          post(|State(held): State<Held>, body: String| async move {
            let read: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

            held.filed.lock().expect("the filings").push(read);

            StatusCode::INTERNAL_SERVER_ERROR
          }),
        )
        .route(
          "/ground",
          get(|State(held): State<Held>| async move {
            match held.standing.clone() {
              Some(standing) => (StatusCode::OK, Json(standing)),
              None => {
                (StatusCode::NOT_FOUND, Json(json!({ "code": "not-found", "error": "no such route" })))
              }
            }
          }),
        )
        .with_state(held),
    )
    .await
    .expect("the service answers");
  });

  (address, filed)
}

fn boundary(address: &str) -> Boundary {
  Boundary {
    address: address.to_owned(),
    token: "a-token".to_owned(),
    old_token: None,
  }
}

/// One call of the publish entry, as the harness makes it.
async fn publish(
  acting: ActingFor,
  receiver: Option<Boundary>,
  address: &str,
  arguments: Value,
) -> Result<Value, ToolFailure> {
  let tool = tools()
    .into_iter()
    .find(|tool| tool.name == "artifact_publish")
    .expect("the entry stands");
  let client = ArtifactClient::new(address, "a-token")
    .for_account(match &acting {
      ActingFor::Account(account) => Some(account.clone()),
      _ => None,
    })
    .with_receiver(receiver);

  tool.call(client, arguments).await
}

fn answer(account: i64, folders: Vec<String>) -> Value {
  json!({ "supervisor": "agent-a", "account": account, "administrator": false, "folders": folders })
}

#[test]
fn a_file_of_somebody_else_is_refused_without_saying_whether_it_stands() {
  let scratch = Scratch::new("outside");
  let ground = scratch.own();
  let link = scratch.home.join("looks-mine.md");

  std::os::unix::fs::symlink(scratch.private(), &link).expect("the link is laid");

  let named = [
    word(&scratch.private()),
    word(&scratch.root.join("owner/absent.md")),
    word(&scratch.root.join("nowhere/at/all.md")),
    word(&link),
    format!("{}/../../owner/secret.md", scratch.home.display()),
    "./outside-of-every-ground.md".to_owned(),
  ];

  for path in named {
    assert_eq!(ground.read(&path).expect_err("nothing beyond the ground opens"), OUTSIDE, "{path}");
  }

  assert_eq!(
    std::fs::read(scratch.private()).expect("the owner's file stands"),
    PRIVATE.as_bytes(),
    "nothing was read"
  );
}

#[test]
fn a_file_of_the_callers_own_ground_is_read_whole() {
  let scratch = Scratch::new("own");
  let ground = scratch.own();

  assert_eq!(ground.read(&word(&scratch.mine())).unwrap(), MINE.as_bytes());
  assert_eq!(ground.read(&format!("{}/./notes.md", scratch.home.display())).unwrap(), MINE.as_bytes());
  assert_eq!(
    ground.read(&format!("{}/../home/notes.md", scratch.home.display())).unwrap(),
    MINE.as_bytes()
  );

  // A folder and a file that is simply not there in the caller's own folder are the machine's own business,
  // answered by what failed and not by the sentence that hides whether a file stands.
  for named in [word(&scratch.home), word(&scratch.home.join("absent.md"))] {
    let refused = ground.read(&named).expect_err("neither holds text");

    assert!(!refused.starts_with(OUTSIDE), "{refused}");
  }
}

#[test]
fn a_hand_keeping_the_machine_whole_reaches_every_file() {
  let scratch = Scratch::new("machine");

  assert_eq!(Ground::whole_machine().read(&word(&scratch.private())).unwrap(), PRIVATE.as_bytes());
}

#[test]
fn the_answer_says_whom_the_call_reaches() {
  let scratch = Scratch::new("standing");
  let home = vec![word(&scratch.home)];

  // The turn of the account that keeps the machine whole opens every path, as it always did.
  let administrator =
    Ground::standing(&json!({ "account": 1, "administrator": true }), "1", Some("agent-a"))
      .expect("an administrator's turn keeps the machine");

  assert_eq!(administrator.read(&word(&scratch.private())).unwrap(), PRIVATE.as_bytes());

  // A hand standing in no turn reaches every path only where its own account is the one that keeps the machine.
  assert!(
    Ground::standing(&json!({ "supervisor": null, "account": 1, "administrator": true }), "1", None)
      .is_ok(),
    "the answer for the deployment's own hand names the administrator"
  );
  let unturned =
    Ground::standing(&json!({ "supervisor": null, "account": 1, "administrator": true }), ACCOUNT, None)
      .expect_err("another account standing in no turn has no answered ground");
  assert!(unturned.starts_with(UNKNOWN) && unturned.contains("`body`"), "{unturned}");

  // An answer about the administrator's account grants nothing to a call filing for another one.
  let borrowed =
    Ground::standing(&json!({ "account": 1, "administrator": true }), ACCOUNT, Some("owner-agent"))
      .expect_err("another account's standing is not this call's ground");
  assert!(borrowed.contains("whose turn runs as owner-agent"), "{borrowed}");

  // A turn's own account reaches the folders the receiver answered for it, and nothing beside them.
  let own = Ground::standing(&answer(60, home.clone()), ACCOUNT, Some("agent-a"))
    .expect("the turn's folders are its own");

  assert_eq!(own.read(&word(&scratch.mine())).unwrap(), MINE.as_bytes());
  assert_eq!(
    own.read(&word(&scratch.private())).expect_err("the owner's file is beyond them"),
    OUTSIDE
  );

  // Three answers refuse the call rather than let it reach everything.
  let other = Ground::standing(&answer(77, home.clone()), ACCOUNT, Some("agent-a"))
    .expect_err("a turn of another account is not this call's ground");
  assert!(other.starts_with(UNKNOWN) && other.contains("other than the 60"), "{other}");

  let empty =
    Ground::standing(&answer(60, vec![]), ACCOUNT, Some("agent-a")).expect_err("no folder is no ground");
  assert!(empty.starts_with(UNKNOWN) && empty.contains("no folder"), "{empty}");

  assert_eq!(
    ground::folders(&answer(60, home)),
    vec![scratch.home.clone()],
    "the answer's folders are read as given"
  );
}

#[tokio::test]
async fn a_turns_ground_is_asked_once_of_the_receiver_and_holds_the_call_to_it() {
  let scratch = Scratch::new("ask");
  let (address, asked) = receiver(answer(60, vec![word(&scratch.home)])).await;

  let client =
    ArtifactClient::new("http://127.0.0.1:9", "a-token").acting(ActingFor::Account(ACCOUNT.to_owned()));
  let ground = Ground::asking(&client, Some(&boundary(&address)), Some("agent-a"), false)
    .await
    .expect("the turn's folders");

  assert_eq!(ground.read(&word(&scratch.mine())).unwrap(), MINE.as_bytes());
  assert_eq!(
    ground.read(&word(&scratch.private())).expect_err("the owner's file is no ground"),
    OUTSIDE
  );
  assert_eq!(
    *asked.lock().expect("the asks"),
    ["/acting-account?supervisor=agent-a".to_owned()],
    "the ground is asked once, for the turn's supervisor"
  );
}

#[tokio::test]
async fn a_receiver_that_refuses_leaves_the_call_without_a_ground() {
  let scratch = Scratch::new("refusal");
  let client =
    ArtifactClient::new("http://127.0.0.1:9", "a-token").acting(ActingFor::Account(ACCOUNT.to_owned()));
  let why = Ground::asking(&client, Some(&boundary(&unknown_receiver().await)), Some("agent-a"), false)
    .await
    .expect_err("an unanswered supervisor is no ground");

  assert!(why.starts_with(UNKNOWN) && why.contains("no such supervisor"), "{why}");
  assert_eq!(std::fs::read(scratch.private()).expect("the owner's file stands"), PRIVATE.as_bytes());
}

#[test]
fn the_settings_name_the_receiver_and_its_token_is_read_as_it_stands() {
  let scratch = Scratch::new("settings");
  let token = scratch.root.join("receiver.token");

  std::fs::write(&token, "a#token$value\n").expect("the token stands");

  let dir = tempfile::tempdir().expect("a settings folder");
  let kept = std::fs::read_to_string(Path::new(ROOT).join(SETTINGS_FILE)).expect("the committed settings");

  std::fs::write(
    dir.path().join(SETTINGS_FILE),
    format!(
      "{kept}\n[receiver]\naddress = \"http://127.0.0.1:9\"\ntoken_file = \"{}\"\n",
      token.display()
    ),
  )
  .expect("the receiver is named");

  let settings = Settings::read(dir.path(), Some(HashMap::new())).expect("the settings read");
  let named = ground::boundary(&settings).expect("the settings name a receiver");

  assert_eq!(named.address, "http://127.0.0.1:9");
  assert_eq!(named.token, "a#token$value", "a mark and a sign are part of a token, not a directive");
}

#[tokio::test]
async fn a_publish_that_names_a_file_without_a_turn_files_nothing() {
  let scratch = Scratch::new("entry");
  let (service, filed) = service(None).await;
  let (address, asked) = receiver(answer(60, vec![word(&scratch.home)])).await;

  let refused = publish(
    ActingFor::Account(ACCOUNT.to_owned()),
    Some(boundary(&address)),
    &service,
    json!({ "title": "Notes", "path": word(&scratch.mine()), "actorName": "agent-a" }),
  )
  .await
  .expect_err("a hand standing in no turn has no answered ground");

  let said = why(refused);

  assert!(said.starts_with(UNKNOWN), "no turn, no ground: {said}");
  assert!(filed.lock().expect("the filings").is_empty(), "nothing was filed");
  assert_eq!(
    *asked.lock().expect("the asks"),
    ["/acting-account".to_owned()],
    "the ask is made for the deployment's own hand, no supervisor being named"
  );
}

#[tokio::test]
async fn a_publish_that_names_a_file_by_a_hand_acting_for_no_owner_opens_it() {
  let scratch = Scratch::new("entry-machine");
  let (service, filed) = service(None).await;

  let failed = publish(
    ActingFor::Nobody,
    None,
    &service,
    json!({ "title": "Notes", "path": word(&scratch.private()), "actorName": "tester" }),
  )
  .await
  .expect_err("the stand-in service answers nothing of its own");

  let filed = filed.lock().expect("the filings").clone();

  assert_eq!(filed.len(), 1, "a person's own step files the file it names: {filed:?}");
  assert_eq!(filed[0]["body"], PRIVATE, "{filed:?}");
  let said = why(failed);

  assert!(said.starts_with("the service:"), "the filing was reached: {said}");
}

#[tokio::test]
async fn a_publish_of_words_alone_asks_nothing_of_any_receiver() {
  let (service, filed) = service(None).await;

  let failed = publish(
    ActingFor::Account(ACCOUNT.to_owned()),
    None,
    &service,
    json!({ "title": "Words", "body": "# Words\n", "actorName": "agent-a" }),
  )
  .await
  .expect_err("the stand-in service answers nothing of its own");

  assert_eq!(filed.lock().expect("the filings").len(), 1, "the words went filing");
  let said = why(failed);

  assert!(said.starts_with("the service:"), "{said}");
}

#[tokio::test]
async fn a_call_that_names_a_file_where_no_receiver_is_named_files_nothing() {
  let scratch = Scratch::new("no-boundary");
  let (service, filed) = service(None).await;

  let refused = publish(
    ActingFor::Account(ACCOUNT.to_owned()),
    None,
    &service,
    json!({ "title": "Notes", "path": word(&scratch.mine()), "actorName": "agent-a" }),
  )
  .await
  .expect_err("a ground that cannot be read opens nothing");

  let said = why(refused);

  assert!(said.starts_with(UNKNOWN), "no receiver named, nothing opened: {said}");
  assert!(filed.lock().expect("the filings").is_empty(), "nothing was filed");
}

// Where no receiver is named anywhere a call reads, the service itself answers whether the account it acts for
// is the platform administrator (`docs/api.md`, "The ground"): the administrator's file opens whole, as it
// always has, and any other account is refused rather than reaching the machine.

#[tokio::test]
async fn a_publish_where_no_receiver_is_named_files_for_an_administrator_the_service_answers() {
  let scratch = Scratch::new("no-receiver-admin");
  let (service, filed) = service(Some(json!({ "account": CALLER, "administrator": true }))).await;

  let failed = publish(
    ActingFor::Account(CALLER.to_owned()),
    None,
    &service,
    json!({ "title": "Notes", "path": word(&scratch.private()), "actorName": "tester" }),
  )
  .await
  .expect_err("the stand-in service answers nothing of its own");

  let filed = filed.lock().expect("the filings").clone();

  assert_eq!(filed.len(), 1, "the administrator's file is filed whole: {filed:?}");
  assert_eq!(filed[0]["body"], PRIVATE, "{filed:?}");
  let said = why(failed);

  assert!(said.starts_with("the service:"), "{said}");
}

#[tokio::test]
async fn a_publish_where_no_receiver_is_named_files_nothing_for_an_account_that_is_no_administrator() {
  let scratch = Scratch::new("no-receiver-other");
  let (service, filed) = service(Some(json!({ "account": ACCOUNT, "administrator": false }))).await;

  let refused = publish(
    ActingFor::Account(ACCOUNT.to_owned()),
    None,
    &service,
    json!({ "title": "Notes", "path": word(&scratch.mine()), "actorName": "agent-a" }),
  )
  .await
  .expect_err("a ground that cannot be read opens nothing");

  let said = why(refused);

  assert!(said.starts_with(UNKNOWN), "no receiver named, no administrator: {said}");
  assert!(filed.lock().expect("the filings").is_empty(), "nothing was filed");
}

#[tokio::test]
async fn an_administrator_answer_about_another_account_grants_nothing_to_this_one() {
  let scratch = Scratch::new("no-receiver-borrowed");
  let (service, filed) = service(Some(json!({ "account": CALLER, "administrator": true }))).await;

  let refused = publish(
    ActingFor::Account(ACCOUNT.to_owned()),
    None,
    &service,
    json!({ "title": "Notes", "path": word(&scratch.mine()), "actorName": "agent-a" }),
  )
  .await
  .expect_err("another account's standing is not this call's ground");

  let said = why(refused);

  assert!(said.starts_with(UNKNOWN), "{said}");
  assert!(filed.lock().expect("the filings").is_empty(), "nothing was filed");
}

#[tokio::test]
async fn the_service_answers_the_standing_of_the_account_a_call_acts_for() {
  let service = Service::new().await;

  // A call on the service's token naming the administrator's account is answered the administrator it is.
  let answered = service.call_with(reqwest::Method::GET, "/ground", None, &[("owner-key", CALLER)]).await;

  assert_eq!(answered.status, axum::http::StatusCode::OK, "the route answered {}", answered.status);
  let standing: Value = answered.json();

  assert_eq!(standing["account"], CALLER, "{standing}");
  assert_eq!(standing["administrator"], true, "{standing}");

  // An account the account service knows no other of is no administrator.
  let answered = service.call_with(reqwest::Method::GET, "/ground", None, &[("owner-key", "60")]).await;

  assert_eq!(answered.status, axum::http::StatusCode::OK);
  let standing: Value = answered.json();

  assert_eq!(standing["account"], "60", "{standing}");
  assert_eq!(standing["administrator"], false, "{standing}");

  // A call naming no owner stands for no account, and no standing is answered for it.
  let answered = service.call_naming_no_owner(reqwest::Method::GET, "/ground", None).await;

  assert_eq!(answered.status, axum::http::StatusCode::OK);
  let standing: Value = answered.json();

  assert_eq!(standing["account"], Value::Null, "{standing}");
  assert_eq!(standing["administrator"], false, "{standing}");
}

// `bmo-artifact html-read` as a caller runs it: the page it names and the folder its pictures are written
// into are opened beneath the ground the receiver answers, as every path a filing call names
// (`docs/api.md`, 「The artifact verb」).

/// A page carrying one picture inside itself as a data address.
const PAGE: &str =
  "<title>Gallery</title><p>Words of the page</p><img src=\"data:image/png;base64,aGVsbG8=\">";

/// The environment a call of the turn of a supervisor of `ACCOUNT` runs in, the receiver at `address`
/// answering its ground.
fn html_read_env(address: &str) -> Vec<(&'static str, String)> {
  vec![
    ("BMO_OWNER_ACCOUNT", ACCOUNT.to_owned()),
    ("BMO_TURN_AGENT", "agent-a".to_owned()),
    ("RECEIVER_ADDRESS", address.to_owned()),
    ("RECEIVER_TOKEN", "a-token".to_owned()),
  ]
}

fn read_page(env: &[(&str, String)], args: &[&str]) -> Ran {
  cli(env, &[["html-read"].as_slice(), args].concat(), None)
}

// The CLI run blocks its thread while the receiver it names answers on the test's own runtime, so these run
// on a runtime with threads beside the test's, as `artifact doc`'s ground tests run.
#[tokio::test(flavor = "multi_thread")]
async fn html_read_opens_its_page_and_its_pictures_folder_beneath_the_callers_own_ground() {
  let scratch = Scratch::new("html-own");
  let (address, asked) = receiver(answer(60, vec![word(&scratch.home)])).await;

  let page = scratch.home.join("page.html");

  std::fs::write(&page, PAGE).expect("the page stands");

  let pictures = scratch.home.join("drawn");
  let ran = read_page(
    &html_read_env(&address),
    &[page.to_str().expect("a path"), "--pictures", pictures.to_str().expect("a path")],
  );

  assert!(ran.ok, "{}", ran.err);
  assert!(ran.out.contains("title: Gallery"), "{}", ran.out);
  assert!(
    ran
      .out
      .contains(&format!("pictures: 1 inside the page, written to {}", pictures.display())),
    "{}",
    ran.out
  );
  assert_eq!(
    std::fs::read(pictures.join("picture-01.png")).expect("the picture is written"),
    b"hello".to_vec(),
    "the picture stands under the reading's name"
  );
  assert_eq!(
    *asked.lock().expect("the asks"),
    ["/acting-account?supervisor=agent-a".to_owned()],
    "the ground is asked once, for the turn's supervisor"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn html_read_refuses_a_page_beyond_the_ground_without_saying_what_stands_there() {
  let scratch = Scratch::new("html-outside");
  let (address, _asked) = receiver(answer(60, vec![word(&scratch.home)])).await;
  let env = html_read_env(&address);

  let owner_page = scratch.root.join("owner/page.html");

  std::fs::write(&owner_page, PAGE).expect("the owner's page stands");

  // A page of another's, one that is nowhere, and one led out of the caller's own folder by `..` are
  // answered alike, and nothing of the file is said.
  for named in [
    word(&owner_page),
    word(&scratch.root.join("owner/nowhere.html")),
    word(&scratch.home.join("../owner/page.html")),
  ] {
    let refused = read_page(&env, &[&named]);

    assert!(!refused.ok, "{named}");
    assert_eq!(refused.code, Some(1), "{named}");
    assert!(refused.err.contains(OUTSIDE), "{}", refused.err);
    assert!(
      !refused.err.contains("No such file") && !refused.err.contains("os error"),
      "the refusal says nothing of the file: {}",
      refused.err
    );
  }

  assert_eq!(
    std::fs::read(scratch.private()).expect("the owner's file stands"),
    PRIVATE.as_bytes(),
    "nothing was read"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn html_read_refuses_a_pictures_folder_beyond_the_ground_and_makes_nothing_for_it() {
  let scratch = Scratch::new("html-pictures");
  let (address, _asked) = receiver(answer(60, vec![word(&scratch.home)])).await;
  let env = html_read_env(&address);

  let page = scratch.home.join("page.html");

  std::fs::write(&page, PAGE).expect("the page stands");

  let beyond = scratch.root.join("pictures");
  let page_word = word(&page);
  let beyond_word = word(&beyond);
  let refused = read_page(&env, &[&page_word, "--pictures", &beyond_word]);

  assert!(!refused.ok, "{}", refused.out);
  assert!(refused.err.contains(OUTSIDE), "{}", refused.err);
  assert!(!beyond.exists(), "no folder was made beyond the ground");
}

#[tokio::test]
async fn a_run_the_job_runner_holds_and_a_hand_filing_under_a_unit_keep_the_machine_whole() {
  let scratch = Scratch::new("hands");
  let boundary = boundary("http://127.0.0.1:9");

  let held = {
    let client =
      ArtifactClient::new("http://127.0.0.1:9", "a-token").acting(ActingFor::Account(ACCOUNT.to_owned()));
    Ground::asking(&client, Some(&boundary), Some("agent-a"), true)
      .await
      .expect("a job's run is the deployment's own hand")
  };

  assert_eq!(held.read(&word(&scratch.private())).unwrap(), PRIVATE.as_bytes());

  let unit = {
    let client = ArtifactClient::new("http://127.0.0.1:9", "a-token").acting(ActingFor::Unit(5));
    Ground::asking(&client, Some(&boundary), None, false)
      .await
      .expect("a unit's hand stands for no account")
  };

  assert_eq!(unit.read(&word(&scratch.private())).unwrap(), PRIVATE.as_bytes());
}

// The turn a program stands in is the one its agent's place records, and the process's own variables only where
// no place is named (`docs/api.md`, 「The artifact verb」).

fn place_with(record: &str) -> tempfile::TempDir {
  let place = tempfile::tempdir().expect("the agent's place");

  std::fs::write(place.path().join("run.json"), record).expect("the run is recorded");
  place
}

fn turn_in(place: &tempfile::TempDir, environment: &[(&str, &str)]) -> ground::Turn {
  let held = place.path().to_string_lossy().into_owned();

  ground::Turn::read(Some(&held), |name| {
    environment.iter().find(|(held, _)| *held == name).map(|(_, value)| (*value).to_owned())
  })
}

#[test]
fn the_turn_is_read_from_the_places_record_before_the_environment() {
  let place = place_with(r#"{"person":false,"env":{"BMO_TURN_AGENT":"bmo"}}"#);

  assert_eq!(
    turn_in(&place, &[("BMO_TURN_AGENT", "other"), ("BMO_TASK_LOCKED", "1")]),
    ground::Turn {
      agent: Some("bmo".to_owned()),
      held: false
    }
  );

  let job = place_with(r#"{"person":false,"env":{"BMO_TASK_LOCKED":"1"}}"#);

  assert_eq!(
    turn_in(&job, &[]),
    ground::Turn {
      agent: None,
      held: true
    }
  );
}

#[test]
fn a_turn_a_person_typed_and_a_place_that_does_not_read_are_no_turn() {
  let typed = place_with(r#"{"person":true,"env":{"BMO_TURN_AGENT":"bmo"}}"#);
  let broken = place_with("not json");
  let empty = tempfile::tempdir().expect("a place with no record");
  let blank = place_with(r#"{"person":false,"env":{"BMO_TURN_AGENT":"  "}}"#);
  let environment = [("BMO_TURN_AGENT", "other"), ("BMO_TASK_LOCKED", "1")];

  for place in [&typed, &broken, &empty, &blank] {
    assert_eq!(turn_in(place, &environment), ground::Turn::default());
  }
}

#[test]
fn the_process_variables_name_the_turn_where_no_place_is_named() {
  let turn = ground::Turn::read(None, |name| (name == "BMO_TURN_AGENT").then(|| "agent-a".to_owned()));

  assert_eq!(
    turn,
    ground::Turn {
      agent: Some("agent-a".to_owned()),
      held: false
    }
  );
}
