//! The service's own client (`docs/api.md`, "The client"): one method for each route, sending and reading
//! the types of `wire`. The command and the MCP server reach the service through it, and so may any other
//! Rust caller.

use std::path::Path;

use bmo_console_face::OWNER_KEY_HEADER;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::header::HeaderValue;
use reqwest::{Method, RequestBuilder, Response, header};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::ground::{Boundary, Turn};
use crate::settings::Settings;
use crate::wire::{
  Attachment, AttachmentInput, AttachmentPage, AttachmentReplacement, ContentQuery, Document,
  DocumentChange, DocumentEdits, DocumentInput, DocumentKindPage, DocumentPage, DocumentReadsPage,
  DocumentReadsQuery, DocumentsQuery, DryRunQuery, EventPage, EventsQuery, GroundStanding, Health, Import,
  ImportInput, LabelValuePage, LabelValuesQuery, MemberShare, MemberShareChange, MemberShareInput,
  MemberSharePage, OWNER_UNIT_HEADER, OfficeEdited, OfficeEdits, PageQuery, Publication, RecentReadsPage,
  Reference, ReferencePage, ScopeHolding, Share, ShareInput, SharePage, SharesQuery, StorageEntry,
  StorageInput, StoragePlaces, UnitShareInput, UnitSharePage, WireError,
};

/// The agency's key under the data root.
const AGENCY_KEY_FILE: &str = "env/identity/agency.token";

// Everything but the unreserved characters is written percent-encoded in a path segment.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

fn segment(value: &str) -> String {
  utf8_percent_encode(value, SEGMENT).to_string()
}

/// `request` sent, and once more under `old` in place of its bearer where it is refused 401 or 403; the second
/// answer stands.
pub(crate) async fn sent_under(
  request: RequestBuilder,
  old: Option<&str>,
) -> Result<Response, reqwest::Error> {
  let Some(old) = old else {
    return request.send().await;
  };
  let (http, built) = request.build_split();
  let built = built?;
  let again = built.try_clone().zip(HeaderValue::try_from(format!("Bearer {old}")).ok());
  let answer = http.execute(built).await?;

  match again {
    Some((mut again, mut bearer)) if matches!(answer.status().as_u16(), 401 | 403) => {
      bearer.set_sensitive(true);
      again.headers_mut().insert(header::AUTHORIZATION, bearer);
      http.execute(again).await
    }
    _ => Ok(answer),
  }
}

/// Why a call reached no answer of the route's shape.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ClientFailure {
  /// Nothing answered: the service is not where it was looked for, or did not answer in time.
  #[error("the service did not answer: {0}")]
  Unreached(String),
  /// The service refused, in its error shape where it answered in one.
  #[error("the service answered {status}: {}", answer.as_ref().map_or(body.as_str(), |answer| answer.error.as_str()))]
  Answered {
    status: u16,
    answer: Option<WireError>,
    body: String,
  },
  /// The service answered, but not in the route's shape.
  #[error("the service's answer could not be read: {0}")]
  Unread(String),
}

impl ClientFailure {
  /// The code the service refused with, where it refused in its error shape.
  pub fn code(&self) -> Option<&str> {
    match self {
      Self::Answered {
        answer: Some(answer),
        ..
      } => Some(&answer.code),
      _ => None,
    }
  }
}

/// Bytes the service answered with, and their type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
  /// 200 for the whole, 206 for a range.
  pub status: u16,
  pub media_type: String,
  pub bytes: Vec<u8>,
}

/// The environment variable a supervisor's program holds the account it works for in, which the MCP server and the
/// artifact verb act for (`docs/api.md`, "The harness plugin").
pub const OWNER_ACCOUNT_VARIABLE: &str = "BMO_OWNER_ACCOUNT";

/// The environment variable a supervisor's program filed under a unit holds that unit's number in, which the MCP
/// server and the artifact verb act for where the program holds no account (`docs/api.md`, "The harness plugin").
pub const OWNER_UNIT_VARIABLE: &str = "BMO_OWNER_UNIT";

