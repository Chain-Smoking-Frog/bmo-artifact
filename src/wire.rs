//! The members, bodies and queries the routes answer and take (`docs/api.md`), in the common wire format:
//! camelCase keys, times in epoch milliseconds, ids as signed 64-bit integers. The routes, the client and the
//! OpenAPI document all read these types, so a field is written once.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The header a caller holding the service's token or a unit's key names the organisation unit it acts for in,
/// by its number, as `Owner-Key` names an account (`docs/api.md`, "Readers").
pub const OWNER_UNIT_HEADER: &str = "Owner-Unit";

/// The caller's own metadata: an object of strings.
pub type Labels = BTreeMap<String, String>;

/// A failure: its kebab-case code and its English sentence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "Error")]
pub struct WireError {
  pub code: String,
  pub error: String,
}

/// Readiness and version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Health {
  pub ready: bool,
  /// Why the service is not ready; null when it is.
  pub reason: Option<String>,
  pub version: String,
}

/// The standing of the account a call acts for, as the service answers it (`docs/api.md`, "The ground"): the
/// account the answer is about and whether it holds `admin` on `platform:root`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroundStanding {
  /// The account the answer is about; null where the call names no account.
  pub account: Option<String>,
  /// Whether that account holds `admin` on `platform:root`, as the account service's relations answer it.
  pub administrator: bool,
}

/// One event: its number, its kind, when it was kept and the member it is about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Event {
  pub id: i64,
  /// The resource and its change: `document.created`.
  pub kind: String,
  /// Epoch milliseconds.
  pub at: i64,
  /// The member as a read answers it, or its key alone for a removal.
  pub data: Value,
}

/// A page of events, oldest first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventPage {
  pub items: Vec<Event>,
  pub more: bool,
}

/// What `GET /events` is narrowed and resumed by.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventsQuery {
  /// The kinds to keep, comma-separated.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kinds: Option<String>,
  /// The event to resume after, by its number.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// At most this many events in a page: 100 where none is given, 1000 at most.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
  /// Only the events of members held under this scope.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub scope: Option<String>,
}

/// What `GET /documents/{documentId}/events` is resumed by.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentEventsQuery {
  /// The event to resume after, by its number.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
}

/// One document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Document {
  pub id: i64,
  /// One of the kinds `GET /document-kinds` lists.
  pub kind: String,
  pub title: String,
  /// What it is held under; null where none was given.
  pub scope: Option<String>,
  /// Who filed it.
  pub actor_name: String,
  /// The account key of the account that owns it, as `Owner-Key` named it when it was filed; null for a document
  /// an account does not own (`docs/artifact.md`, "Owners").
  pub owner: Option<String>,
  /// The number of the organisation unit that owns it, as `Owner-Unit` named it when it was filed; null for a
  /// document a unit does not own. A document has at most one of `owner` and `ownerUnit`, and one with neither has
  /// no owner.
  #[serde(default)]
  pub owner_unit: Option<i64>,
  /// The caller's own metadata.
  pub labels: Labels,
  /// What it reads as before it is opened: a page's declared description, else the opening prose of its
  /// body, cut at 160 characters; null where it has none.
  pub description: Option<String>,
  pub attachment_count: i64,
  /// Whether it keeps a picture, so its cover picture has one to send.
  pub has_picture: bool,
  /// Epoch milliseconds.
  pub created_at: i64,
  /// Epoch milliseconds.
  pub changed_at: i64,
  /// For a reader that reads the document alone, through a share or a share link, the permission it reads it under;
  /// absent where the reader reaches it wholly, and in every event (`docs/api.md`, "Readers").
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub permission: Option<Permission>,
}

/// What a member a document is shared with may do with it (`docs/api.md`, "Member shares"): `read` is given,
/// and `edit` is named so that asking for it is refused rather than misread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
  Read,
  Edit,
}

impl Permission {
  /// The word it is written and kept as.
  pub fn word(self) -> &'static str {
    match self {
      Self::Read => "read",
      Self::Edit => "edit",
    }
  }

  /// The permission a kept word names, none for a word no permission is written as.
  pub fn of_word(word: &str) -> Option<Self> {
    [Self::Read, Self::Edit].into_iter().find(|permission| permission.word() == word)
  }
}

