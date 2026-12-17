//! The harness tools (`docs/api.md`, "The harness plugin"), each a thin call of one method of the service's
//! own client, registered beside its call.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::tool::{ArtifactTool, LocalFile, ToolFailure};
use crate::client::ArtifactClient;
use crate::documents::cover::{left_out, left_out_refusal};
use crate::documents::keeper::{SNIFF_BYTES, attachment_kind};
use crate::ground::{self, Ground};
use crate::kinds::{Kind, kind};
use crate::plumbing::http::BODY_LIMIT;
use crate::wire::{
  Attachment, AttachmentInput, AttachmentPage, AttachmentReplacement, ContentQuery, Document,
  DocumentChange, DocumentEdits, DocumentInput, DocumentPage, DocumentsQuery, Import, ImportInput, Labels,
  OfficeEdited, OfficeEdits, PageQuery, Publication, Share, ShareInput, SharePage, SharesQuery,
};

/// One document, by its number.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentKey {
  pub document_id: i64,
}

/// A document to file.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileInput {
  pub body: DocumentInput,
}

/// A document to publish: what it is called, what it reads as, and its words, given or read off this machine.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublishInput {
  /// The document's title.
  pub title: String,
  /// What it reads as before it is opened, in a line or two.
  #[serde(default)]
  pub description: Option<String>,
  /// Its words as markdown, for a record or a learning book; the page's HTML for a page.
  #[serde(default)]
  pub body: Option<String>,
  /// A file on this machine whose whole text is the body, or the HTML of a page, given instead of `body`.
  #[serde(default)]
  pub path: Option<String>,
  /// The kind it is filed as: `record` where none is named, `learning` or `page` beside it.
  #[serde(default)]
  pub kind: Option<String>,
  /// What it is held under, where the caller keeps one.
  #[serde(default)]
  pub scope: Option<String>,
  /// Who files it.
  pub actor_name: String,
}

/// A document rewritten under its number.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RewriteInput {
  pub document_id: i64,
  #[serde(flatten)]
  pub change: DocumentChange,
}

/// A document's words changed in place under its number.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditInput {
  pub document_id: i64,
  #[serde(flatten)]
  pub edits: DocumentEdits,
}

/// A document's file, in base64.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContentOutput {
  /// The file's bytes in base64.
  pub content: String,
  pub media_type: String,
}

/// A file attached to a document.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachInput {
  pub document_id: i64,
  #[serde(flatten)]
  pub attachment: AttachmentInput,
}

/// A page of a document's kept files.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentsInput {
  pub document_id: i64,
  #[serde(flatten)]
  pub page: PageQuery,
}

/// A kept file put in place under its number and name.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceAttachmentInput {
  pub document_id: i64,
  pub attachment_id: i64,
  #[serde(flatten)]
  pub replacement: AttachmentReplacement,
}

/// Changes made in a kept office file as one more window on it.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeEditInput {
  pub document_id: i64,
  pub attachment_id: i64,
  #[serde(flatten)]
  pub edits: OfficeEdits,
}

/// One kept file of a document, by its number.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AttachmentKey {
  pub document_id: i64,
  pub attachment_id: i64,
}

/// One share link, by its token.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TokenInput {
  pub token: String,
}

/// One share link's password set anew, by the link's token.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SharePasswordToolInput {
  pub token: String,
  /// The password, 4 to 128 characters; null or none takes the link's password off.
  #[serde(default)]
  pub password: Option<String>,
}

/// Nothing: the route answered 204.
#[derive(Debug, Serialize, JsonSchema)]
pub struct Nothing {}

/// Documents searched by their words.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SearchInput {
  /// The phrase, matched whole and without regard to case in the title, the labels and the body.
  pub q: String,
  #[serde(default)]
  pub kind: Option<String>,
  #[serde(default)]
  pub scope: Option<String>,
}

fn documents() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_documents",
    "List documents by kind, scope, label or words, a page at a time.",
    "GET /documents",
    |client, query: DocumentsQuery| async move {
      Ok::<DocumentPage, ToolFailure>(client.documents(&query).await?)
    },
  )
}

crate::tool!(documents);

fn file() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_file",
    "File a document: a markdown record or learning book, or an HTML page.",
    "POST /documents",
    |client, input: FileInput| async move { Ok::<Document, ToolFailure>(client.file(&input.body).await?) },
  )
}

crate::tool!(file);

