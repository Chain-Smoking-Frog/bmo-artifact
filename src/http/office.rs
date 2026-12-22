//! Office files (`docs/api.md`, "Office files"): which kept files the office engine opens, a file opened in it for
//! a reader, the engine's page for another host's file, the engine's pages relayed to the browser, and the engine's
//! own WOPI calls for a file's facts and its bytes, under the token it was opened with.

use axum::extract::FromRequestParts;
use axum::extract::ws::WebSocketUpgrade;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use schemars::generate::SchemaGenerator;

use super::documents::{document, locate};
use super::readers::{AccountReader, Reach, Reader};
use crate::Refusal;
use crate::documents::keeper::{Replacing, replace};
use crate::events::EventKind;
use crate::links;
use crate::office::access::{ACCESS_SECONDS, Access};
use crate::office::editor::{admitted, relay, relay_socket, rest_of, socket_file};
use crate::office::live::LiveFile;
use crate::office::steps::{Run, changed_any, checked, fitted, kind_of};
use crate::office::{Office, modified_time};
use crate::plumbing::http::{Admission, BODY_LIMIT, Call, ConsoleReach, Refused, Route, Standing, answer};
use crate::plumbing::openapi::{
  Operation, bytes_answer, header, id_parameter, json_answer, json_body, query, text_parameter,
};
use crate::readings::now_seconds;
use crate::store::attachments;
use crate::wire::{
  HostedOfficeOpening, HostedOfficePage, OfficeAccessQuery, OfficeEdited, OfficeEdits, OfficeFileInfo,
  OfficeFormats, OfficeOpening, OfficeSession,
};

/// The header the engine hands back, on a save, the moment it was told the file was last written.
const TIMESTAMP_HEADER: &str = "x-cool-wopi-timestamp";

/// The engine, refused where the settings name none.
fn engine(standing: &Standing) -> Result<&Office, Refused> {
  let office = standing.office.as_ref();

  if office.stands() {
    Ok(office)
  } else {
    Err(Refused::new(
      StatusCode::SERVICE_UNAVAILABLE,
      "not-ready",
      "no office engine is set up: office.engine and office.address name none",
    ))
  }
}

/// The token carrying `access`. The token is a link: it is written as one, an editor's where it changes the file.
async fn access_token(standing: &Standing, office: &Office, access: &Access) -> Result<String, Refused> {
  let token = office.key.issue(access);
  let relation = if access.write { "editor" } else { "viewer" };

  links::issued(standing, &token, relation, access.document, access.until).await?;

  Ok(token)
}

/// The kept file one document's attachment names, at its place.
async fn kept_file(
  standing: &Standing,
  id: i64,
  attachment: i64,
) -> Result<(attachments::Kept, crate::places::Located), Refused> {
  let row = document(standing, id).await?;
  let kept = attachments::read(standing.db()?, id, attachment)
    .await?
    .ok_or_else(|| Refusal::absent(format!("document {id} keeps no attachment {attachment}")))?;
  let at = locate(standing, &row, &kept.path)?;

  Ok((kept, at))
}

pub struct ListOfficeFormats;

impl Route for ListOfficeFormats {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/office/formats";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let formats = call.standing().office.discovery().await.formats();

    Ok(answer(StatusCode::OK, &formats))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "listOfficeFormats",
      tag: "office",
      summary: "The extensions of the office files the office engine changes in place or shows alone.",
      parameters: Vec::new(),
      body: None,
      answers: vec![(200, json_answer::<OfficeFormats>(generator))],
      codes: &["unauthorized"],
    }
  }
}

crate::route!(ListOfficeFormats);

/// The engine's page with the file's WOPI address and the reader's language on it.
fn action(page: &str, source: &str, language: Option<&str>) -> String {
  let joint = if page.ends_with('?') || page.ends_with('&') {
    ""
  } else if page.contains('?') {
    "&"
  } else {
    "?"
  };
  let source = utf8_percent_encode(source, NON_ALPHANUMERIC);
  let language = language
    .filter(|language| {
      !language.is_empty() && language.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-')
    })
    .map(|language| format!("&lang={language}"))
    .unwrap_or_default();

  format!("{page}{joint}WOPISrc={source}{language}")
}

pub struct OpenOffice;

