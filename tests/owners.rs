//! Owners and unit shares (`docs/artifact.md`, "Owners" and "Unit shares"; `docs/api.md`, "Readers" and "Unit
//! shares"): who reaches a document is what the account service's relations answer. A document filed for an account
//! is read by that account and by whoever the account service lets edit everything; shared with a unit it is read by
//! everyone under it; a share stays inside the owner's company, a move and a withdrawal count from the next call, a
//! document with no owner is reached through the platform's relation alone, `Owner-Role` makes nobody more, the
//! owner's company's tree carries each unit's picture, and the units are asked of a stand-in account service.

use crate::support;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use bmo_artifact::store::unit_shares;
use serde_json::{Value, json};
use support::accounts::Directory;
use support::service::{CONSOLE_TOKEN, Service, TOKEN};

/// The company the owner stands in.
const COMPANY: i64 = 1;
/// A unit of the company.
const TEAM: i64 = 2;
/// A unit under the team.
const PART: i64 = 3;
/// Another unit of the company, beside the team.
const BESIDE: i64 = 4;
/// Another company.
const ELSEWHERE: i64 = 9;

/// The owner, standing in the part.
const OWNER: &str = "11";
/// A colleague in the same part.
const COLLEAGUE: &str = "12";
/// A person standing in the team, above the part.
const ABOVE: &str = "13";
/// A person standing in the unit beside the team.
const ASIDE: &str = "14";
/// A person of another company.
const OUTSIDER: &str = "15";
/// The platform administrator, standing in the company itself.
const ADMINISTRATOR: &str = "1";

// The company's tree, another company, and the people placed in them.
async fn organisation() -> (Arc<Directory>, String) {
  let directory = Arc::new(Directory::default());

  directory.unit(COMPANY, "Company", None);
  directory.unit(TEAM, "Team", Some(COMPANY));
  directory.unit(PART, "Part", Some(TEAM));
  directory.unit(BESIDE, "Beside", Some(COMPANY));
  directory.unit(ELSEWHERE, "Elsewhere", None);

  for (user, unit) in
    [(OWNER, PART), (COLLEAGUE, PART), (ABOVE, TEAM), (ASIDE, BESIDE), (OUTSIDER, ELSEWHERE)]
  {
    directory.place(user, unit);
  }

  directory.place(ADMINISTRATOR, COMPANY);
  directory.administrator(ADMINISTRATOR);

  let address = directory.listening().await;

  (directory, address)
}

// A document filed by a holder of the service's token for `owner`; where none is named, one with no owner.
async fn filed(service: &Service, title: &str, owner: Option<&str>) -> Value {
  let Some(owner) = owner else {
    return service.unowned(title).await;
  };
  let headers = [("owner-key", owner)];
  let made = service
    .call_with(
      Method::POST,
      "/documents",
      Some(
        json!({ "kind": "record", "title": title, "body": "Words.", "actorName": "tester", "labels": {} }),
      ),
      &headers,
    )
    .await;

  assert_eq!(made.status, StatusCode::CREATED, "{}", made.json());

  made.json()
}

fn id_of(document: &Value) -> i64 {
  document["id"].as_i64().expect("an id")
}

// A call the console relays for a signed-in reader of the role and account given.
async fn as_reader(
  service: &Service,
  role: &str,
  user: &str,
  method: Method,
  path: &str,
  body: Option<Value>,
) -> (StatusCode, Value) {
  let answered = service
    .call_by(Some(CONSOLE_TOKEN), method, path, body, &[("owner-role", role), ("owner-key", user)])
    .await;
  let json = if answered.status == StatusCode::NO_CONTENT { Value::Null } else { answered.json() };

  (answered.status, json)
}

// A call the console relays for the platform administrator.
async fn administers(
  service: &Service,
  method: Method,
  path: &str,
  body: Option<Value>,
) -> (StatusCode, Value) {
  as_reader(service, "administrator", ADMINISTRATOR, method, path, body).await
}

async fn reads(service: &Service, user: &str, path: &str) -> (StatusCode, Value) {
  as_reader(service, "member", user, Method::GET, path, None).await
}

fn ids(page: &Value) -> Vec<i64> {
  page["items"]
    .as_array()
    .expect("items")
    .iter()
    .filter_map(|item| item["id"].as_i64())
    .collect()
}