/// Whom a client acts for on every call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActingFor {
  /// No owner: the service reads it only what a live share link opens, and files nothing for it.
  Nobody,
  /// An account, named in `Owner-Key`.
  Account(String),
  /// An organisation unit, named in `Owner-Unit`.
  Unit(i64),
}

/// The client of one service, at its address, presenting its token, acting for an account or a unit where it names
/// one.
#[derive(Clone, Debug)]
pub struct ArtifactClient {
  address: String,
  token: String,
  /// The token a call is sent under once more where the one above is refused; none where there is one alone.
  old_token: Option<String>,
  acting_for: ActingFor,
  /// Where the receiver that answers a call's ground is reached; none where the deployment names it nowhere,
  /// which is what keeps a call that opens a file from reaching the whole machine.
  receiver: Option<Boundary>,
  /// The turn a call runs in, which judges a file path it names; none where the client follows the turn its
  /// program stands in, read at each call.
  turn: Option<Turn>,
  http: reqwest::Client,
}

impl ArtifactClient {
  /// The client of the service at `address`, presenting `token`. Calls take the road the base's
  /// transport gives that address: the service's socket where one answers beside its port on this
  /// machine, the address itself everywhere else.
  pub fn new(address: &str, token: &str) -> Self {
    Self {
      address: address.trim_end_matches('/').to_owned(),
      token: token.to_owned(),
      old_token: None,
      acting_for: ActingFor::Nobody,
      receiver: None,
      turn: Some(Turn::default()),
      http: bmo_app_transport::client(address).expect("a client with no TLS and no proxy always builds"),
    }
  }

  /// The client of the service as these settings name it, carrying where a call's ground is answered where the
  /// settings or the environment reach a receiver and nothing where they name none, and the turn its program
  /// stands in, read at each call.
  pub fn of_settings(settings: &Settings, address: Option<&str>) -> Self {
    let listening = format!("http://{}", settings.server.listen);
    let mut client = Self::new(address.unwrap_or(&listening), &settings.server.token)
      .with_receiver(crate::ground::boundary(settings).ok());

    client.turn = None;
    client
  }

  /// The same client presenting `key` to the service and to the receiver, each call asked once more under the
  /// token it held where the key is refused.
  pub fn keyed(mut self, key: &str) -> Self {
    let old = std::mem::replace(&mut self.token, key.to_owned());

    self.old_token = Some(old).filter(|old| old != key);
    self.receiver = self.receiver.map(|receiver| receiver.keyed(key));
    self
  }

  /// The same client under the agency's key of `data_root` where it acts for an owner, as a run of the agency's does,
  /// and the key stands; a client naming no owner, a person's own step, keeps its token. An empty or unreadable key
  /// file is the error.
  pub fn under_agency_key(self, data_root: &Path) -> Result<Self, String> {
    if self.acting_for == ActingFor::Nobody {
      return Ok(self);
    }

    match std::fs::read_to_string(data_root.join(AGENCY_KEY_FILE)) {
      Ok(text) if text.trim().is_empty() => Err(format!("{AGENCY_KEY_FILE} is empty")),
      Ok(text) => Ok(self.keyed(text.trim())),
      Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(self),
      Err(why) => Err(format!("{AGENCY_KEY_FILE} cannot be read: {why}")),
    }
  }

  /// The turn this client's call runs in now.
  pub fn turn(&self) -> Turn {
    self.turn.clone().unwrap_or_else(Turn::of_environment)
  }

  /// The same client, naming where a call's ground is answered.
  pub fn with_receiver(mut self, receiver: Option<Boundary>) -> Self {
    self.receiver = receiver;
    self
  }

  /// Where this client's calls have their ground answered, where anywhere names a receiver.
  pub fn receiver(&self) -> Option<&Boundary> {
    self.receiver.as_ref()
  }

  /// Whom this client acts for on every call, which is what judges a file path the call names.
  pub fn acting_for(&self) -> &ActingFor {
    &self.acting_for
  }