impl Route for OpenOffice {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/documents/{documentId}/attachments/{attachmentId}/office";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = call.path_id("documentId").await?;
    let attachment = call.path_id("attachmentId").await?;
    let opening: OfficeOpening = call.json().await?;
    let reader = Reader::of(&call)?;
    let standing = call.standing();
    let reach = reader.reach(standing, id).await?;
    let office = engine(standing)?;
    let (kept, _) = kept_file(standing, id, attachment).await?;
    let discovery = office.discovery().await;
    let actions = discovery.actions(&kept.attachment.name).ok_or_else(|| {
      Refused::bad(format!("{} is no file the office engine opens", kept.attachment.name))
    })?;
    let editable = reach == Reach::Whole && actions.edit.is_some() && !reader.key().is_empty();
    let name = match opening.name.filter(|name| !name.trim().is_empty()) {
      Some(name) => Some(name),
      // A name the screen does not give is the reader's own as the account service knows it; the engine shows it
      // beside their changes, and does without one where none is found.
      None if !reader.key().is_empty() => standing.accounts.name_of(reader.key()).await.ok().flatten(),
      None => None,
    };
    let issued = now_seconds();
    let until = issued + ACCESS_SECONDS;
    let access = Access {
      document: id,
      attachment,
      key: reader.key().to_owned(),
      unit: None,
      name,
      write: editable,
      until,
      issued,
    };
    let token = access_token(standing, office, &access).await?;

    Ok(answer(
      StatusCode::OK,
      &OfficeSession {
        action: action(
          actions.page().unwrap_or_default(),
          &office.source(id, attachment),
          opening.language.as_deref(),
        ),
        access_token: token,
        access_token_ttl: until * 1000,
        editable,
      },
    ))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "openDocumentsAttachmentsOfficeByDocumentIdAttachmentId",
      tag: "office",
      summary: "Open a kept office file in the office engine: changed in place where the reader reaches the \
        document wholly, else shown alone.",
      parameters: vec![id_parameter("documentId"), id_parameter("attachmentId")],
      body: json_body::<OfficeOpening>(generator),
      answers: vec![(200, json_answer::<OfficeSession>(generator))],
      codes: &["unauthorized", "bad-request", "not-found", "not-ready", "upstream-failed"],
    }
  }
}

crate::route!(OpenOffice);

pub struct OpenHostedOffice;

impl Route for OpenHostedOffice {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/office/hosted";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;
  const READS: bool = true;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let opening: HostedOfficeOpening = call.json().await?;
    let office = engine(call.standing())?;

    if !office.hosted_source(&opening.source) {
      return Err(Refused::bad("the source is no WOPI address of a host office.hosts names"));
    }

    let discovery = office.discovery().await;
    let actions = discovery
      .actions(&opening.name)
      .ok_or_else(|| Refused::bad(format!("{} is no file the office engine opens", opening.name)))?;

    Ok(answer(
      StatusCode::OK,
      &HostedOfficePage {
        action: action(actions.page().unwrap_or_default(), &opening.source, opening.language.as_deref()),
        edits: actions.edit.is_some(),
      },
    ))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "openOfficeHosted",
      tag: "office",
      summary: "The office engine's page for a file of another WOPI host the settings list, which holds the \
        file's access and token itself.",
      parameters: Vec::new(),
      body: json_body::<HostedOfficeOpening>(generator),
      answers: vec![(200, json_answer::<HostedOfficePage>(generator))],
      codes: &["unauthorized", "bad-request", "not-ready"],
    }
  }
}

crate::route!(OpenHostedOffice);

/// The engine's pages and sockets relayed to a browser.
async fn editor(call: Call) -> Result<Response, Refused> {
  let standing = call.shared();
  let office = engine(&standing)?;
  let (rest, with_query) = rest_of(&call.request)
    .ok_or_else(|| Refused::from(Refusal::absent("the path names no editor page")))?;

  let query = call.request.uri().query().map(str::to_owned);

  if !admitted(office, &rest, query.as_deref()) {
    return Err(Refusal::absent(format!("the office engine's {rest} is not let through")).into());
  }

  let socket = call
    .request
    .headers()
    .get(header::UPGRADE)
    .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket"));

  if socket {
    let (mut parts, _) = call.request.into_parts();
    let upgrade = WebSocketUpgrade::from_request_parts(&mut parts, &())
      .await
      .map_err(|why| Refused::bad(why.body_text()))?;

    let window = socket_file(office, &rest, query.as_deref())
      .map(|(document, attachment)| office.open_window(document, attachment));

    return relay_socket(office, upgrade, &with_query, window, standing.stopped()).await;
  }

  relay(office, call.request, &with_query).await
}

