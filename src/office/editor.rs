//! The engine's pages relayed to a browser: its editor's files, the form a page is opened with and the socket a
//! document is worked over. Only the editor and the sockets of this service's own files and a listed host's are let
//! through, never the engine's administration or another host's files.

use std::future::Future;

use axum::body::Body;
use axum::extract::Request;
use axum::extract::ws::{self, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderName, Method, StatusCode, header};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use percent_encoding::percent_decode_str;
use tokio_tungstenite::tungstenite;

use super::{Office, Window};
use crate::Refusal;
use crate::plumbing::http::Refused;

/// The path the engine's pages stand under on this service's routes.
pub const EDITOR_PREFIX: &str = "/office/editor/";

// The headers of a browser's call handed on to the engine: none that names who calls or what it accepts encoded.
const ASKED: [HeaderName; 7] = [
  header::ACCEPT,
  header::ACCEPT_LANGUAGE,
  header::CONTENT_TYPE,
  header::CONTENT_LENGTH,
  header::IF_MODIFIED_SINCE,
  header::IF_NONE_MATCH,
  header::RANGE,
];

// The headers of the engine's answer left behind: those of the connection alone, and its cookies.
const DROPPED: [HeaderName; 5] = [
  header::CONNECTION,
  header::TRANSFER_ENCODING,
  header::UPGRADE,
  header::SET_COOKIE,
  header::HeaderName::from_static("keep-alive"),
];

/// Whether a path under the editor's prefix, with its query, is one a browser is let through to: the editor's own
/// files, and a socket, a clipboard or a file of a document whose WOPI address is this service's or a listed
/// host's, named in the path or in the query's `WOPISrc`.
pub fn admitted(office: &Office, rest: &str, query: Option<&str>) -> bool {
  let segments: Vec<&str> = rest.split('/').collect();

  if segments.iter().any(|segment| {
    let decoded = percent_decode_str(segment).decode_utf8_lossy();

    decoded == "." || decoded == ".."
  }) {
    return false;
  }

  if let ["browser", tail @ ..] = segments.as_slice() {
    return !tail.is_empty() && !tail.iter().any(|segment| segment.eq_ignore_ascii_case("admin"));
  }

  named_source(&segments, query).is_some_and(|source| office.admits_source(&source))
}

/// The kept file a browser's socket works over, where the path is the socket of one of this service's files.
pub fn socket_file(office: &Office, rest: &str, query: Option<&str>) -> Option<(i64, i64)> {
  let segments: Vec<&str> = rest.split('/').collect();

  match segments.as_slice() {
    ["cool", _, "ws"] | ["cool", "ws"] => office.file_of(&named_source(&segments, query)?),
    _ => None,
  }
}

// The WOPI address an engine path names: in the path for a document's own files and sockets, or as the query's one
// `WOPISrc` for the first socket and the clipboard; no other engine endpoint names one.
fn named_source(segments: &[&str], query: Option<&str>) -> Option<String> {
  match segments {
    ["cool", "ws" | "clipboard"] => {
      let mut sources = url::form_urlencoded::parse(query?.as_bytes())
        .filter(|(name, _)| name == "WOPISrc")
        .map(|(_, source)| source.into_owned());

      // Exactly one source, so the engine and this check never read different ones.
      match (sources.next(), sources.next()) {
        (Some(source), None) => Some(source),
        _ => None,
      }
    }
    ["cool", source, _, ..] => {
      let source = percent_decode_str(source).decode_utf8_lossy();

      Some(source.split('?').next().unwrap_or_default().to_owned())
    }
    _ => None,
  }
}

/// The path past the editor's prefix with its query, as the request names it, its escapes left as they came.
pub fn rest_of(request: &Request) -> Option<(String, String)> {
  let uri = request.uri();
  let rest = uri.path().strip_prefix(EDITOR_PREFIX)?.to_owned();
  let with_query = match uri.query() {
    Some(query) => format!("{rest}?{query}"),
    None => rest.clone(),
  };

  Some((rest, with_query))
}

fn unreached(why: impl std::fmt::Display) -> Refused {
  Refusal::upstream(format!("the office engine does not answer: {why}")).into()
}