  /// The same client acting for `acting_for` on every call.
  pub fn acting(mut self, acting_for: ActingFor) -> Self {
    self.acting_for = acting_for;
    self
  }

  /// The same client acting for `account` on every call, named in `Owner-Key`; none, or an empty one, acts for
  /// no owner and reads only what a live share link opens.
  pub fn for_account(self, account: Option<String>) -> Self {
    self.acting(match account.filter(|account| !account.is_empty()) {
      Some(account) => ActingFor::Account(account),
      None => ActingFor::Nobody,
    })
  }

  /// The same client acting for `unit` on every call, named in `Owner-Unit`; none acts for no owner and reads only
  /// what a live share link opens.
  pub fn for_unit(self, unit: Option<i64>) -> Self {
    self.acting(unit.map_or(ActingFor::Nobody, ActingFor::Unit))
  }

  /// The same client acting for the owner the process's environment names: the account `BMO_OWNER_ACCOUNT` holds,
  /// else the unit `BMO_OWNER_UNIT` holds, a variable unset or empty naming nothing. Refused where the unit's
  /// variable holds no whole number.
  pub fn for_environment_owner(self) -> Result<Self, String> {
    let named = |name: &str| {
      std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    };

    if let Some(account) = named(OWNER_ACCOUNT_VARIABLE) {
      return Ok(self.for_account(Some(account)));
    }

    match named(OWNER_UNIT_VARIABLE) {
      Some(unit) => match unit.parse() {
        Ok(unit) => Ok(self.for_unit(Some(unit))),
        Err(_) => Err(format!("{OWNER_UNIT_VARIABLE} names a unit by its number, not {unit:?}")),
      },
      None => Ok(self),
    }
  }

  fn request(&self, method: Method, path: &str) -> RequestBuilder {
    let request = self.http.request(method, format!("{}{path}", self.address)).bearer_auth(&self.token);

    match &self.acting_for {
      ActingFor::Account(account) => request.header(OWNER_KEY_HEADER, account),
      ActingFor::Unit(unit) => request.header(OWNER_UNIT_HEADER, unit.to_string()),
      ActingFor::Nobody => request,
    }
  }

  async fn sent(&self, request: RequestBuilder) -> Result<Response, ClientFailure> {
    let response = sent_under(request, self.old_token.as_deref())
      .await
      .map_err(|why| ClientFailure::Unreached(why.to_string()))?;

    if response.status().is_success() {
      return Ok(response);
    }

    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();

    Err(ClientFailure::Answered {
      status,
      answer: serde_json::from_str(&body).ok(),
      body,
    })
  }

  async fn json<Answer: DeserializeOwned>(&self, request: RequestBuilder) -> Result<Answer, ClientFailure> {
    self
      .sent(request)
      .await?
      .json()
      .await
      .map_err(|why| ClientFailure::Unread(why.to_string()))
  }

  async fn bytes(&self, request: RequestBuilder) -> Result<Content, ClientFailure> {
    let response = self.sent(request).await?;
    let status = response.status().as_u16();
    let media_type = response
      .headers()
      .get(header::CONTENT_TYPE)
      .and_then(|value| value.to_str().ok())
      .unwrap_or("application/octet-stream")
      .to_owned();
    let bytes = response.bytes().await.map_err(|why| ClientFailure::Unread(why.to_string()))?;

    Ok(Content {
      status,
      media_type,
      bytes: bytes.to_vec(),
    })
  }

  fn get<Query: Serialize>(&self, path: &str, query: &Query) -> RequestBuilder {
    self.request(Method::GET, path).query(query)
  }

  /// `GET /health`.
  pub async fn health(&self) -> Result<Health, ClientFailure> {
    self.json(self.request(Method::GET, "/health")).await
  }

  /// `GET /ground`, the standing of the account this client acts for: whether it holds `admin` on `platform:root`,
  /// the one standing a call that names a file keeps the machine whole with where no receiver names a ground
  /// (`docs/api.md`, "The ground").
  pub async fn ground(&self) -> Result<GroundStanding, ClientFailure> {
    self.json(self.request(Method::GET, "/ground")).await
  }

