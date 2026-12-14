//! One document's changes as server-sent events (`docs/api.md`, "Events"), so a screen showing it follows it as it
//! changes: `GET /documents/{documentId}/events` for whoever reads that document, and `GET /shares/{token}/events`
//! for whoever holds a live link to it. Each change to the document goes out as the document the reader reads now,
//! and the stream ends once the document is let go of or the reader no longer reads it.

use std::collections::VecDeque;
use std::convert::Infallible;
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures_util::{StreamExt, stream};
use schemars::generate::SchemaGenerator;
use serde_json::{Value, json};
use tokio::sync::watch;

use super::documents::document;
use super::events::{KEEP_ALIVE, LOOK_AGAIN, PAGE};
use super::readers::Reader;
use super::shares::{shared_document, token_parameter};
use crate::Refusal;
use crate::events::EventKind;
use crate::plumbing::http::{Call, ConsoleReach, Refused, Route, Standing};
use crate::plumbing::openapi::{Operation, header as header_parameter, id_parameter, query};
use crate::store::events;
use crate::wire::{Document, DocumentEventsQuery, Event};

/// Who follows a document, which decides how it reads the document as it changes.
trait Follower: Send + Sync + 'static {
  /// The document as this follower reads it now; none where it no longer reads it.
  fn document(&self, standing: &Standing, id: i64) -> impl Future<Output = Option<Document>> + Send;

  /// Whether this follower still reads the document.
  fn reads(&self, standing: &Standing, id: i64) -> impl Future<Output = bool> + Send;

  /// Whether this follower has stopped reading the document by some change that is not the document's own, looked
  /// at whenever the service keeps an event; none such by default, and the stream ends at the document's next event.
  fn let_go(&self, _standing: &Standing, _id: i64) -> impl Future<Output = bool> + Send {
    async { false }
  }
}

impl Follower for Reader {
  async fn document(&self, standing: &Standing, id: i64) -> Option<Document> {
    Some(Reader::document(self, standing, id).await.ok()?.document)
  }

  async fn reads(&self, standing: &Standing, id: i64) -> bool {
    self.reach(standing, id).await.is_ok()
  }
}

/// A holder of a share link, who reads the document the link opens while the link stands, as the share reads
/// answer it.
struct LinkHolder {
  token: String,
}

impl Follower for LinkHolder {
  async fn document(&self, standing: &Standing, id: i64) -> Option<Document> {
    if !self.reads(standing, id).await {
      return None;
    }

    Some(document(standing, id).await.ok()?.document)
  }

  async fn reads(&self, standing: &Standing, id: i64) -> bool {
    shared_document(standing, &self.token).await.is_ok_and(|opened| opened == id)
  }

  // A link taken away or swept ends its stream at once, so a page open on it hears that it has ended.
  async fn let_go(&self, standing: &Standing, id: i64) -> bool {
    !self.reads(standing, id).await
  }
}

// What a stream carries from one turn to the next.
struct Following<F> {
  standing: Arc<Standing>,
  follower: F,
  document: i64,
  newest: watch::Receiver<i64>,
  after: i64,
  ready: VecDeque<Event>,
  ended: bool,
}

impl<F: Follower> Following<F> {
  // What an event says to this reader: the document as it reads it now for a document filed or changed, the event's
  // own data otherwise; none where the reader no longer reads the document.
  async fn data(&self, event: &Event) -> Option<Value> {
    match EventKind::named(&event.kind) {
      Some(EventKind::DocumentDeleted) => Some(event.data.clone()),
      Some(EventKind::DocumentCreated | EventKind::DocumentChanged) => {
        let read = self.follower.document(&self.standing, self.document).await?;

        serde_json::to_value(read).ok()
      }
      _ => self.follower.reads(&self.standing, self.document).await.then(|| event.data.clone()),
    }
  }
}