/// A browser's call handed on to the engine, and its answer handed back as it comes.
pub async fn relay(office: &Office, request: Request, with_query: &str) -> Result<Response, Refused> {
  let (parts, body) = request.into_parts();
  // The engine leaves a HEAD unanswered, so a head is asked as a read and its body left behind on the way out.
  let method = if parts.method == Method::HEAD { Method::GET } else { parts.method };
  let reads = method == Method::GET;
  let mut asked = office.client().request(method, office.engine_address(with_query));

  // A read goes with no body; a post's goes as it comes.
  if !reads {
    asked = asked.body(reqwest::Body::wrap_stream(body.into_data_stream()));
  }

  for name in ASKED {
    if let Some(value) = parts.headers.get(&name) {
      asked = asked.header(name, value);
    }
  }

  let answer = asked.send().await.map_err(unreached)?;
  let status = StatusCode::from_u16(answer.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
  let mut headers = HeaderMap::new();

  for (name, value) in answer.headers() {
    if !DROPPED.contains(name) {
      headers.append(name.clone(), value.clone());
    }
  }

  let mut response = Response::new(Body::from_stream(answer.bytes_stream()));

  *response.status_mut() = status;
  *response.headers_mut() = headers;

  Ok(response)
}

/// A browser's socket handed on to the engine's at the same path, every frame either way, until either side
/// closes or `stopped` ends; the window it is on a kept file stands open as long.
pub async fn relay_socket(
  office: &Office,
  upgrade: WebSocketUpgrade,
  with_query: &str,
  window: Option<Window>,
  stopped: impl Future<Output = ()> + Send + 'static,
) -> Result<Response, Refused> {
  let (engine, _) = tokio_tungstenite::connect_async(office.socket_address(with_query))
    .await
    .map_err(unreached)?;

  Ok(upgrade.on_upgrade(move |browser| async move {
    let _window = window;

    tokio::select! {
      () = pump(browser, engine) => {}
      () = stopped => {}
    }
  }))
}

/// The engine's socket as this service holds it.
pub type EngineSocket =
  tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

// Every frame handed on both ways; the first side to close closes the other.
async fn pump(browser: WebSocket, engine: EngineSocket) {
  let (mut to_browser, mut from_browser) = browser.split();
  let (mut to_engine, mut from_engine) = engine.split();

  let up = async {
    while let Some(Ok(frame)) = from_browser.next().await {
      let Some(frame) = to_engine_frame(frame) else { continue };
      let closing = matches!(frame, tungstenite::Message::Close(_));

      if to_engine.send(frame).await.is_err() || closing {
        break;
      }
    }

    let _ = to_engine.close().await;
  };
  let down = async {
    while let Some(Ok(frame)) = from_engine.next().await {
      let Some(frame) = to_browser_frame(frame) else { continue };
      let closing = matches!(frame, ws::Message::Close(_));

      if to_browser.send(frame).await.is_err() || closing {
        break;
      }
    }

    let _ = to_browser.close().await;
  };

  tokio::select! {
    () = up => {}
    () = down => {}
  }
}

// A browser's frame as the engine's socket sends it; pings and pongs are each socket's own.
fn to_engine_frame(frame: ws::Message) -> Option<tungstenite::Message> {
  Some(match frame {
    ws::Message::Text(text) => tungstenite::Message::text(text.as_str()),
    ws::Message::Binary(bytes) => tungstenite::Message::binary(bytes),
    ws::Message::Close(close) => {
      tungstenite::Message::Close(close.map(|close| tungstenite::protocol::CloseFrame {
        code: close.code.into(),
        reason: close.reason.as_str().into(),
      }))
    }
    ws::Message::Ping(_) | ws::Message::Pong(_) => return None,
  })
}

// The engine's frame as the browser's socket sends it; pings and pongs are each socket's own.
fn to_browser_frame(frame: tungstenite::Message) -> Option<ws::Message> {
  Some(match frame {
    tungstenite::Message::Text(text) => ws::Message::text(text.as_str()),
    tungstenite::Message::Binary(bytes) => ws::Message::binary(bytes),
    tungstenite::Message::Close(close) => ws::Message::Close(close.map(|close| ws::CloseFrame {
      code: close.code.into(),
      reason: close.reason.as_str().into(),
    })),
    tungstenite::Message::Ping(_) | tungstenite::Message::Pong(_) | tungstenite::Message::Frame(_) => {
      return None;
    }
  })
}