/// One member a document is shared with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberShare {
  pub id: i64,
  pub document_id: i64,
  /// The member's account key, as the console writes `Owner-Key`.
  pub user: String,
  pub permission: Permission,
  /// Epoch milliseconds.
  pub shared_at: i64,
}

/// A page of member shares, in the order they were shared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberSharePage {
  pub items: Vec<MemberShare>,
  pub more: bool,
}

/// The members to share a document with, and what they may do with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberShareInput {
  /// The members' account keys: 1 to 200, each of 1 to 200 characters.
  pub users: Vec<String>,
  /// `read`; `edit` is refused.
  pub permission: Permission,
}

/// A member share's permission set anew.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MemberShareChange {
  /// `read`; `edit` is refused.
  pub permission: Permission,
}

/// One organisation unit a document is shared with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitShare {
  pub id: i64,
  pub document_id: i64,
  /// The unit's number, as the account service numbers it.
  pub unit: i64,
  /// Epoch milliseconds.
  pub shared_at: i64,
}

/// A page of unit shares, in the order they were shared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitSharePage {
  pub items: Vec<UnitShare>,
  pub more: bool,
}

/// One unit of a company's tree, as the account service names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompanyUnit {
  /// The unit's number, as the account service numbers it.
  pub id: i64,
  pub name: String,
  /// The unit it stands directly under; null for the company.
  pub parent: Option<i64>,
  /// The address of the unit's own picture on this service, carrying `v`, the moment the account service says it
  /// was set, so the address changes as the picture does; absent where the unit keeps none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub picture: Option<String>,
}

/// The units of a document owner's company, which the document may be shared with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompanyUnits {
  /// The company's number, the unit at the top of its tree.
  pub company: i64,
  /// Every unit of the company: the company first, each unit after its parent, siblings in the account service's
  /// order.
  pub units: Vec<CompanyUnit>,
}

/// How a unit's picture is asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitPictureQuery {
  /// The moment the picture was set, as its address in the tree carries it; a picture asked with it is kept by
  /// whoever loaded it for good, since the address changes as the picture does.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub v: Option<String>,
}

/// The organisation units to share a document with, each to read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitShareInput {
  /// The units' numbers: 1 to 200 of them.
  pub units: Vec<i64>,
}

/// A page of documents, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPage {
  pub items: Vec<Document>,
  pub more: bool,
}

/// One of the documents most read, and how many reads it has in the last seven days.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentReads {
  pub document: Document,
  /// How many reads it has in the last seven days, one a reader's day.
  pub reads: i64,
}

/// A page of the documents most read, the most first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentReadsPage {
  pub items: Vec<DocumentReads>,
  pub more: bool,
}

/// A document the reader read last, and when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecentRead {
  pub document: Document,
  /// When the reader last opened it, in milliseconds since the epoch.
  pub read_at: i64,
}

/// A page of the documents the reader read last, the one opened last first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecentReadsPage {
  pub items: Vec<RecentRead>,
  pub more: bool,
}

/// What `GET /document-reads` and `GET /document-reads/recent` are held to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentReadsQuery {
  /// At most this many: 30 where none is given, 200 at most.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// What a share read of the document is asked with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedDocumentQuery {
  /// The token the reading browser keeps for itself, 8 to 64 letters, digits, `-` and `_`: a read is kept for it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub visitor: Option<String>,
}

/// What `GET /documents` is filtered and paged by.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentsQuery {
  /// One kind.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  /// One scope.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub scope: Option<String>,
  /// `key:value` for documents whose label `key` is `value`, or `key` alone for those carrying it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  /// A phrase matched whole and without regard to case in the title, the labels and the body.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub q: Option<String>,
  /// `true` for the documents keeping a picture alone, those `hasPicture` marks.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub picture: Option<bool>,
  /// Only documents older than this one, by its id.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  /// Only documents newer than this one, by its id.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// At most this many: 30 where none is given, 200 at most.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// A document to file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInput {
  /// One of the kinds `GET /document-kinds` lists.
  pub kind: String,
  /// Its title; a page with a `title` element of its own may leave it empty.
  pub title: String,
  /// The markdown body, for every kind but a page.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub body: Option<String>,
  /// The HTML, for a page.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub html: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub scope: Option<String>,
  pub actor_name: String,
  #[serde(default)]
  pub labels: Labels,
  /// What it reads as before it is opened, where the filer says it; else it is read out of the body or the page.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
}

