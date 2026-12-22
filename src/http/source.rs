//! The service's linked reads (`docs/api.md`, "Linked documents"): find, resolve and read, each for the account
//! reader `Owner-Key` names, over the documents that reader reaches, under `/links` and under `/project-source`.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use schemars::JsonSchema;
use schemars::generate::SchemaGenerator;
use serde::Deserialize;
use serde_json::{Value, json};

use super::documents::document_file;
use super::readers::Reader;
use crate::Refusal;
use crate::kinds;
use crate::plumbing::http::{Call, Refused, Route, answer};
use crate::plumbing::openapi::{Operation, json_answer, json_body, query};
use crate::store::documents;
use crate::wire::DocumentsQuery;

/// The one kind of thing the service lets others link.
const KIND: &str = "artifact";
/// The most a find answers.
const FIND_MOST: i64 = 50;
/// The most characters a read answers.
const READ_MOST: usize = 100_000;

/// The account reader a source call names; a call naming none reads for nobody here.
fn reader(call: &Call) -> Result<Reader, Refused> {
  match Reader::of(call)? {
    Reader::Account(account) if !account.key.is_empty() => Ok(Reader::Account(account)),
    _ => Err(Refusal::forbidden("a linked read names its reader in Owner-Key").into()),
  }
}

/// What a find asks.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SourceFindQuery {
  /// The kind of thing asked, `artifact`; any other finds nothing.
  pub kind: Option<String>,
  /// The words a document's title, labels or body says.
  pub q: Option<String>,
  /// The most answered, 1 to 50.
  pub limit: Option<i64>,
}

pub struct SourceFind<const LINKED: bool>;

impl<const LINKED: bool> Route for SourceFind<LINKED> {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = if LINKED { "/links/find" } else { "/project-source/find" };
  const LINK_READ: bool = LINKED;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let reader = reader(&call)?;
    let asked: SourceFindQuery = call.query()?;
    if asked.kind.as_deref().is_some_and(|kind| kind != KIND) {
      return Ok(answer(StatusCode::OK, &json!({ "items": [] })));
    }
    let listing = reader.listing(call.standing()).await?;
    let reader = listing.reader();
    let filter = DocumentsQuery {
      q: asked.q.filter(|words| !words.trim().is_empty()),
      ..DocumentsQuery::default()
    };
    let limit = asked.limit.unwrap_or(20).clamp(1, FIND_MOST);
    let (found, _) = documents::list(call.standing().db()?, &filter, limit, &reader).await?;
    let items: Vec<Value> = found
      .into_iter()
      .map(|document| json!({ "ref": document.id.to_string(), "title": document.title, "summary": document.description }))
      .collect();

    Ok(answer(StatusCode::OK, &json!({ "items": items })))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: if LINKED { "findLinks" } else { "findProjectSource" },
      tag: if LINKED { "links" } else { "project-source" },
      summary: "The reader's documents saying the words, for a picker of links.",
      parameters: query::<SourceFindQuery>(generator),
      body: None,
      answers: vec![(200, json_answer::<Value>(generator))],
      codes: &["unauthorized", "forbidden", "bad-request", "upstream-failed"],
    }
  }
}

crate::route!(SourceFind::<false>);
crate::route!(SourceFind::<true>);

/// What a resolve asks.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SourceResolving {
  /// The documents' numbers, as text.
  pub refs: Vec<String>,
}

pub struct SourceResolve<const LINKED: bool>;

impl<const LINKED: bool> Route for SourceResolve<LINKED> {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = if LINKED { "/links/resolve" } else { "/project-source/resolve" };
  const LINK_READ: bool = LINKED;
  const READS: bool = true;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let reader = reader(&call)?;
    let asked: SourceResolving = call.json().await?;
    let standing = call.standing();
    let mut items = Vec::new();
    for reference in asked.refs.iter().take(200) {
      let read = match reference.parse::<i64>() {
        Ok(id) => Some(reader.document(standing, id).await),
        Err(_) => None,
      };
      items.push(match read {
        Some(Ok(row)) => json!({
          "ref": reference,
          "state": "ok",
          "title": row.document.title,
          "icon": "i-material-symbols-article-outline",
          "summary": row.document.description,
          "changedAt": row.document.changed_at,
          "path": format!("/artifact/{}", row.document.id),
        }),
        // A document the reader does not reach answers as one that does not stand, so its standing is not told.
        _ => json!({ "ref": reference, "state": "refused" }),
      });
    }

    Ok(answer(StatusCode::OK, &json!({ "items": items })))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: if LINKED { "resolveLinks" } else { "resolveProjectSource" },
      tag: if LINKED { "links" } else { "project-source" },
      summary: "Each document as the reader may see it, for the items that link it.",
      parameters: Vec::new(),
      body: json_body::<SourceResolving>(generator),
      answers: vec![(200, json_answer::<Value>(generator))],
      codes: &["unauthorized", "forbidden", "bad-request", "upstream-failed"],
    }
  }
}

crate::route!(SourceResolve::<false>);
crate::route!(SourceResolve::<true>);

/// What a read asks.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SourceReadQuery {
  /// The document's number, as text.
  #[serde(rename = "ref")]
  pub reference: String,
}

pub struct SourceRead<const LINKED: bool>;

impl<const LINKED: bool> Route for SourceRead<LINKED> {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = if LINKED { "/links/read" } else { "/project-source/read" };
  const LINK_READ: bool = LINKED;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let reader = reader(&call)?;
    let asked: SourceReadQuery = call.query()?;
    let id = asked
      .reference
      .parse::<i64>()
      .map_err(|_| Refused::from(Refusal::absent("no such document")))?;
    let standing = call.standing();
    let row = reader.document(standing, id).await?;
    let file = document_file(standing, &row).await?;
    let bytes = file.at.whole().await?;
    let raw = String::from_utf8_lossy(&bytes).into_owned();
    let body = if kinds::kind(Some(&row.document.kind)).hosted() {
      let page = scraper::Html::parse_document(&raw);
      page
        .root_element()
        .text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
    } else {
      raw
    };
    let whole = format!("# {}\n\n{}", row.document.title, body);
    let truncated = whole.chars().count() > READ_MOST;
    let text: String = whole.chars().take(READ_MOST).collect();

    Ok(answer(StatusCode::OK, &json!({ "text": text, "truncated": truncated })))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: if LINKED { "readLink" } else { "readProjectSource" },
      tag: if LINKED { "links" } else { "project-source" },
      summary: "A document's words as plain text, for an agent working from a link.",
      parameters: query::<SourceReadQuery>(generator),
      body: None,
      answers: vec![(200, json_answer::<Value>(generator))],
      codes: &["unauthorized", "forbidden", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(SourceRead::<false>);
crate::route!(SourceRead::<true>);