// The whole of a file this machine holds, as the text a document is filed with: opened beneath the ground of
// the hand that named it, and refused where it cannot be read, is not text, or is over what one call may carry.
fn read_text(ground: &Ground, path: &str) -> Result<String, ToolFailure> {
  let bytes = ground.read(path).map_err(ToolFailure::Arguments)?;

  if bytes.len() > BODY_LIMIT {
    return Err(ToolFailure::Arguments(format!(
      "the file {path} weighs {} bytes, over the {BODY_LIMIT} one call may carry",
      bytes.len()
    )));
  }

  String::from_utf8(bytes)
    .map_err(|_| ToolFailure::Arguments(format!("the file {path} is not text this service can keep")))
}

// The document a publish call files: its words as given, else the whole of the file it names, laid in the body
// or the HTML its kind is filed with.
async fn publish_input(ground: Option<&Ground>, input: PublishInput) -> Result<DocumentInput, ToolFailure> {
  let words = match (input.body, input.path) {
    (Some(body), None) => body,
    (None, Some(path)) => {
      read_text(ground.ok_or_else(|| ToolFailure::Arguments(ground::unanswered()))?, &path)?
    }
    (Some(_), Some(_)) => {
      return Err(ToolFailure::Arguments(
        "give the document's words as `body` or as the `path` of a file, not both".to_owned(),
      ));
    }
    (None, None) => {
      return Err(ToolFailure::Arguments(
        "give the document's words as `body` or as the `path` of a file".to_owned(),
      ));
    }
  };

  let kind = input.kind.unwrap_or_else(|| crate::kinds::RecordKind.name().to_owned());
  let (body, html) = if crate::kinds::kind(Some(&kind)).hosted() {
    (None, Some(words))
  } else {
    (Some(words), None)
  };

  Ok(DocumentInput {
    kind,
    title: input.title,
    body,
    html,
    scope: input.scope,
    actor_name: input.actor_name,
    labels: Labels::default(),
    description: input.description,
  })
}

fn publish() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_publish",
    "File a document and answer with its permanent share link.",
    "POST /publications",
    |client, input: PublishInput| async move {
      // A call naming a file of this machine has it opened beneath the ground of the hand that named it, read
      // before anything is opened: a call acting for an account whose ground cannot be read files nothing. A call
      // whose words come as `body` opens no file and asks nothing.
      let ground = match (&input.path, &input.body) {
        (Some(_), None) => Some(Ground::of(&client).await.map_err(ToolFailure::Arguments)?),
        _ => None,
      };

      Ok::<Publication, ToolFailure>(client.publish(&publish_input(ground.as_ref(), input).await?).await?)
    },
  )
  .reading_files(&[LocalFile {
    argument: "path",
    instead: "body",
  }])
}

crate::tool!(publish);

fn document() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_document",
    "Read one document's record: title, kind, labels, owner and counts.",
    "GET /documents/{documentId}",
    |client, key: DocumentKey| async move {
      Ok::<Document, ToolFailure>(client.document(key.document_id).await?)
    },
  )
}

crate::tool!(document);

fn rewrite() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_rewrite",
    "Rewrite a document under its number; its attachments and share links stay.",
    "PATCH /documents/{documentId}",
    |client, input: RewriteInput| async move {
      Ok::<Document, ToolFailure>(client.rewrite(input.document_id, &input.change).await?)
    },
  )
}

crate::tool!(rewrite);

fn edit() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_edit",
    "Change part of a document in place: replace words, or put new words in beside them or at the end.",
    "POST /documents/{documentId}/edits",
    |client, input: EditInput| async move {
      Ok::<Document, ToolFailure>(client.edit(input.document_id, &input.edits).await?)
    },
  )
}

crate::tool!(edit);

fn content() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_content",
    "Read a document's file as filed, in base64.",
    "GET /documents/{documentId}/content",
    |client, key: DocumentKey| async move {
      let asked = ContentQuery {
        scheme: None,
        language: None,
        download: Some(true),
        width: None,
      };
      let content = client.content(key.document_id, &asked).await?;

      Ok::<ContentOutput, ToolFailure>(ContentOutput {
        content: STANDARD.encode(content.bytes),
        media_type: content.media_type,
      })
    },
  )
}

crate::tool!(content);