  /// `GET /events`, as a page.
  pub async fn events(&self, query: &EventsQuery) -> Result<EventPage, ClientFailure> {
    self.json(self.get("/events", query).header(header::ACCEPT, "application/json")).await
  }

  /// `GET /documents`.
  pub async fn documents(&self, query: &DocumentsQuery) -> Result<DocumentPage, ClientFailure> {
    self.json(self.get("/documents", query)).await
  }

  /// `POST /documents`.
  pub async fn file(&self, input: &DocumentInput) -> Result<Document, ClientFailure> {
    self.json(self.request(Method::POST, "/documents").json(input)).await
  }

  /// `POST /publications`.
  pub async fn publish(&self, input: &DocumentInput) -> Result<Publication, ClientFailure> {
    self.json(self.request(Method::POST, "/publications").json(input)).await
  }

  /// `GET /documents/{documentId}`.
  pub async fn document(&self, document_id: i64) -> Result<Document, ClientFailure> {
    self.json(self.request(Method::GET, &format!("/documents/{document_id}"))).await
  }

  /// `PATCH /documents/{documentId}`.
  pub async fn rewrite(
    &self,
    document_id: i64,
    change: &DocumentChange,
  ) -> Result<Document, ClientFailure> {
    self
      .json(self.request(Method::PATCH, &format!("/documents/{document_id}")).json(change))
      .await
  }

  /// `POST /documents/{documentId}/edits`.
  pub async fn edit(&self, document_id: i64, edits: &DocumentEdits) -> Result<Document, ClientFailure> {
    self
      .json(self.request(Method::POST, &format!("/documents/{document_id}/edits")).json(edits))
      .await
  }

  /// `DELETE /documents/{documentId}`.
  pub async fn release_document(&self, document_id: i64) -> Result<(), ClientFailure> {
    self
      .sent(self.request(Method::DELETE, &format!("/documents/{document_id}")))
      .await
      .map(drop)
  }

  /// `GET /documents/{documentId}/content`.
  pub async fn content(&self, document_id: i64, query: &ContentQuery) -> Result<Content, ClientFailure> {
    self.bytes(self.get(&format!("/documents/{document_id}/content"), query)).await
  }

  /// `GET /documents/{documentId}/picture`.
  pub async fn picture(&self, document_id: i64) -> Result<Content, ClientFailure> {
    self
      .bytes(self.request(Method::GET, &format!("/documents/{document_id}/picture")))
      .await
  }

  /// `GET /documents/{documentId}/attachments`.
  pub async fn attachments(
    &self,
    document_id: i64,
    query: &PageQuery,
  ) -> Result<AttachmentPage, ClientFailure> {
    self.json(self.get(&format!("/documents/{document_id}/attachments"), query)).await
  }

  /// `POST /documents/{documentId}/attachments`.
  pub async fn attach(
    &self,
    document_id: i64,
    input: &AttachmentInput,
  ) -> Result<Attachment, ClientFailure> {
    self
      .json(self.request(Method::POST, &format!("/documents/{document_id}/attachments")).json(input))
      .await
  }

  /// `POST /documents/{documentId}/attachments/{attachmentId}/office/edits`: a kept office file changed in the office
  /// engine as one more window on it, then saved.
  pub async fn office_edit(
    &self,
    document_id: i64,
    attachment_id: i64,
    edits: &OfficeEdits,
  ) -> Result<OfficeEdited, ClientFailure> {
    self
      .json(
        self
          .request(
            Method::POST,
            &format!("/documents/{document_id}/attachments/{attachment_id}/office/edits"),
          )
          .json(edits),
      )
      .await
  }