fn editor_operation(id: &'static str, summary: &'static str) -> Operation {
  Operation {
    id,
    tag: "office",
    summary,
    parameters: vec![text_parameter(
      "rest",
      "The engine's own path under its pages' root, with its query.",
    )],
    body: None,
    answers: vec![(200, bytes_answer())],
    codes: &["unauthorized", "not-found", "not-ready", "upstream-failed"],
  }
}

pub struct ReadOfficeEditor;

impl Route for ReadOfficeEditor {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/office/editor/{*rest}";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    editor(call).await
  }

  fn operation(&self, _generator: &mut SchemaGenerator) -> Operation {
    editor_operation(
      "readOfficeEditor",
      "The office engine's editor files, and the socket a file is worked over, relayed from the engine.",
    )
  }
}

crate::route!(ReadOfficeEditor);

pub struct PostOfficeEditor;

impl Route for PostOfficeEditor {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/office/editor/{*rest}";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    editor(call).await
  }

  fn operation(&self, _generator: &mut SchemaGenerator) -> Operation {
    editor_operation(
      "postOfficeEditor",
      "The office engine's editor page opened with a file's token, relayed from the engine.",
    )
  }
}

crate::route!(PostOfficeEditor);

/// The file the path names and what its token opens, refused where the token is missing, wrong, ended or opens
/// another file.
async fn opened(call: &mut Call) -> Result<(i64, i64, Access), Refused> {
  let id = call.path_id("documentId").await?;
  let attachment = call.path_id("attachmentId").await?;
  let asked: OfficeAccessQuery = call.query()?;

  let unauthorized = || {
    Refused::new(StatusCode::UNAUTHORIZED, "unauthorized", "the access token is missing, wrong or ended")
  };
  let access = call
    .standing()
    .office
    .key
    .opened(&asked.access_token, now_seconds())
    .filter(|access| access.document == id && access.attachment == attachment)
    .ok_or_else(unauthorized)?;
  let relation = if access.write { "editor" } else { "viewer" };

  // The token is a link, judged by the account service as it is presented (`docs/artifact.md`, "Links").
  if !links::holds(call.standing(), &asked.access_token, relation, id).await? {
    return Err(unauthorized());
  }

  Ok((id, attachment, access))
}

fn wopi_parameters(generator: &mut SchemaGenerator) -> Vec<serde_json::Value> {
  [
    vec![id_parameter("documentId"), id_parameter("attachmentId")],
    query::<OfficeAccessQuery>(generator),
  ]
  .concat()
}

pub struct ReadOfficeFile;

impl Route for ReadOfficeFile {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/wopi/documents/{documentId}/attachments/{attachmentId}";
  const ADMISSION: Admission = Admission::Own;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (id, attachment, access) = opened(&mut call).await?;
    let standing = call.standing();
    let (kept, at) = kept_file(standing, id, attachment).await?;
    let stands = at.exists().await?.ok_or_else(|| {
      Refusal::absent(format!("document {id} keeps no attachment {attachment} at its place"))
    })?;

    Ok(answer(
      StatusCode::OK,
      &OfficeFileInfo {
        base_file_name: kept.attachment.name,
        size: stands.bytes,
        last_modified_time: modified_time(kept.attachment.created_at, &stands.version)
          .map_err(|why| Refused::from(Refusal::failed(why)))?,
        version: stands.version,
        user_id: access.user_id(),
        user_friendly_name: access.name,
        user_can_write: access.write,
        supports_update: access.write,
        supports_locks: false,
        user_can_not_write_relative: true,
        post_message_origin: standing.office.origin().to_owned(),
      },
    ))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "readWopiDocumentsAttachmentsByDocumentIdAttachmentId",
      tag: "office",
      summary: "The office engine's WOPI CheckFileInfo: a kept file's facts, under the token it was opened with.",
      parameters: wopi_parameters(generator),
      body: None,
      answers: vec![(200, json_answer::<OfficeFileInfo>(generator))],
      codes: &["unauthorized", "bad-request", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(ReadOfficeFile);

pub struct ReadOfficeContents;

impl Route for ReadOfficeContents {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/wopi/documents/{documentId}/attachments/{attachmentId}/contents";
  const ADMISSION: Admission = Admission::Own;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (id, attachment, _) = opened(&mut call).await?;
    let (_, at) = kept_file(call.standing(), id, attachment).await?;
    let version = at.exists().await?.map(|stands| stands.version).unwrap_or_default();
    let mut response = at.whole().await?.into_response();
    let headers = response.headers_mut();

    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));