#[tokio::test]
async fn a_new_document_is_read_by_its_owner_alone() {
  let (directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let document = filed(&service, "Private", Some(OWNER)).await;
  let id = id_of(&document);
  let path = format!("/documents/{id}");

  assert_eq!(document["owner"], OWNER);

  let (status, read) = reads(&service, OWNER, &path).await;

  assert_eq!(status, StatusCode::OK);
  assert!(read.get("permission").is_none(), "the owner reads it wholly: {read}");

  // No other account reads it before it is shared: not a colleague, not one standing above, not one beside.
  for (role, user) in [("member", COLLEAGUE), ("member", ABOVE), ("member", ASIDE)] {
    for listing in ["/documents".to_owned(), format!("/documents?q=%23{id}")] {
      let (_, listed) = as_reader(&service, role, user, Method::GET, &listing, None).await;

      assert!(!ids(&listed).contains(&id), "{user} {listing}");
    }

    let (status, absent) = as_reader(&service, role, user, Method::GET, &path, None).await;

    assert_eq!(status, StatusCode::NOT_FOUND, "{user}");
    assert_eq!(absent["error"], format!("there is no document {id}"));
  }

  // A supervisor acting for another account reads no more than that account, and a call naming no owner reads
  // nothing no link opens.
  let other = service.call_with(Method::GET, &path, None, &[("owner-key", COLLEAGUE)]).await;

  assert_eq!(other.status, StatusCode::NOT_FOUND);
  assert_eq!(
    service.call_naming_no_owner(Method::GET, &path, None).await.status,
    StatusCode::NOT_FOUND
  );

  let (_, owned) = reads(&service, OWNER, "/documents").await;

  assert_eq!(ids(&owned), [id]);

  // The owner's relations stand at the account service, written when the document was first decided on.
  assert!(
    directory.relations().contains(&(
      format!("artifact/document:{id}"),
      "owner".to_owned(),
      format!("user:{OWNER}")
    )),
    "{:?}",
    directory.relations()
  );
}

#[tokio::test]
async fn a_unit_share_opens_the_document_to_everyone_under_the_unit() {
  let (directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let id = id_of(&filed(&service, "For the team", Some(OWNER)).await);
  let path = format!("/documents/{id}");
  let units = format!("/documents/{id}/units");
  let (status, page) =
    as_reader(&service, "member", OWNER, Method::POST, &units, Some(json!({ "units": [TEAM] }))).await;

  assert_eq!(status, StatusCode::OK, "{page}");
  assert_eq!(page["items"][0]["unit"], TEAM);
  assert_eq!(page["items"][0]["documentId"], id);

  for user in [COLLEAGUE, ABOVE] {
    let (status, read) = reads(&service, user, &path).await;

    assert_eq!(status, StatusCode::OK, "{user}");
    assert_eq!(read["permission"], "read");

    let (_, listed) = reads(&service, user, "/documents").await;

    assert_eq!(ids(&listed), [id]);
    assert_eq!(listed["items"][0]["permission"], "read");
  }

  assert_eq!(reads(&service, ASIDE, &path).await.0, StatusCode::NOT_FOUND);
  assert_eq!(reads(&service, OUTSIDER, &path).await.0, StatusCode::NOT_FOUND);

  // One who reads through the unit shares nothing on.
  let (status, refused) =
    as_reader(&service, "member", COLLEAGUE, Method::POST, &units, Some(json!({ "units": [BESIDE] })))
      .await;

  assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
  assert_eq!(
    as_reader(
      &service,
      "member",
      COLLEAGUE,
      Method::POST,
      "/shares",
      Some(json!({ "documentId": id }))
    )
    .await
    .0,
    StatusCode::FORBIDDEN
  );

  // A person moved out of the unit reads by the unit they stand in now.
  directory.place(COLLEAGUE, BESIDE);

  assert_eq!(reads(&service, COLLEAGUE, &path).await.0, StatusCode::NOT_FOUND);

  // The company opens it to everyone of the company, and to nobody outside it.
  as_reader(&service, "member", OWNER, Method::POST, &units, Some(json!({ "units": [COMPANY] }))).await;

  assert_eq!(reads(&service, ASIDE, &path).await.0, StatusCode::OK);

  assert_eq!(reads(&service, OUTSIDER, &path).await.0, StatusCode::NOT_FOUND);

  let (_, listed) = as_reader(&service, "member", OWNER, Method::GET, &units, None).await;
  let shared: Vec<i64> = listed["items"]
    .as_array()
    .expect("items")
    .iter()
    .filter_map(|unit| unit["unit"].as_i64())
    .collect();

  assert_eq!(shared, [TEAM, COMPANY]);

  // Taking a unit off stops whoever read through it alone, at once.
  let (status, _) =
    as_reader(&service, "member", OWNER, Method::DELETE, &format!("{units}/{COMPANY}"), None).await;

  assert_eq!(status, StatusCode::NO_CONTENT);
  assert_eq!(reads(&service, ASIDE, &path).await.0, StatusCode::NOT_FOUND);
  assert_eq!(reads(&service, ABOVE, &path).await.0, StatusCode::OK, "the team's share stands");
  assert_eq!(
    as_reader(&service, "member", OWNER, Method::DELETE, &format!("{units}/{COMPANY}"), None)
      .await
      .0,
    StatusCode::NOT_FOUND
  );
}

#[tokio::test]
async fn every_share_stays_inside_the_owners_company() {
  let (_directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let id = id_of(&filed(&service, "Inside", Some(OWNER)).await);
  let units = format!("/documents/{id}/units");
  let members = format!("/documents/{id}/members");

  let (status, refused) =
    as_reader(&service, "member", OWNER, Method::POST, &units, Some(json!({ "units": [ELSEWHERE] }))).await;

  assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
  assert_eq!(refused["code"], "other-company");

  let (status, refused) =
    as_reader(&service, "member", OWNER, Method::POST, &units, Some(json!({ "units": [77] }))).await;

  assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");

  let (status, refused) = as_reader(
    &service,
    "member",
    OWNER,
    Method::POST,
    &members,
    Some(json!({ "users": [COLLEAGUE, OUTSIDER], "permission": "read" })),
  )
  .await;

  assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
  assert_eq!(refused["code"], "other-company");
  assert_eq!(
    reads(&service, COLLEAGUE, &format!("/documents/{id}")).await.0,
    StatusCode::NOT_FOUND,
    "nothing was stored"
  );

  let (status, _) = as_reader(
    &service,
    "member",
    OWNER,
    Method::POST,
    &members,
    Some(json!({ "users": [ASIDE], "permission": "read" })),
  )
  .await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(reads(&service, ASIDE, &format!("/documents/{id}")).await.1["permission"], "read");
  assert_eq!(
    as_reader(&service, "member", ASIDE, Method::GET, &members, None).await.0,
    StatusCode::FORBIDDEN
  );
}

#[tokio::test]
async fn a_document_with_no_owner_stays_the_administrators() {
  let (_directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let document = filed(&service, "Earlier", None).await;
  let id = id_of(&document);
  let path = format!("/documents/{id}");

  assert_eq!(document["owner"], Value::Null);

  // The administrator reads it wholly, as the account service answers the platform's relation.
  let (status, read) = administers(&service, Method::GET, &path, None).await;

  assert_eq!(status, StatusCode::OK);
  assert!(read.get("permission").is_none());

  let (_, listed) = administers(&service, Method::GET, "/documents", None).await;

  assert_eq!(ids(&listed), [id]);
  assert!(listed["items"][0].get("permission").is_none(), "{listed}");
  assert_eq!(reads(&service, OWNER, &path).await.0, StatusCode::NOT_FOUND);

  // The administrator shares it with members as before, and with no unit, since it belongs to no company.
  let (status, _) = as_reader(
    &service,
    "administrator",
    ADMINISTRATOR,
    Method::POST,
    &format!("{path}/members"),
    Some(json!({ "users": [OUTSIDER], "permission": "read" })),
  )
  .await;

  assert_eq!(status, StatusCode::OK);
  assert_eq!(reads(&service, OUTSIDER, &path).await.0, StatusCode::OK);

  let (status, refused) = as_reader(
    &service,
    "administrator",
    ADMINISTRATOR,
    Method::POST,
    &format!("{path}/units"),
    Some(json!({ "units": [COMPANY] })),
  )
  .await;

  assert_eq!(status, StatusCode::CONFLICT, "{refused}");
}

#[tokio::test]
async fn the_administrator_reaches_every_accounts_document_wholly() {
  let (_directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let id = id_of(&filed(&service, "Kept apart", Some(OWNER)).await);
  let path = format!("/documents/{id}");
  let (status, read) = administers(&service, Method::GET, &path, None).await;

  assert_eq!(status, StatusCode::OK, "{read}");
  assert!(read.get("permission").is_none(), "{read}");

  let (_, listed) = administers(&service, Method::GET, "/documents", None).await;

  assert_eq!(ids(&listed), [id]);
  assert!(listed["items"][0].get("permission").is_none(), "{listed}");

  let changed = service
    .call_with(
      Method::PATCH,
      &path,
      Some(json!({ "title": "Kept apart, changed", "labels": {} })),
      &[("owner-key", ADMINISTRATOR)],
    )
    .await;

  assert_eq!(changed.status, StatusCode::OK, "{}", changed.json());
}

#[tokio::test]
async fn owner_role_from_the_caller_makes_no_account_the_administrator() {
  let (_directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let platform = id_of(&filed(&service, "The platform's", None).await);
  let theirs = id_of(&filed(&service, "Elsewhere alone", Some(OUTSIDER)).await);
  let claimed = [("owner-role", "administrator"), ("owner-key", COLLEAGUE)];

  // Through the console and on the service's token alike, the header claims what the account service denies.
  for token in [Some(CONSOLE_TOKEN), Some(TOKEN)] {
    for id in [platform, theirs] {
      let read = service.call_by(token, Method::GET, &format!("/documents/{id}"), None, &claimed).await;

      assert_eq!(read.status, StatusCode::NOT_FOUND, "{token:?} {id}");
    }

    let listed = service.call_by(token, Method::GET, "/documents", None, &claimed).await;

    assert_eq!(ids(&listed.json()), Vec::<i64>::new(), "{token:?}");
  }
}

#[tokio::test]
async fn the_owner_picks_units_from_its_companys_tree() {
  let (directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let id = id_of(&filed(&service, "To share", Some(OWNER)).await);
  let tree = format!("/documents/{id}/company-units");
  let (status, offered) = as_reader(&service, "member", OWNER, Method::GET, &tree, None).await;

  assert_eq!(status, StatusCode::OK, "{offered}");
  assert_eq!(offered["company"], COMPANY);
  assert_eq!(
    offered["units"],
    json!([
      { "id": COMPANY, "name": "Company", "parent": null },
      { "id": TEAM, "name": "Team", "parent": COMPANY },
      { "id": PART, "name": "Part", "parent": TEAM },
      { "id": BESIDE, "name": "Beside", "parent": COMPANY },
    ])
  );

  // A unit made after counts from the next ask, since no tree is kept.
  directory.unit(5, "New", Some(BESIDE));

  let (_, again) = as_reader(&service, "member", OWNER, Method::GET, &tree, None).await;

  assert_eq!(again["units"][4], json!({ "id": 5, "name": "New", "parent": BESIDE }));

  // Nobody else reads the tree through the document: one it is shared with is refused, one it is not finds nothing.
  as_reader(
    &service,
    "member",
    OWNER,
    Method::POST,
    &format!("/documents/{id}/units"),
    Some(json!({ "units": [PART] })),
  )
  .await;

  assert_eq!(reads(&service, COLLEAGUE, &tree).await.0, StatusCode::FORBIDDEN);
  assert_eq!(reads(&service, ASIDE, &tree).await.0, StatusCode::NOT_FOUND);

  // A document with no owner belongs to no company.
  let earlier = id_of(&filed(&service, "Earlier", None).await);
  let (status, refused) =
    administers(&service, Method::GET, &format!("/documents/{earlier}/company-units"), None).await;

  assert_eq!(status, StatusCode::CONFLICT, "{refused}");
}

// A small PNG picture's bytes.
fn png() -> Vec<u8> {
  let mut bytes = Vec::new();

  image::RgbImage::from_pixel(4, 4, image::Rgb([20, 120, 200]))
    .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
    .expect("a png");
  bytes
}

#[tokio::test]
async fn a_unit_of_the_tree_carries_its_picture_served_through_the_document() {
  let (directory, accounts) = organisation().await;
  let picture = png();

  directory.picture(TEAM, &picture, "image/png", "1700");
  directory.picture(ELSEWHERE, &picture, "image/png", "1800");

  let service = Service::with_accounts(&accounts).await;
  let id = id_of(&filed(&service, "To share", Some(OWNER)).await);
  let (status, offered) =
    as_reader(&service, "member", OWNER, Method::GET, &format!("/documents/{id}/company-units"), None)
      .await;
  let address = format!("/documents/{id}/company-units/{TEAM}/picture?v=1700");

  assert_eq!(status, StatusCode::OK, "{offered}");
  assert_eq!(
    offered["units"][1],
    json!({ "id": TEAM, "name": "Team", "parent": COMPANY, "picture": address })
  );
  // A unit keeping no picture carries none.
  assert_eq!(offered["units"][0].get("picture"), None);

  let headers = [("owner-role", "member"), ("owner-key", OWNER)];
  let served = service.call_by(Some(CONSOLE_TOKEN), Method::GET, &address, None, &headers).await;

  assert_eq!(served.status, StatusCode::OK);
  assert_eq!(served.bytes, picture);
  assert_eq!(served.header("content-type"), "image/png");
  assert!(served.header("cache-control").contains("immutable"));

  // A unit keeping none is not found, a unit of another company is refused, and nobody else reaches either.
  let at = |unit: i64| format!("/documents/{id}/company-units/{unit}/picture");

  assert_eq!(reads(&service, OWNER, &at(COMPANY)).await.0, StatusCode::NOT_FOUND);
  assert_eq!(reads(&service, OWNER, &at(ELSEWHERE)).await.0, StatusCode::UNPROCESSABLE_ENTITY);
  assert_eq!(reads(&service, ASIDE, &at(TEAM)).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_the_owner_changes_a_document_and_an_account_reaches_no_whole_store() {
  let (_directory, accounts) = organisation().await;
  let service = Service::with_accounts(&accounts).await;
  let id = id_of(&filed(&service, "Mine", Some(OWNER)).await);
  let path = format!("/documents/{id}");
  let rewrite = json!({ "title": "Changed", "labels": {} });

  as_reader(
    &service,
    "member",
    OWNER,
    Method::POST,
    &format!("{path}/units"),
    Some(json!({ "units": [PART] })),
  )
  .await;

  let shared = service
    .call_with(Method::PATCH, &path, Some(rewrite.clone()), &[("owner-key", COLLEAGUE)])
    .await;

  assert_eq!(shared.status, StatusCode::FORBIDDEN, "{}", shared.json());

  let stranger = service.call_with(Method::DELETE, &path, None, &[("owner-key", ASIDE)]).await;

  assert_eq!(stranger.status, StatusCode::NOT_FOUND);

  let owned = service.call_with(Method::PATCH, &path, Some(rewrite), &[("owner-key", OWNER)]).await;

  assert_eq!(owned.status, StatusCode::OK, "{}", owned.json());
  assert_eq!(owned.json()["title"], "Changed");

  for whole in ["/events?limit=1", "/scopes/anything"] {
    let refused = service.call_with(Method::GET, whole, None, &[("owner-key", OWNER)]).await;

    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{whole}");
  }

  let imported = service
    .call_with(
      Method::POST,
      "/imports",
      Some(json!({ "url": "https://pages.invalid/a", "actorName": "tester" })),
      &[("owner-key", OWNER)],
    )
    .await
    .json();
  let import = format!("/imports/{}", imported["id"]);

  assert_eq!(
    service.call_with(Method::GET, &import, None, &[("owner-key", OWNER)]).await.status,
    StatusCode::OK
  );
  assert_eq!(
    service.call_with(Method::GET, &import, None, &[("owner-key", COLLEAGUE)]).await.status,
    StatusCode::NOT_FOUND
  );
}

#[tokio::test]
async fn a_unit_read_the_account_service_does_not_answer_is_refused() {
  // An account service that answers nothing: every read its relations decide is refused rather than guessed, the
  // owner's own among them.
  let service = Service::with_accounts("http://127.0.0.1:9").await;

  // Filing an owned document asks the account service where its files are kept, so none is filed while it answers
  // nothing; the two documents are filed with no owner and given their owners in the table.
  let refused = service
    .call_with(
      Method::POST,
      "/documents",
      Some(
        json!({ "kind": "record", "title": "Mine", "body": "Words.", "actorName": "tester", "labels": {} }),
      ),
      &[("owner-key", OWNER)],
    )
    .await;

  assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{}", refused.json());

  let mine = id_of(&filed(&service, "Mine", None).await);
  let theirs = id_of(&filed(&service, "Theirs", None).await);
  let platform = id_of(&filed(&service, "The platform's", None).await);

  for (id, owner) in [(mine, OWNER), (theirs, ASIDE)] {
    service
      .scratch
      .run(r#"UPDATE "searches" SET "owner" = $1 WHERE "id" = $2"#, vec![owner.into(), id.into()])
      .await;
  }

  let db = service.standing.db().expect("the database");

  unit_shares::add(db, theirs, &[COMPANY], 0).await.expect("the unit share is kept");

  for (role, user, id) in [
    ("member", OWNER, mine),
    ("member", OWNER, theirs),
    ("administrator", ADMINISTRATOR, platform),
  ] {
    let (status, failed) =
      as_reader(&service, role, user, Method::GET, &format!("/documents/{id}"), None).await;

    assert_eq!(status, StatusCode::BAD_GATEWAY, "{user}: {failed}");
    assert_eq!(failed["code"], "upstream-failed");
  }

  let answered = service
    .call_with(
      Method::POST,
      &format!("/documents/{mine}/units"),
      Some(json!({ "units": [TEAM] })),
      &[("owner-key", OWNER)],
    )
    .await;

  assert_eq!(answered.status, StatusCode::BAD_GATEWAY, "{}", answered.json());
}