/// A document rewritten under its number: each field given replaces its own, and the labels replace the
/// labels whole.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub body: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub html: Option<String>,
  pub labels: Labels,
}

/// One change made in place to a document's words: words that stand exactly once in them are replaced, or new
/// words are put in beside them or at the end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DocumentEdit {
  /// `find`, standing exactly once, replaced by `with`; an empty `with` takes the words away.
  Replace { find: String, with: String },
  /// `text` put in just before `anchor`, which stands exactly once.
  InsertBefore { anchor: String, text: String },
  /// `text` put in just after `anchor`, which stands exactly once.
  InsertAfter { anchor: String, text: String },
  /// `text` put in at the end.
  Append { text: String },
}

/// Changes made in place to a document's words, in their order, each on the words the one before it left; they
/// are made all together or not at all.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentEdits {
  pub edits: Vec<DocumentEdit>,
}

/// How a file is sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContentQuery {
  /// The scheme a hosted page's prelude draws in: `light`, `dark` or `system`, the design's default where
  /// none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub scheme: Option<String>,
  /// The language a hosted page's player speaks, a locale of the console bundle's words; English where none
  /// is named or the words hold none of it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
  /// Send the file itself to keep, under its name.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub download: Option<bool>,
  /// The width in screen pixels a kept picture is drawn at, answered with its copy at the first step of the
  /// ladder at or above it (docs/artifact.md, "A picture drawn small"); a file that is no picture, or a
  /// picture not shrunk to it, goes out as kept.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub width: Option<u32>,
}

impl ContentQuery {
  /// The file as it is kept, to keep under its name.
  pub fn kept() -> Self {
    Self {
      download: Some(true),
      ..Self::default()
    }
  }
}

/// How a document's cover picture is sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PictureQuery {
  /// The width in screen pixels the cover is drawn at, answered with its copy at the first step of the ladder
  /// at or above it (docs/artifact.md, "A picture drawn small"); the whole card where none is named or the card
  /// is no wider.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub width: Option<u32>,
}

/// One kind a document may be filed as.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentKind {
  pub name: String,
  pub description: String,
  /// Whether a document of this kind is the HTML page it keeps, filed as `html` and opened as that page.
  pub hosted: bool,
  /// How many levels of its headings its table of contents lists, 0 for none.
  pub contents_depth: u8,
  /// The icon the screens draw the kind by, a name of the Material Symbols set.
  pub icon: String,
}

/// A page of kinds, in the catalogue's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentKindPage {
  pub items: Vec<DocumentKind>,
  pub more: bool,
}

/// What `GET /label-values` is asked: the label whose values it answers, and how many at most.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LabelValuesQuery {
  /// The label's key.
  pub key: String,
  /// At most this many: 30 where none is given, 200 at most.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// One value a label holds, and how many documents carry it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LabelValue {
  pub value: String,
  pub count: i64,
}

/// A page of a label's values, the most carried first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LabelValuePage {
  pub items: Vec<LabelValue>,
  pub more: bool,
}

/// A page asked by `after` and `limit`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PageQuery {
  /// Only the members after this one, by its id.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// At most this many: 30 where none is given, 200 at most.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// One file a document keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
  pub id: i64,
  pub document_id: i64,
  /// The name it is shown and named by in the body; a last part such as `-ko` before the extension is the
  /// language it is in.
  pub name: String,
  /// Its type as kept.
  pub media_type: String,
  /// What it is read as: `image`, `audio`, `video`, `text`, `page` or `file`.
  pub kind: String,
  pub byte_count: i64,
  /// The caller's word for its part in the document; `head` marks a file a reader is shown at a markdown
  /// document's head, a sound in the listen band. A page stands its sounds where it writes them.
  pub role: Option<String>,
  /// Epoch milliseconds.
  pub created_at: i64,
}