    if let Ok(version) = HeaderValue::from_str(&version) {
      headers.insert("x-wopi-itemversion", version);
    }

    Ok(response)
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "readWopiDocumentsAttachmentsContentsByDocumentIdAttachmentId",
      tag: "office",
      summary: "The office engine's WOPI GetFile: a kept file's bytes, under the token it was opened with.",
      parameters: wopi_parameters(generator),
      body: None,
      answers: vec![(200, bytes_answer())],
      codes: &["unauthorized", "bad-request", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(ReadOfficeContents);

pub struct SaveOfficeContents;

impl Route for SaveOfficeContents {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/wopi/documents/{documentId}/attachments/{attachmentId}/contents";
  const ADMISSION: Admission = Admission::Own;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (id, attachment, access) = opened(&mut call).await?;
    let office = call.standing().office.clone();
    let saved = save(call, id, attachment, access).await;

    // A change made on the service's own socket waits for its save to reach here, kept or not.
    office.note_save(id, attachment, saved.as_ref().is_ok_and(|answer| answer.status() == StatusCode::OK));

    saved
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "saveWopiDocumentsAttachmentsContentsByDocumentIdAttachmentId",
      tag: "office",
      summary: "The office engine's WOPI PutFile: a kept file's bytes saved under its own number, under a token \
        that changes it, over the file as the engine read it alone.",
      parameters: [
        wopi_parameters(generator),
        vec![header(
          TIMESTAMP_HEADER,
          "The moment the file was last written as the engine was told it; a save without it or with another is \
           answered 409 with COOLStatusCode 1010.",
        )],
      ]
      .concat(),
      body: None,
      answers: vec![(200, None), (409, None)],
      codes: &["unauthorized", "bad-request", "forbidden", "not-found", "too-large", "upstream-failed"],
    }
  }
}

crate::route!(SaveOfficeContents);

/// A file the engine saves, kept where the token writes, the reader still keeps the document and the engine read the
/// file as it stands.
async fn save(mut call: Call, id: i64, attachment: i64, access: Access) -> Result<Response, Refused> {
  if !access.write {
    return Err(Refusal::forbidden(format!("this token shows attachment {attachment} alone")).into());
  }

  // The reader's reach is asked again as the file is saved, so a reach taken away since it was opened saves
  // nothing.
  saver(&access).keeps(call.standing(), id).await?;

  // A save is made over the file as the engine read it alone: one written since, or one the engine saves with
  // no moment at all, as it does when a window is told to overwrite, is answered as WOPI's conflict, which the
  // window shows as the file changed under it.
  let handed_back = call.header(TIMESTAMP_HEADER);

  if handed_back.as_deref() != Some(last_written(call.standing(), id, attachment).await?.as_str()) {
    return Ok(answer(StatusCode::CONFLICT, &serde_json::json!({ "COOLStatusCode": 1010 })));
  }

  let body = std::mem::take(call.request.body_mut());
  let bytes = axum::body::to_bytes(body, BODY_LIMIT)
    .await
    .map_err(|_| Refused::from(Refusal::too_large(format!("the body is over {BODY_LIMIT} bytes"))))?;
  let standing = call.standing();
  let owner = document(standing, id).await?.document;
  let db = standing.db()?;
  let replaced = replace(
    db,
    &standing.places,
    id,
    attachment,
    Replacing {
      bytes: bytes.to_vec(),
      media_type: None,
      role: None,
    },
  )
  .await?;

  standing
    .events
    .publish(db, EventKind::AttachmentReplaced, owner.scope.as_deref(), &replaced)
    .await?;

  Ok(answer(
    StatusCode::OK,
    &serde_json::json!({ "LastModifiedTime": last_written(standing, id, attachment).await? }),
  ))
}

