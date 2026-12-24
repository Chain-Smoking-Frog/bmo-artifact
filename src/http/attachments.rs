//! A document's attachments (`docs/api.md`, "Attachments"): listed, attached, replaced under their number,
//! removed, and each one's bytes sent.

use std::path::Path;

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use schemars::generate::SchemaGenerator;

use super::documents::{document, locate};
use super::files::{Asking, KeptFile, Opened, REVALIDATED, Reach, send};
use super::readers::{kept, reached};
use crate::Refusal;
use crate::documents::category::fill_from_kept_file;
use crate::documents::keeper::{Handed, Replacing, keep, remove, replace};
use crate::events::EventKind;
use crate::office::discovery::OFFICE_EXTENSIONS;
use crate::plumbing::http::{Call, ConsoleReach, Refused, Route, Standing, answer};
use crate::plumbing::openapi::{
  Operation, bytes_answer, header, id_parameter, json_answer, json_body, query,
};
use crate::store::{attachments, page_limit};
use crate::wire::{
  Attachment, AttachmentInput, AttachmentPage, AttachmentReplacement, ContentQuery, PageQuery,
};

/// A page of a document's attachments, in the order they were kept.
pub async fn attachment_page(standing: &Standing, id: i64, asked: &PageQuery) -> Result<Response, Refused> {
  let limit = page_limit(asked.limit)?;

  document(standing, id).await?;

  let (kept, more) = attachments::list(standing.db()?, id, asked.after, limit).await?;

  Ok(answer(
    StatusCode::OK,
    &AttachmentPage {
      items: kept.into_iter().map(|kept| kept.attachment).collect(),
      more,
    },
  ))
}

// Whether no browser shows `attachment` in place, as an app or an archive; an office file is left to open in the
// office engine.
fn only_kept(attachment: &Attachment) -> bool {
  let media_type = &attachment.media_type;
  let shown = media_type == "application/pdf"
    || ["text/", "image/", "audio/", "video/"]
      .iter()
      .any(|family| media_type.starts_with(family));
  let office = Path::new(&attachment.name)
    .extension()
    .is_some_and(|extension| OFFICE_EXTENSIONS.iter().any(|office| extension.eq_ignore_ascii_case(office)));

  attachment.kind == "file" && !shown && !office
}

/// One attachment's bytes as they are asked for, sent to keep where no browser shows the file in place; an
/// attachment of another document is absent.
pub async fn attachment_bytes(
  standing: &Standing,
  mut asking: Asking,
  id: i64,
  attachment: i64,
  reach: &Reach,
) -> Result<Response, Refused> {
  let row = document(standing, id).await?;
  let kept = attachments::read(standing.db()?, id, attachment)
    .await?
    .ok_or_else(|| Refusal::absent(format!("document {id} keeps no attachment {attachment}")))?;
  let at = locate(standing, &row, &kept.path)
    .map_err(|_| Refusal::absent(format!("document {id} keeps no attachment {attachment} at its place")))?;

  if only_kept(&kept.attachment) {
    asking.query.download = Some(true);
  }

  let file = KeptFile {
    at,
    media_type: kept.attachment.media_type,
    name: kept.attachment.name,
  };

  send(standing, &asking, &file, REVALIDATED, id, reach).await
}

pub struct ListAttachments;

impl Route for ListAttachments {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/documents/{documentId}/attachments";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = reached(&mut call).await?;
    let asked: PageQuery = call.query()?;

    attachment_page(call.standing(), id, &asked).await
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "listDocumentsAttachmentsByDocumentId",
      tag: "documents",
      summary: "A document's attachments.",
      parameters: [vec![id_parameter("documentId")], query::<PageQuery>(generator)].concat(),
      body: None,
      answers: vec![(200, json_answer::<AttachmentPage>(generator))],
      codes: &["unauthorized", "bad-request", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(ListAttachments);

pub struct Attach;

impl Route for Attach {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/documents/{documentId}/attachments";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let input: AttachmentInput = call.json().await?;
    let standing = call.standing();
    let owner = document(standing, id).await?.document;
    let bytes = decoded(&input.content)?;
    let db = standing.db()?;
    let kept = keep(
      db,
      &standing.places,
      id,
      Handed {
        name: &input.name,
        bytes,
        media_type: Some(&input.media_type),
        role: input.role.as_deref(),
        url: None,
      },
    )
    .await?;

    // The kept file's nature fills the document's category where its filer left it blank (docs/artifact.md,
    // "A document's category"); a word the filer gave is never stood over.
    fill_from_kept_file(db, id, &kept.name).await?;

    standing
      .events
      .publish(db, EventKind::AttachmentCreated, owner.scope.as_deref(), &kept)
      .await?;

    Ok(answer(StatusCode::CREATED, &kept))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "createDocumentsAttachmentsByDocumentId",
      tag: "documents",
      summary: "Attach a file to a document, a sound to be heard at its head among them.",
      parameters: vec![id_parameter("documentId")],
      body: json_body::<AttachmentInput>(generator),
      answers: vec![(201, json_answer::<Attachment>(generator))],
      codes: &["unauthorized", "bad-request", "not-found", "too-large", "upstream-failed"],
    }
  }
}