/// A page of attachments, in the order they were kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentPage {
  pub items: Vec<Attachment>,
  pub more: bool,
}

/// A file to attach.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInput {
  pub name: String,
  pub media_type: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  /// The file's bytes in base64.
  pub content: String,
}

/// The office files the office engine opens (`docs/artifact.md`, "Office files"), each by its extension in
/// lower case; both lists are empty where no engine stands.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeFormats {
  /// The extensions a reader who reaches a document wholly changes in place.
  pub edit: Vec<String>,
  /// The extensions shown alone.
  pub view: Vec<String>,
}

/// Who opens an office file, as the engine shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeOpening {
  /// The name the engine shows beside the reader's changes and comments.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  /// The language the engine's own words are shown in, as a language code such as `en` or `ko`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
}

/// An office file opened in the engine: the page a browser posts the token to, in a frame of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeSession {
  /// The engine's page for the file, which a form posts `access_token` and `access_token_ttl` to.
  pub action: String,
  /// The token opening this one file to the engine for this reader.
  pub access_token: String,
  /// When the token ends, in epoch milliseconds.
  pub access_token_ttl: i64,
  /// Whether the reader changes the file, which the engine saves under its own number; else it is shown alone.
  pub editable: bool,
}

/// A file of another WOPI host to open in the engine (`docs/api.md`, "Office files").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostedOfficeOpening {
  /// The file's WOPI address at a host `office.hosts` names.
  pub source: String,
  /// The file's name, whose extension says which of the engine's pages opens it.
  pub name: String,
  /// The language the engine's own words are shown in, as a language code such as `en` or `ko`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
}

/// The engine's page for another host's file, which a browser posts that host's token to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostedOfficePage {
  /// The engine's page for the file, its WOPI address and the language on it.
  pub action: String,
  /// Whether the engine changes files of this extension; else it shows them alone.
  pub edits: bool,
}

/// The token an office engine's call for a file carries in its query.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OfficeAccessQuery {
  /// The token the file was opened with.
  pub access_token: String,
}

/// What the office engine is told of a file it opens, in WOPI's CheckFileInfo shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "PascalCase")]
pub struct OfficeFileInfo {
  /// The file's name.
  pub base_file_name: String,
  /// Its size in bytes.
  pub size: u64,
  /// Its version as its place keeps it, which changes whenever its bytes do.
  pub version: String,
  /// When it was last written, an ISO 8601 moment the engine hands back with each save, so a save made over
  /// a file written since it was opened is refused.
  pub last_modified_time: String,
  /// The account the reader read for.
  pub user_id: String,
  /// The name the engine shows for the reader.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub user_friendly_name: Option<String>,
  /// Whether the reader changes the file.
  pub user_can_write: bool,
  /// Whether the file is saved back at all.
  pub supports_update: bool,
  /// Whether the file is locked while it is open; it never is.
  pub supports_locks: bool,
  /// A file is never saved under a new name beside it.
  pub user_can_not_write_relative: bool,
  /// The origin of the page that frames the engine, which it talks to.
  pub post_message_origin: String,
}

/// Changes made in a kept office file as one more window on it, which every window open on it shows as they land.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeEdits {
  /// The name the open windows show beside the cursor the changes are made at.
  pub actor_name: String,
  /// The changes, made in order; at most 200.
  pub steps: Vec<OfficeStep>,
}

/// One change made in an open office file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum OfficeStep {
  /// Cells of a spreadsheet filled from one cell rightward and downward, row by row: a value as it is typed in a
  /// cell, a formula starting with `=`, an empty one clearing the cell, a null leaving it as it is.
  Cells {
    /// The sheet's name; absent is the sheet the cursor stands on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sheet: Option<String>,
    /// The top left cell, such as `B2`.
    at: String,
    /// The values, a row at a time.
    rows: Vec<Vec<Option<String>>>,
  },
  /// Text found from the start of the file, matching case, and typed over where it is found: its first
  /// occurrence, or every one with `all`.
  Replace {
    /// The text to find, matching case.
    find: String,
    /// The text typed in its place, a line's end as the Enter key; empty deletes what is found.
    with: String,
    /// Every occurrence, not the first alone.
    #[serde(default)]
    all: bool,
  },
  /// The cursor moved to a sheet or slide, by its number from 1.
  Part {
    /// The sheet's or slide's number from 1, in the order the file shows them.
    number: u32,
  },
  /// One of the engine's own commands, such as `.uno:Bold`, with its arguments in the engine's shape.
  Uno {
    /// The command's name, `.uno:` and letters and digits.
    command: String,
    /// Its arguments, each by name as `{"type": ..., "value": ...}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    args: Option<Value>,
  },
}