  /// `PUT /documents/{documentId}/attachments/{attachmentId}`: a kept file replaced under its number and name.
  pub async fn replace_attachment(
    &self,
    document_id: i64,
    attachment_id: i64,
    input: &AttachmentReplacement,
  ) -> Result<Attachment, ClientFailure> {
    self
      .json(
        self
          .request(Method::PUT, &format!("/documents/{document_id}/attachments/{attachment_id}"))
          .json(input),
      )
      .await
  }

  /// `DELETE /documents/{documentId}/attachments/{attachmentId}`: a kept file removed.
  pub async fn remove_attachment(&self, document_id: i64, attachment_id: i64) -> Result<(), ClientFailure> {
    self
      .sent(self.request(Method::DELETE, &format!("/documents/{document_id}/attachments/{attachment_id}")))
      .await
      .map(drop)
  }

  /// `GET /documents/{documentId}/attachments/{attachmentId}`, a range of it where `range` names one.
  pub async fn attachment(
    &self,
    document_id: i64,
    attachment_id: i64,
    query: &ContentQuery,
    range: Option<&str>,
  ) -> Result<Content, ClientFailure> {
    let request = self.get(&format!("/documents/{document_id}/attachments/{attachment_id}"), query);
    let request = match range {
      Some(range) => request.header(header::RANGE, range),
      None => request,
    };

    self.bytes(request).await
  }

  /// `GET /documents/{documentId}/references`.
  pub async fn references(
    &self,
    document_id: i64,
    query: &PageQuery,
  ) -> Result<ReferencePage, ClientFailure> {
    self.json(self.get(&format!("/documents/{document_id}/references"), query)).await
  }

  /// `GET /documents/{documentId}/references/{referenceId}`.
  pub async fn reference(&self, document_id: i64, reference_id: i64) -> Result<Reference, ClientFailure> {
    self
      .json(self.request(Method::GET, &format!("/documents/{document_id}/references/{reference_id}")))
      .await
  }

  /// `GET /documents/{documentId}/references/{referenceId}/image`.
  pub async fn reference_image(
    &self,
    document_id: i64,
    reference_id: i64,
  ) -> Result<Content, ClientFailure> {
    self
      .bytes(
        self.request(Method::GET, &format!("/documents/{document_id}/references/{reference_id}/image")),
      )
      .await
  }

  /// `GET /documents/{documentId}/members`.
  pub async fn members(
    &self,
    document_id: i64,
    query: &PageQuery,
  ) -> Result<MemberSharePage, ClientFailure> {
    self.json(self.get(&format!("/documents/{document_id}/members"), query)).await
  }

  /// `POST /documents/{documentId}/members`.
  pub async fn share_with_members(
    &self,
    document_id: i64,
    input: &MemberShareInput,
  ) -> Result<MemberSharePage, ClientFailure> {
    self
      .json(self.request(Method::POST, &format!("/documents/{document_id}/members")).json(input))
      .await
  }

  /// `PATCH /documents/{documentId}/members/{user}`.
  pub async fn change_member(
    &self,
    document_id: i64,
    user: &str,
    change: &MemberShareChange,
  ) -> Result<MemberShare, ClientFailure> {
    self
      .json(
        self
          .request(Method::PATCH, &format!("/documents/{document_id}/members/{}", segment(user)))
          .json(change),
      )
      .await
  }

  /// `DELETE /documents/{documentId}/members/{user}`.
  pub async fn remove_member(&self, document_id: i64, user: &str) -> Result<(), ClientFailure> {
    self
      .sent(self.request(Method::DELETE, &format!("/documents/{document_id}/members/{}", segment(user))))
      .await
      .map(drop)
  }

  /// `GET /documents/{documentId}/units`.
  pub async fn units(&self, document_id: i64, query: &PageQuery) -> Result<UnitSharePage, ClientFailure> {
    self.json(self.get(&format!("/documents/{document_id}/units"), query)).await
  }

  /// `POST /documents/{documentId}/units`.
  pub async fn share_with_units(
    &self,
    document_id: i64,
    input: &UnitShareInput,
  ) -> Result<UnitSharePage, ClientFailure> {
    self
      .json(self.request(Method::POST, &format!("/documents/{document_id}/units")).json(input))
      .await
  }