/// The reader a token was opened for: its account, else its unit.
fn saver(access: &Access) -> Reader {
  match access.unit {
    Some(unit) if access.key.is_empty() => Reader::Unit(unit),
    _ => Reader::Account(AccountReader {
      key: access.key.clone(),
    }),
  }
}

/// The moment a kept file was last written, as the engine is told it.
async fn last_written(standing: &Standing, id: i64, attachment: i64) -> Result<String, Refused> {
  let (kept, at) = kept_file(standing, id, attachment).await?;
  let version = at.exists().await?.map(|stands| stands.version).unwrap_or_default();

  modified_time(kept.attachment.created_at, &version).map_err(|why| Refused::from(Refusal::failed(why)))
}

pub struct EditOffice;

impl Route for EditOffice {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/documents/{documentId}/attachments/{attachmentId}/office/edits";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = call.path_id("documentId").await?;
    let attachment = call.path_id("attachmentId").await?;
    let edits: OfficeEdits = call.json().await?;
    let reader = Reader::of(&call)?;
    let standing = call.standing();

    reader.keeps(standing, id).await?;
    checked(&edits.actor_name, &edits.steps)?;

    let office = engine(standing)?;
    let (kept, _) = kept_file(standing, id, attachment).await?;

    if !office
      .discovery()
      .await
      .actions(&kept.attachment.name)
      .is_some_and(|actions| actions.edit.is_some())
    {
      return Err(Refused::bad(format!("{} is no file the office engine changes", kept.attachment.name)));
    }

    let issued = now_seconds();
    let until = issued + ACCESS_SECONDS;
    let access = Access {
      document: id,
      attachment,
      key: reader.key().to_owned(),
      unit: match reader {
        Reader::Unit(unit) => Some(unit),
        Reader::Account(_) | Reader::Keyless => None,
      },
      name: Some(edits.actor_name.trim().to_owned()),
      write: true,
      until,
      issued,
    };
    let token = access_token(standing, office, &access).await?;
    // The file stands open while it is worked, so no other way of writing it lands under the engine meanwhile.
    let _window = office.open_window(id, attachment);
    let mut live = LiveFile::open(office, &office.source(id, attachment), &token).await?;
    let fitting = kind_of(&live.status)
      .ok_or_else(|| {
        Refused::bad(format!("the office engine names {} no kind it changes", kept.attachment.name))
      })
      .and_then(|kind| fitted(&*kind, &live.status, &edits.steps).map(|sheets| (kind, sheets)));
    let (kind, sheets) = match fitting {
      Ok(fitting) => fitting,
      Err(why) => {
        live.close().await;

        return Err(why);
      }
    };
    let (done, failure) = Run {
      live: &mut live,
      kind: &*kind,
      pace: office.pace(),
    }
    .steps(&edits.steps, &sheets)
    .await;
    // What was done is saved even where a later change failed, so the file holds what every window showed.
    let saved = if changed_any(&done) {
      live.save(office.next_save(id, attachment)).await
    } else {
      Ok(())
    };

    live.close().await;

    if let Some(why) = failure {
      let saving = if saved.is_ok() { "saved" } else { "not saved" };

      return Err(Refused::new(
        why.status,
        why.code,
        format!("step {} failed, the {} before it {saving}: {}", done.len() + 1, done.len(), why.error),
      ));
    }

    saved?;

    let (kept, _) = kept_file(standing, id, attachment).await?;

    Ok(answer(
      StatusCode::OK,
      &OfficeEdited {
        steps: done,
        attachment: kept.attachment,
      },
    ))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "editDocumentsAttachmentsOfficeByDocumentIdAttachmentId",
      tag: "office",
      summary: "Change a kept office file in the office engine as one more window on it, so every window open on \
        it shows each change land at a cursor named for whoever makes it, then save it under its own number.",
      parameters: vec![id_parameter("documentId"), id_parameter("attachmentId")],
      body: json_body::<OfficeEdits>(generator),
      answers: vec![(200, json_answer::<OfficeEdited>(generator))],
      codes: &["unauthorized", "bad-request", "forbidden", "not-found", "not-ready", "upstream-failed"],
    }
  }
}

crate::route!(EditOffice);