async fn next<F: Follower>(
  mut following: Following<F>,
) -> Option<(Result<SseEvent, Infallible>, Following<F>)> {
  if following.ended {
    return None;
  }

  loop {
    if let Some(event) = following.ready.pop_front() {
      following.after = event.id;

      let data = following.data(&event).await?;

      following.ended = EventKind::named(&event.kind) == Some(EventKind::DocumentDeleted);

      let text = json!({ "id": event.id, "kind": event.kind, "at": event.at, "data": data }).to_string();

      return Some((
        Ok(SseEvent::default().id(event.id.to_string()).event(event.kind).data(text)),
        following,
      ));
    }

    let db = following.standing.db().await.ok()?;

    if let Ok((found, _)) =
      events::of_document(db, following.after, following.document, &EventKind::document_fields(), PAGE)
        .await
      && !found.is_empty()
    {
      following.ready.extend(found);
      continue;
    }

    if let Ok(Ok(())) = tokio::time::timeout(LOOK_AGAIN, following.newest.changed()).await
      && following.follower.let_go(&following.standing, following.document).await
    {
      return None;
    }
  }
}

// The stream of one document's changes for a follower that reads it, resumed where the call asks.
async fn stream_of<F: Follower>(call: Call, follower: F, document: i64) -> Result<Response, Refused> {
  let standing = call.shared();
  let asked: DocumentEventsQuery = call.query()?;
  let db = standing.db().await?;
  let resumed = match call.header("last-event-id") {
    Some(id) => Some(
      id.trim()
        .parse::<i64>()
        .map_err(|_| Refused::bad("Last-Event-ID is an event's number"))?,
    ),
    None => asked.after,
  };

  events::sweep(db).await?;

  if let (Some(after), Some(oldest)) = (resumed, events::oldest(db).await?)
    && after + 1 < oldest
  {
    return Err(Refusal::new(StatusCode::GONE, "the events after this one are no longer kept").into());
  }

  // A stream opened with no cursor starts at what is kept from now on: the reader has read the document.
  let after = match resumed {
    Some(after) => after,
    None => events::newest(db).await?.unwrap_or(0),
  };
  let stopped = standing.stopped();
  let following = Following {
    newest: standing.events.watch(),
    standing: Arc::clone(&standing),
    follower,
    document,
    after,
    ready: VecDeque::new(),
    ended: false,
  };

  Ok(
    Sse::new(stream::unfold(following, next).take_until(stopped))
      .keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
      .into_response(),
  )
}

pub struct FollowDocument;

impl Route for FollowDocument {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/documents/{documentId}/events";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let document = call.path_id("documentId").await?;
    let reader = Reader::of(&call)?;

    reader.reach(call.standing(), document).await?;

    stream_of(call, reader, document).await
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "listDocumentsEventsByDocumentId",
      tag: "events",
      summary: "One document's changes as server-sent events, for whoever reads it.",
      parameters: [
        vec![id_parameter("documentId")],
        query::<DocumentEventsQuery>(generator),
        vec![header_parameter("Last-Event-ID", "The event to resume after.")],
      ]
      .concat(),
      body: None,
      answers: vec![(200, Some(json!({ "text/event-stream": { "schema": { "type": "string" } } })))],
      codes: &["unauthorized", "bad-request", "not-found", "gone", "upstream-failed"],
    }
  }
}

crate::route!(FollowDocument);

pub struct FollowSharedDocument;

impl Route for FollowSharedDocument {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/shares/{token}/events";
  const CONSOLE: ConsoleReach = ConsoleReach::Open;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let token = call.path_text("token").await?;
    let document = shared_document(call.standing(), &token).await?;

    stream_of(call, LinkHolder { token }, document).await
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "listSharesEventsByToken",
      tag: "shares",
      summary: "The changes of the document a live link opens, as server-sent events, while the link stands.",
      parameters: [
        vec![token_parameter()],
        query::<DocumentEventsQuery>(generator),
        vec![header_parameter("Last-Event-ID", "The event to resume after.")],
      ]
      .concat(),
      body: None,
      answers: vec![(200, Some(json!({ "text/event-stream": { "schema": { "type": "string" } } })))],
      codes: &["unauthorized", "bad-request", "password-required", "not-found", "gone"],
    }
  }
}

crate::route!(FollowSharedDocument);