  /// `DELETE /documents/{documentId}/units/{unit}`.
  pub async fn remove_unit(&self, document_id: i64, unit: i64) -> Result<(), ClientFailure> {
    self
      .sent(self.request(Method::DELETE, &format!("/documents/{document_id}/units/{unit}")))
      .await
      .map(drop)
  }

  /// `POST /documents/{documentId}/reads`.
  pub async fn keep_read(&self, document_id: i64) -> Result<(), ClientFailure> {
    self
      .sent(self.request(Method::POST, &format!("/documents/{document_id}/reads")))
      .await
      .map(drop)
  }

  /// `GET /document-reads`.
  pub async fn most_read(&self, query: &DocumentReadsQuery) -> Result<DocumentReadsPage, ClientFailure> {
    self.json(self.get("/document-reads", query)).await
  }

  /// `GET /document-reads/recent`.
  pub async fn recent_reads(&self, query: &DocumentReadsQuery) -> Result<RecentReadsPage, ClientFailure> {
    self.json(self.get("/document-reads/recent", query)).await
  }

  /// `GET /document-kinds`.
  pub async fn document_kinds(&self, query: &PageQuery) -> Result<DocumentKindPage, ClientFailure> {
    self.json(self.get("/document-kinds", query)).await
  }

  /// `GET /label-values`.
  pub async fn label_values(&self, query: &LabelValuesQuery) -> Result<LabelValuePage, ClientFailure> {
    self.json(self.get("/label-values", query)).await
  }

  /// `GET /shares`.
  pub async fn shares(&self, query: &SharesQuery) -> Result<SharePage, ClientFailure> {
    self.json(self.get("/shares", query)).await
  }

  /// `POST /shares`.
  pub async fn share(&self, input: &ShareInput) -> Result<Share, ClientFailure> {
    self.json(self.request(Method::POST, "/shares").json(input)).await
  }

  /// `GET /shares/{token}`.
  pub async fn share_link(&self, token: &str) -> Result<Share, ClientFailure> {
    self.json(self.request(Method::GET, &format!("/shares/{}", segment(token)))).await
  }

  /// `DELETE /shares/{token}`.
  pub async fn unshare(&self, token: &str) -> Result<(), ClientFailure> {
    self
      .sent(self.request(Method::DELETE, &format!("/shares/{}", segment(token))))
      .await
      .map(drop)
  }

  /// `POST /imports`.
  pub async fn import(&self, input: &ImportInput) -> Result<Import, ClientFailure> {
    self.json(self.request(Method::POST, "/imports").json(input)).await
  }

  /// `GET /imports/{importId}`.
  pub async fn import_of(&self, import_id: i64) -> Result<Import, ClientFailure> {
    self.json(self.request(Method::GET, &format!("/imports/{import_id}"))).await
  }

  /// `GET /scopes/{scope}`.
  pub async fn scope(&self, scope: &str) -> Result<ScopeHolding, ClientFailure> {
    self.json(self.request(Method::GET, &format!("/scopes/{}", segment(scope)))).await
  }

  /// `DELETE /scopes/{scope}`.
  pub async fn release_scope(
    &self,
    scope: &str,
    query: &DryRunQuery,
  ) -> Result<ScopeHolding, ClientFailure> {
    self
      .json(self.request(Method::DELETE, &format!("/scopes/{}", segment(scope))).query(query))
      .await
  }

  /// `GET /storage-places`.
  pub async fn storage_places(&self) -> Result<StoragePlaces, ClientFailure> {
    self.json(self.request(Method::GET, "/storage-places")).await
  }

  /// `PUT /storage/{link}`, in the name of the account the client acts for.
  pub async fn write_storage(
    &self,
    link: &str,
    input: &StorageInput,
  ) -> Result<StorageEntry, ClientFailure> {
    self
      .json(self.request(Method::PUT, &format!("/storage/{}", segment(link))).json(input))
      .await
  }
}