crate::route!(Attach);

pub struct ReadAttachment;

impl Route for ReadAttachment {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/documents/{documentId}/attachments/{attachmentId}";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = reached(&mut call).await?;
    let attachment = call.path_id("attachmentId").await?;
    let asking = Asking::of(&call)?;

    attachment_bytes(call.standing(), asking, id, attachment, &Reach::new(Opened::Console, Self::PATH))
      .await
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "readDocumentsAttachmentsByDocumentIdAttachmentId",
      tag: "documents",
      summary: "One attachment's bytes, with Range.",
      parameters: [
        vec![id_parameter("documentId"), id_parameter("attachmentId")],
        query::<ContentQuery>(generator),
        vec![header("Range", "One byte range of the file.")],
      ]
      .concat(),
      body: None,
      answers: vec![(200, bytes_answer()), (206, bytes_answer())],
      codes: &["unauthorized", "bad-request", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(ReadAttachment);

// The bytes a call hands over, decoded from base64.
fn decoded(content: &str) -> Result<Vec<u8>, Refused> {
  STANDARD
    .decode(content.trim())
    .map_err(|why| Refused::bad(format!("content is not base64: {why}")))
}

pub struct ReplaceAttachment;

impl Route for ReplaceAttachment {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/documents/{documentId}/attachments/{attachmentId}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let attachment = call.path_id("attachmentId").await?;
    let input: AttachmentReplacement = call.json().await?;
    let standing = call.standing();

    // Bytes put under a window open on the file would be lost to its next save, or lose what it shows; the file
    // is changed in the window instead.
    if standing.office.window_open(id, attachment) {
      return Err(
        Refusal::conflict(format!(
          "attachment {attachment} is open in the office engine; change it there through \
           POST /documents/{id}/attachments/{attachment}/office/edits, so the open windows show the change"
        ))
        .into(),
      );
    }

    let owner = document(standing, id).await?.document;
    let db = standing.db()?;
    let replaced = replace(
      db,
      &standing.places,
      id,
      attachment,
      Replacing {
        bytes: decoded(&input.content)?,
        media_type: input.media_type.as_deref(),
        role: input.role.as_deref(),
      },
    )
    .await?;

    standing
      .events
      .publish(db, EventKind::AttachmentReplaced, owner.scope.as_deref(), &replaced)
      .await?;

    Ok(answer(StatusCode::OK, &replaced))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "replaceDocumentsAttachmentsByDocumentIdAttachmentId",
      tag: "documents",
      summary: "Replace a kept file's bytes under its own number and name.",
      parameters: vec![id_parameter("documentId"), id_parameter("attachmentId")],
      body: json_body::<AttachmentReplacement>(generator),
      answers: vec![(200, json_answer::<Attachment>(generator))],
      codes: &[
        "unauthorized",
        "bad-request",
        "forbidden",
        "not-found",
        "conflict",
        "too-large",
        "upstream-failed",
      ],
    }
  }
}

crate::route!(ReplaceAttachment);

pub struct RemoveAttachment;

impl Route for RemoveAttachment {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/documents/{documentId}/attachments/{attachmentId}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let attachment = call.path_id("attachmentId").await?;
    let standing = call.standing();
    let owner = document(standing, id).await?.document;
    let db = standing.db()?;
    let removed = remove(db, &standing.places, id, attachment).await?;

    standing
      .events
      .publish(db, EventKind::AttachmentDeleted, owner.scope.as_deref(), &removed)
      .await?;

    Ok(StatusCode::NO_CONTENT.into_response())
  }

  fn operation(&self, _generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "deleteDocumentsAttachmentsByDocumentIdAttachmentId",
      tag: "documents",
      summary: "Remove a kept file from its document.",
      parameters: vec![id_parameter("documentId"), id_parameter("attachmentId")],
      body: None,
      answers: vec![(204, None)],
      codes: &["unauthorized", "bad-request", "forbidden", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(RemoveAttachment);