/// What one change made in an open office file did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeStepDone {
  /// How many cells, occurrences or commands it changed; moving to a sheet or slide changes none.
  pub changed: u32,
}

/// Changes made in a kept office file, saved under its own number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OfficeEdited {
  /// Each change as it went, in the order asked.
  pub steps: Vec<OfficeStepDone>,
  /// The file as it is kept after them.
  pub attachment: Attachment,
}

/// A file put in place of a kept one, which keeps its number and its name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentReplacement {
  /// The type the file is given as, read where its bytes do not settle it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub media_type: Option<String>,
  /// Its part in the document; absent keeps the one the kept file had.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  /// The file's bytes in base64.
  pub content: String,
}

/// A page a document refers to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Reference {
  pub id: i64,
  pub document_id: i64,
  pub url: String,
  /// The page's title as the document or its preview gives it.
  pub title: Option<String>,
  /// The description the page declares for a preview.
  pub preview: Option<String>,
}

/// A page of references, in the document's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReferencePage {
  pub items: Vec<Reference>,
  pub more: bool,
}

/// A share link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Share {
  pub token: String,
  pub document_id: i64,
  /// The share address, a `/` and the token.
  pub url: String,
  /// Epoch milliseconds.
  pub created_at: i64,
  /// Epoch milliseconds; null for a link with no end.
  pub expires_at: Option<i64>,
  /// Whether a password guards what it opens.
  pub password: bool,
}

/// What a live link reads as before it is opened (`docs/api.md`, "Share links"): the values a console writes
/// into the head of the page it serves at the link's address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareHead {
  /// The document's title, as the page shows it.
  pub title: String,
  /// The document's description, led by its kind's word where the page names the kind over the title; absent
  /// where the document has none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
  /// The share read of the cover picture, carrying the token; absent where the document keeps none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub image: Option<String>,
  /// The link's address.
  pub url: String,
  /// The locale of the language the words are in, as Open Graph writes one: `ko_KR`.
  pub locale: String,
  /// The name the card stands under.
  pub site_name: String,
  /// The Open Graph type: `article`.
  pub r#type: String,
  /// The word the page names the document's kind by; absent where the page names none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
}

/// The language a share head is asked in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HeadQuery {
  /// A locale of the console bundle's words; English where none is named or the words hold none of it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
}

/// A page of live links, oldest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharePage {
  pub items: Vec<Share>,
  pub more: bool,
}

/// What `GET /shares` is filtered and paged by.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharesQuery {
  /// One document's link.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub document_id: Option<i64>,
  /// Only the links made after this time, in epoch milliseconds: the last item's `createdAt`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  /// At most this many: 30 where none is given, 200 at most.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// A link to make.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareInput {
  pub document_id: i64,
  /// When it stops opening, in epoch milliseconds; none for a link with no end.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub expires_at: Option<i64>,
  /// The password that guards what the link opens, 4 to 128 characters; none for a link with no password. A link
  /// that already stands keeps the password it has.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub password: Option<String>,
}

/// A link's password set anew.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharePasswordInput {
  /// The password, 4 to 128 characters; null takes the link's password off.
  pub password: Option<String>,
}

/// The password a pass to a link is asked with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharePassQuery {
  /// The link's password.
  pub password: String,
}

/// A pass to the document a link with a password opens: it stands in the token's place in every share read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharePass {
  pub pass: String,
  /// Epoch milliseconds.
  pub expires_at: i64,
}

/// A document filed and a link to it opened in one call: what a document is handed to somebody as.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Publication {
  pub document: Document,
  /// The link that opens it, with no end: it names the document, so it serves the body the document stands
  /// with whenever it is opened.
  pub share: Share,
}