// A file attached to a markdown document stands in its body (`docs/api.md`, "The harness plugin"): the body as
// filed is read first, and a picture it does not draw, or another file it neither links nor draws, is refused
// before anything is attached. A page's files and a `head` file are held to nothing here, and content the route
// would refuse is left to the route.
async fn stands_in_its_body(client: &ArtifactClient, input: &AttachInput) -> Result<(), ToolFailure> {
  if input.attachment.role.as_deref().is_some_and(|role| role.trim() == "head") {
    return Ok(());
  }

  let name = input.attachment.name.as_str();
  let Ok(bytes) = STANDARD.decode(input.attachment.content.trim()) else {
    return Ok(());
  };

  let picture = attachment_kind(&bytes[..bytes.len().min(SNIFF_BYTES)], name).0 == "image";
  let document = client.document(input.document_id).await?;

  if kind(Some(&document.kind)).hosted() {
    return Ok(());
  }

  let asked = ContentQuery {
    scheme: None,
    language: None,
    download: Some(true),
    width: None,
  };
  let body = client.content(input.document_id, &asked).await?;
  let left = left_out(&String::from_utf8_lossy(&body.bytes), [(name, picture)]);

  if left.is_empty() {
    return Ok(());
  }

  Err(ToolFailure::Arguments(format!(
    "{}, so nothing was attached; rewrite the body to name it there, then attach it",
    left_out_refusal(&left)
  )))
}

fn attach() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_attach",
    "Attach a file to a document.",
    "POST /documents/{documentId}/attachments",
    |client, input: AttachInput| async move {
      stands_in_its_body(&client, &input).await?;

      Ok::<Attachment, ToolFailure>(client.attach(input.document_id, &input.attachment).await?)
    },
  )
}

crate::tool!(attach);

fn attachments() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_attachments",
    "List a document's attachments in the order they were kept, a page at a time.",
    "GET /documents/{documentId}/attachments",
    |client, input: AttachmentsInput| async move {
      Ok::<AttachmentPage, ToolFailure>(client.attachments(input.document_id, &input.page).await?)
    },
  )
}

crate::tool!(attachments);

fn replace_attachment() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_replace_attachment",
    "Replace a kept file's bytes under its own number and name.",
    "PUT /documents/{documentId}/attachments/{attachmentId}",
    |client, input: ReplaceAttachmentInput| async move {
      Ok::<Attachment, ToolFailure>(
        client
          .replace_attachment(input.document_id, input.attachment_id, &input.replacement)
          .await?,
      )
    },
  )
}

crate::tool!(replace_attachment);

fn office_edit() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_office_edit",
    "Change a kept office file (xlsx, docx, pptx and their kin) in the office engine, so every window open on it \
     shows each change land at a cursor named for you, then save it.",
    "POST /documents/{documentId}/attachments/{attachmentId}/office/edits",
    |client, input: OfficeEditInput| async move {
      Ok::<OfficeEdited, ToolFailure>(
        client.office_edit(input.document_id, input.attachment_id, &input.edits).await?,
      )
    },
  )
}

crate::tool!(office_edit);

fn remove_attachment() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_remove_attachment",
    "Remove a kept file from its document.",
    "DELETE /documents/{documentId}/attachments/{attachmentId}",
    |client, key: AttachmentKey| async move {
      client.remove_attachment(key.document_id, key.attachment_id).await?;

      Ok::<Nothing, ToolFailure>(Nothing {})
    },
  )
}

crate::tool!(remove_attachment);

fn shares() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_shares",
    "List live share links, of one document or of all.",
    "GET /shares",
    |client, query: SharesQuery| async move { Ok::<SharePage, ToolFailure>(client.shares(&query).await?) },
  )
}

crate::tool!(shares);

fn share() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_share",
    "Make a share link to a document, with an end time or none.",
    "POST /shares",
    |client, input: ShareInput| async move { Ok::<Share, ToolFailure>(client.share(&input).await?) },
  )
}

crate::tool!(share);

fn unshare() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_unshare",
    "End a share link.",
    "DELETE /shares/{token}",
    |client, input: TokenInput| async move {
      client.unshare(&input.token).await?;

      Ok::<Nothing, ToolFailure>(Nothing {})
    },
  )
}

crate::tool!(unshare);

fn share_password() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_share_password",
    "Set, change or take off the password a share link opens with.",
    "PUT /shares/{token}/password",
    |client, input: SharePasswordToolInput| async move {
      Ok::<Share, ToolFailure>(client.set_share_password(&input.token, input.password.as_deref()).await?)
    },
  )
}

crate::tool!(share_password);

fn import() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_import",
    "Import a web page as a document, read in the background.",
    "POST /imports",
    |client, input: ImportInput| async move { Ok::<Import, ToolFailure>(client.import(&input).await?) },
  )
}

crate::tool!(import);

fn search() -> ArtifactTool {
  ArtifactTool::new(
    "artifact_search",
    "Search documents by a phrase, newest first.",
    "GET /documents",
    |client, input: SearchInput| async move {
      let query = DocumentsQuery {
        q: Some(input.q),
        kind: input.kind,
        scope: input.scope,
        ..DocumentsQuery::default()
      };

      Ok::<DocumentPage, ToolFailure>(client.documents(&query).await?)
    },
  )
}

crate::tool!(search);