/// Where an import stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ImportState {
  Fetching,
  Filed,
  Failed,
}

impl ImportState {
  /// The word the store keeps.
  pub fn word(self) -> &'static str {
    match self {
      Self::Fetching => "fetching",
      Self::Filed => "filed",
      Self::Failed => "failed",
    }
  }

  /// The state a stored word names; none for a word that names none.
  pub fn of_word(word: &str) -> Option<Self> {
    [Self::Fetching, Self::Filed, Self::Failed]
      .into_iter()
      .find(|state| state.word() == word)
  }
}

/// One import.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Import {
  pub id: i64,
  /// The address asked for.
  pub url: String,
  pub state: ImportState,
  /// The document it filed; null until it is filed.
  pub document_id: Option<i64>,
  /// Why it failed; null otherwise.
  pub error: Option<String>,
  /// Epoch milliseconds.
  pub created_at: i64,
}

/// A page to import.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportInput {
  pub url: String,
  /// The document's title; the page's own where none is given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub scope: Option<String>,
  pub actor_name: String,
}

/// How many members of each resource a scope holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScopeCounts {
  pub documents: i64,
  pub attachments: i64,
  pub shares: i64,
  pub imports: i64,
}

/// What the service holds under one scope, counted by resource.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScopeHolding {
  pub scope: String,
  pub counts: ScopeCounts,
  /// Null for a read, `released` once let go of, `preview` for a dry run.
  pub state: Option<String>,
}

/// Whether a removal is only previewed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DryRunQuery {
  /// Answer what would go, and let go of nothing.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub dry_run: Option<bool>,
}

/// The shape a storage place's field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum StorageFieldShape {
  Text,
  Number,
}

/// One setting a kind of place takes beside its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StorageField {
  pub key: String,
  pub shape: StorageFieldShape,
  /// Whether a value naming the place must give it.
  pub required: bool,
}

/// One kind of place a document's files may be kept at (`docs/artifact.md`, "Places").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StoragePlace {
  pub name: String,
  /// What it is, in one English sentence.
  pub description: String,
  pub fields: Vec<StorageField>,
}

/// Every kind of place, in the catalogue's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StoragePlaces {
  pub places: Vec<StoragePlace>,
}

/// A link's storage value written: an object naming its kind in `place` and its settings beside it, or null to
/// follow the link above.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StorageInput {
  #[serde(default)]
  pub value: Option<Value>,
}

/// One rule of a link of the delegation chain: whom it names and its value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StorageRule {
  pub who: String,
  pub value: Value,
}

/// A link's entry of the storage setting, as the account service answers it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StorageEntry {
  pub kind: String,
  /// `platform` or `unit:<id>`.
  pub link: String,
  /// The link's own value, none where it follows above.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub value: Option<Value>,
  /// `allow`, `lock` or `inherit`.
  pub delegation: String,
  #[serde(default)]
  pub rules: Vec<StorageRule>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub set_by: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub set_at: Option<i64>,
  /// The farthest link above holding a lock, where one does.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub locked_by: Option<String>,
  /// Whether the caller may change the entry now.
  pub writable: bool,
}

/// What an account's removal counts and takes (`docs/api.md`, 「Removing an account or a unit」).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct AccountHeld {
  /// The documents it owns.
  pub documents: i64,
  /// The documents of other accounts shared with it.
  pub member_shares: i64,
  /// The imports it asked for.
  pub imports: i64,
  /// Its reads of documents.
  pub reads: i64,
}

/// What a unit's removal counts and takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct UnitHeld {
  /// The documents it owns.
  pub documents: i64,
  /// The documents of other owners shared with it.
  pub unit_shares: i64,
  /// The imports it asked for.
  pub imports: i64,
  /// Its reads of documents.
  pub reads: i64,
}

/// What a removal would take now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemovalCounts<T> {
  pub counts: T,
}

/// What a removal took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Removed<T> {
  pub removed: T,
}

/// The company a unit's removal may name, which the service does not read.
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct UnitRemovalQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub company: Option<String>,
}
