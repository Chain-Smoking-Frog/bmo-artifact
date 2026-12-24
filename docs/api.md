# The boundary: bmo-artifact

bmo-artifact keeps documents, finds them again and shares them by link, with members and with organisation units: records, learning books, imported
pages and HTML pages, each with its body, its attachments, the pages it refers to and its cover picture. It
is an upstream (bmo-chat's `docs/conventions.md`, 「Upstream and downstream」): a harness takes it as its
first entry point through its MCP server, with no console and no other unit running beside it but the page
reader it imports through. It runs no research and speaks no narration: a research run is a client's work
that files its result here, and a narration is a sound a client attaches. This document is the whole of what
it serves and of what it calls; another repository reaches it through nothing else.

```mermaid
flowchart TD
  H[A harness] -->|stdio| M[bmo-artifact mcp]
  C[Any other caller] -->|HTTP| S[The service]
  M -->|the client| S
  P[A tool host] -->|one process a call| A[artifact-tool]
  A -->|the client| S
  S --> D[(The document tables)]
  S --> F[A document's place: the file root, a SharePoint library, or a synced folder on a node]
  S -->|bmo-explorer's client| E[Page reading]
  S -->|bmo-web's client| W[The account service]
  S -->|its page token road| T[An optional page-token service]
  S -->|Microsoft Graph| F
  S -->|bmo-node's client| N[The node service]
  N -->|its hub's transfer, and one command| F
```

## Versioning

- **The version is the set's** (bmo-chat's `docs/conventions.md`, 「Versions」): a build reads it off the git
  tag when it is made, which the testbed hands it as `BMO_VERSION`, and `GET /health`, the MCP server's
  `serverInfo` and `--version` answer it.
- **The Cargo manifest's version, the console bundle's package version and the OpenAPI document's** are a
  placeholder that never moves; no change moves a version.

## The wire

- **The wire format is bmo-chat's** (`docs/conventions.md`, 「The common wire format」 and 「API design」):
  camelCase keys, times in epoch milliseconds, ids as signed 64-bit integers, a page as `items` and
  `more`, a failure as a status with `code` and `error`.
- **Every route takes a bearer,** as `Authorization: Bearer <credential>`: the service's token, the console's, or
  the key of a unit the account service judges (「Callers」). A missing bearer is refused 401 `unauthorized`, and
  so is a wrong one where no account service is named. The service's token must be named, and with none the server
  does not start; an empty console token lets no console in.
- **The service's token reaches every route but the console face,** which takes the console's token, or the key
  of a unit holding a relation on the screens (「Callers」), and no other bearer. The console's token reaches only the console face and what its screens use, under the guard 「The console」
  states.
- **The paths carry no prefix.** Whatever serves the service to a browser mounts it under its own path.
- **What a caller reads depends on who it reads for** (「Readers」).
- **A caller's strings are opaque:** `scope` is what a document or an import is held under, `actorName`
  who filed it, and `labels` the caller's own metadata, an object of strings. The service stores and
  matches them and never reads meaning into them.
- **Every answer is English,** a sentence or a status code.
- **`docs/openapi.json` is the contract,** an OpenAPI 3.1 document generated from the service's own types:
  every route with its parameters, bodies, answers and codes and how far the console's token reaches it under
  `x-console`, the events under `x-events`, the tools under `x-tools`, the plugin under `x-harness` and the
  units it calls under `x-calls`. A test fails where the
  committed document differs from what the code generates; `bmo-artifact openapi` prints it.

### Codes

| Status | `code` | When |
|---|---|---|
| 400 | `bad-request` | the body, the query or a path key is not the shape the route takes, or a call names both an account and a unit (「Readers」); the sentence names what |
| 401 | `unauthorized` | the token is missing or wrong, or is one the console face does not admit, the service's own among them |
| 403 | `forbidden` | the console's token on a route its screens do not use, or without the role or owner key the screen needs; a reader on a route that changes a document or how it is shared, where it reads the document alone; a call naming no owner on a route that files or changes; any reader not holding `admin` on `platform:root` on a route that reaches every document (「Readers」) |
| 403 | `password-required` | a share read or event stream asked with the token of a link that has a password, or with a pass that no longer holds (「Share links」) |
| 403 | `wrong-password` | `GET /shares/{token}/pass` with a password that is not the link's |
| 404 | `no-route` | no route answers this method and path |
| 404 | `not-found` | nothing stands at the key the path names |
| 409 | `conflict` | the member does not take the change: a body for a page, HTML for any other kind; a member or unit share of a document whose owner stands in no company, or a unit share of one with no owner; a kept file replaced while a window has it open in the office engine (「Office files」) |
| 410 | `gone` | a share link that has ended, and what it opened; an event stream resumed from before the window the service keeps |
| 413 | `too-large` | the body or an attachment is over its ceiling |
| 429 | `too-many-attempts` | `GET /shares/{token}/pass` while the link is held after wrong passwords; `Retry-After` names the seconds left |
| 422 | `read-only` | a member share asked with a permission other than `read` (「Member shares」) |
| 422 | `other-company` | a member or a unit outside the company the document's owner stands in (「Member shares」, 「Unit shares」) |
| 500 | `failed` | the service failed: its store or its file root; the sentence is the failure |
| 502 | `upstream-failed` | the account service, the page token road or a document's place failed, or the settings name none, where a call needs it (「What this service calls」) |
| 4xx | the account service's | a storage write the delegation chain refused, with the status and the code it answered: 400 `bad-link` or `bad-value`, 403 `forbidden`, 404 `not-found`, 409 `locked` (「Storage places」) |


### Lists

- **A page is newest first** unless its route says otherwise, at most `limit` items, 30 where none is
  given and 200 at most; a `limit` that is not a whole number from 1 is refused `bad-request`.
- **`before` and `after` are ids:** `before` asks for the members older than the one named, `after` for the
  ones newer. A page answers `more` where something stands past its last item.

### Readers

A call reads for one of three readers, and the reader decides which documents it reaches (docs/artifact.md,
「Owners」). Every reader is an owner the call names, or none: no caller, the holder of the service's own token
among them, reaches every document. What this section says of a call on the service's token holds of a call under
the key of a unit holding a relation on the documents, and what it says of the console's token of a call under a
key holding one on the screens (「Callers」).

- **An account reader** is the account a call names in `Owner-Key`, by its number: the console relaying for any
  signed-in reader, and a caller holding the service's token that names an account, as a supervisor's MCP server and
  artifact verb do for the account they act for. It is the subject `user:<key>` to the account service.
- **A unit reader** is the organisation unit a call holding the service's token names in `Owner-Unit`, by its
  number as the account service numbers its units, as a supervisor filed under a unit acts for it. It is the subject
  `unit:<number>` to the account service.
- **An account reader and a unit reader reach a document as far as the account service's relations say**
  (docs/artifact.md, 「Owners」; 「What this service calls」): wholly where it answers `editor` on
  `artifact/document:<number>`, so the reader reads it and rewrites, attaches to, replaces and removes the files of,
  lets go of and shares it on the routes it reaches; to read alone, answered with `permission` `read`, where it
  answers `viewer`; and not at all otherwise. A list asks the account service which documents the reader views and
  which it edits. The relations the documents call for are written before each such decision; where the account
  service fails, or the settings name none, the call is refused 502 `upstream-failed`.
- **A call naming no owner** is a call on the service's token with neither header. It reaches the documents a live
  share link opens (「Share links」) and no other, each to read alone, answered with `permission` `read`: it lists
  those whose link the account service answers holds `viewer` on them (a link it does not hold, or whose tuple has
  ended, lists nothing, and one that does not answer refuses the call 502 `upstream-failed`), reads them and everything under them, and keeps a read
  as the one reader standing for every caller without an account. A link with a password opens nothing to it: its
  document is neither listed nor read, and reading it directly is `not-found`. Every route that files a document or changes one or how it is shared refuses it 403 `forbidden`, the
  sentence saying the call names no owner: `POST /documents`, `POST /publications`, `POST /imports`, every route
  that changes or shares a document an account reader would be refused on where it reads it alone, `PUT
  /storage/{link}` and the routes of 「Removing an account or a unit」.
- **What a reader does not reach is not there for it:**
  - `GET /documents` lists what it reaches alone, `GET /label-values` counts those alone, `GET /shares` lists their
    live links alone, and the reads (「Reads」) hold those alone;
  - `GET /documents/{documentId}` and every route under it answer a document it does not reach 404 `not-found`, in
    the sentence of a document that does not stand, and so does every route that changes one;
  - a route that changes a document or how it is shared — `PATCH` and `DELETE /documents/{documentId}`, `POST
    /documents/{documentId}/attachments`, `PUT` and `DELETE /documents/{documentId}/attachments/{attachmentId}`,
    `POST /shares`, `DELETE /shares/{token}`, and every route of 「Member
    shares」 and 「Unit shares」 — is refused 403 `forbidden` on a document it reads alone;
  - `GET /imports/{importId}` answers the imports its owner asked for alone, any other 404 `not-found`;
  - `GET /events` and the routes of 「Scopes」, which reach every document, are for a reader the account service
    answers holds `admin` on `platform:root`: every other reader is refused 403 `forbidden`;
  - a call on the console's token with no `Owner-Key` owns nothing and has nothing shared with it.
- **`Owner-Key` and `Owner-Unit` are trusted as the caller's credential vouches for them.** The console's `Owner-Key`
  is its word for its signed-in reader (bmo-ui's `docs/console-bundles.md`, 「Roles and the owner key」); a holder of
  the service's token names the account or the unit it acts for. A call on the service's token naming both is
  refused 400 `bad-request`, and so is an `Owner-Key` that is not a whole number and an `Owner-Unit` that is not a
  positive whole number. The console's token
  never acts for a unit: on it `Owner-Unit` is not read, and the call reads for the account `Owner-Key` names.
  `Owner-Role` is the console face's guard alone, which holds a screen's call to a role allowing `member` (「The
  console」), and decides no document's reach. No body field names a reader or an owner.
- **The share reads, the share head and the readings** are held to their token alone, whoever reads.

## Callers

- **A unit calls under its own key,** the one the `identity` deploy step makes at the data root's
  `env/identity/artifact.token` and the account service knows each unit's by. The service's and the console's
  tokens are still taken; a bearer that is neither is asked of the account service, `POST /callers/check` with it
  as `key`, and an unknown key, or one whose unit does not hold the relation, is refused 403 `forbidden`; where the
  account service does not answer, 502 `upstream-failed`.
- **The console face answers a key as it answers its token:** a bearer it does not admit, an unknown key among
  them, is refused 401 `unauthorized` there.
- **The relation asked is the route's:** `viewer` for `GET`, `HEAD`, `OPTIONS`, `POST /project-source/resolve` and
  `POST /links/resolve`, which only read, `editor` for any other call, on
  `artifact/screen:*` for the console's screens, which makes the call the console's under the face's guard, and on
  `artifact/document:*` for every other unit, which makes it the service's. `GET /health` is also open to a unit
  holding `viewer` on `artifact/health:root`. The `/links` routes are asked otherwise (「Linked documents」).
- **A call that names an account or a unit it acts for** needs that right too: `act_for` on `artifact/user:<key>`
  for `Owner-Key`, and for `Owner-Unit` on `artifact/unit:<number>`; the console never acts for a unit. What the
  named reader then reaches is decided as 「Readers」 says.
- **The service declares its own relations** from `relations.toml`, compiled in, as soon as the account service
  answers: the units that call it and the right each has, and the health route's reader. `PUT /relations/designed`
  under the service's key replaces the list; a refusal is said once and the service goes on. The relations of
  links, owners and shares are written when they are made (docs/artifact.md, 「Owners」, 「Links」), not declared.
- **Without a key** the service runs and answers its tokens; it declares nothing and no unit calls it by a key. With
  no account service named it asks nothing.

## The ground

- **`GET /ground`** answers 200 with `account`, the account the call names in `Owner-Key` (null where it names
  no account or a unit), and `administrator`, whether the account service answers that account holds `admin` on
  `platform:root` (「Readers」). It is the answer a call that opens a file of this machine takes where no
  receiver is named anywhere the call reads (「The artifact verb」 and 「The harness plugin」): the machine whole
  where that relation holds, and `ground-unknown` otherwise. The console's token does not reach the route; the
  service's token and the key of a unit holding `viewer` on the documents do.

## Documents

A document is one row of the document tables and one file at its place (docs/artifact.md, 「Where it
lives」).

| Field | Holds |
|---|---|
| `id` | the document's number |
| `kind` | one of the kinds below |
| `title` | its title; its question, where it kept no title |
| `scope` | what it is held under, null where none was given |
| `actorName` | who filed it; the author the row keeps, where it kept no actor name |
| `owner` | the account key of the account that owns it, as `Owner-Key` named it when it was filed; null for a document an account does not own (docs/artifact.md, 「Owners」) |
| `ownerUnit` | the number of the organisation unit that owns it, as `Owner-Unit` named it when it was filed; null for a document a unit does not own. A document has at most one of `owner` and `ownerUnit`, and one with neither has no owner |
| `labels` | the caller's metadata |
| `description` | what it reads as before it is opened: the one the filer gave, else a page's declared description, else the opening prose of its body as plain words; cut at 160 characters; null where it has none |
| `attachmentCount` | how many files it keeps |
| `hasPicture` | whether it keeps a picture, kept beside it or, for a page, written inside it as data, so `GET /documents/{documentId}/picture` has a cover to send |
| `createdAt`, `changedAt` | when it was filed and last rewritten |
| `permission` | for a reader that reads the document alone, through a share or a share link, the permission it reads it under, `read` (「Readers」); absent where the reader reaches it wholly, and in every event |

### Kinds

Each kind is a module of its own answering one shape (docs/artifact.md, 「Kinds」); `GET /document-kinds`
lists them in the catalogue's order, each `name`, `description`, `hosted` (whether the document is opened
as the page it keeps), `contentsDepth` (how many levels of its headings its table of contents lists,
0 for none) and `icon` (the name of the icon the screens draw the kind by, in the Material Symbols set);
its `after` is a kind's place in the catalogue, counted from 1. A row whose kind no module
answers reads as `record`.

| Kind | What it is | Its file |
|---|---|---|
| `record` | data put in order and kept | the markdown body as filed |
| `learning` | study material, a book of parts, chapters and sections | the markdown body as filed |
| `import` | a page brought in whole through `POST /imports` | the markdown the import wrote |
| `page` | an HTML page kept as it stands | the HTML as filed |

### Labels

`GET /label-values` answers the distinct values the label `key` holds across the listed documents, each
`value` and `count` (how many documents carry it), the most carried first and, among equals, in the
values' order. A page answers at most `limit`, `more` where values stand past it, and takes no cursor. A
blank `key` is refused `bad-request`. The values are the callers' own strings, matched as they are written.

### Routes

| Route | Takes | Answers |
|---|---|---|
| `GET /documents` | query `kind?`, `scope?`, `label?`, `q?`, `picture?`, `before?`, `after?`, `limit?` | 200, a page of documents |
| `POST /documents` | `kind`, `title`, `body?`, `html?`, `scope?`, `actorName`, `labels`, `description?` | 201, the document |
| `GET /documents/{documentId}` | | 200, the document |
| `PATCH /documents/{documentId}` | `title?`, `body?`, `html?`, `labels` | 200, the document |
| `POST /documents/{documentId}/edits` | `edits` | 200, the document |
| `DELETE /documents/{documentId}` | | 204 |
| `GET /documents/{documentId}/content` | query `scheme?`, `download?` | 200, the file |
| `GET /documents/{documentId}/picture` | query `width?` | 200, the cover picture as JPEG |
| `POST /documents/{documentId}/reads` | | 204 |
| `GET /document-reads` | query `limit?` | 200, a page of the documents most read |
| `GET /document-reads/recent` | query `limit?` | 200, a page of the documents the reader read last |
| `GET /document-kinds` | query `after?`, `limit?` | 200, a page of kinds |
| `GET /label-values` | query `key`, `limit?` | 200, a page of the values one label holds |

- **`GET /documents` filters in the reading itself,** so a filtered page is a full one. `kind` holds it to
  one kind and `scope` to one scope; `label` is `key:value` for documents whose label `key` is `value`, or
  `key` alone for those carrying it; `q`, cut to 200 characters, holds it to documents saying the phrase,
  matched whole and without regard to case in the title, the labels and the body, and, where the phrase is a
  number with or without a leading `#`, to the document of that number as well. A blank `q` is no search.
  `picture` set to `true` holds it to the documents keeping a picture, those `hasPicture` marks.
- **`POST /documents` files a document.** `page` takes `html` and nothing in `body`; every other kind takes
  `body` and no `html`. The title is required, except for a page whose own `title` element gives one.
  Each distinct http or https link the body makes becomes one of the document's references. Its owner is the
  account the call names in `Owner-Key`, or the unit it names in `Owner-Unit`; a call naming neither is refused 403
  `forbidden` (「Readers」). Refused `bad-request` for a kind no module answers, an empty title or body, or a body and HTML given the wrong
  way round.
- **A number that stands for no document answers 404 `not-found`** on `GET /documents/{documentId}` and
  every route under it: none was filed under it, or its row left no document (docs/artifact.md, 「Where it
  lives」).
- **`PATCH /documents/{documentId}` rewrites it under its number;** its attachments and share links stay.
  `labels` replaces the labels whole; a `title`, `body` or `html` given replaces that one, and its
  references are read again from a new body. A body for a page or HTML for any other kind is refused
  409 `conflict`.
- **`POST /documents/{documentId}/edits` changes part of its file in place,** title, labels, attachments and
  share links kept. Each edit is `replace` (`find`, `with`), `insertBefore` or `insertAfter` (`anchor`, `text`)
  or `append` (`text`), made in order on the words the one before left; the words `find` or `anchor` names
  must stand exactly once in the file, its markdown or its page's HTML. The edits are made all together or not
  at all, under a hold on the document's row, and the description and references are read again as a rewrite
  reads them. Refused 409 `conflict`, naming the edit by its place, for words that stand nowhere or more than
  once and for a document keeping no text file, and `bad-request` for no edits, empty words to find or a body
  left empty. Only a reader who reaches the document wholly edits it. It is a `document.changed`.
- **`DELETE /documents/{documentId}` lets go of the document** as letting go of its scope lets go of each it
  holds (「Scopes」): its row, its labels, its files, attachments and references, its member and unit shares, and its
  share link, which leaves its note behind. A reading issued for it opens nothing after. An import that filed it keeps its own
  record. It is a `document.deleted`, and its link a `share.deleted`.
- **`GET /documents/{documentId}/content`** sends the file: `text/markdown` for a markdown kind, never
  cached. A page goes out as a hosted page (docs/artifact.md, 「An HTML page」): its prelude ahead of its
  first element in the scheme `scheme` names, `light`, `dark` or `system`, the design's default where none is named, under the
  sandboxed page policy. Its sounds stand in the player speaking the language `language` names, a locale of the
  console bundle's words, English where it names none or one the words do not hold, and play from a reading
  address (「Readings」). `download=true` sends the file itself to keep, under its name. 404 `not-found`
  where the document has no file inside its folder.
- **`GET /documents/{documentId}/picture`** sends the picture a link's preview card shows: the first its
  body draws by a kept file's name (docs/artifact.md, 「Attachments」), else the first it keeps, upright,
  fitted inside 1200 pixels, never enlarged, laid on white, as JPEG. `width` asks it drawn small: that card's
  copy at the first step of the ladder at or above it, as docs/artifact.md 「A picture drawn small」 says, the card
  itself where it is no wider. 404 `not-found` where it has none.

### Reads

A read is one reader's day on one document (docs/artifact.md, 「Reads」). The service keeps the reads of the
last seven days, a day being the service clock's day in UTC, each with the moment the reader last opened the
document that day.

A document most read:

| Field | Holds |
|---|---|
| `document` | the document, as `GET /documents` answers it |
| `reads` | how many reads it has in the last seven days |

A document the reader read last:

| Field | Holds |
|---|---|
| `document` | the document, as `GET /documents` answers it |
| `readAt` | when the reader last opened it, in milliseconds since the epoch |

- **`POST /documents/{documentId}/reads` keeps a read** of the document for the call's reader: the account its
  `Owner-Key` names, the unit its `Owner-Unit` names, or, where it names neither, one reader standing for every
  caller without an account. The same
  reader's second read of the document on the same day keeps no second read and moves the first to that moment.
  A document the reader does not reach is `not-found` (「Readers」).
- **`GET /shares/{token}/document` with `visitor` keeps a read** for that visitor, the token a browser keeps for
  itself and a share page sends, 8 to 64 letters, digits, `-` and `_`; a `visitor` of any other shape is refused
  `bad-request`, and without one nothing is kept (「Share links」).
- **Keeping a read lets go of every read older than the seven days.**
- **`GET /document-reads` answers the documents most read** in the last seven days, the most first and, among
  equals, the newest first; at most `limit`, `more` where documents stand past it, and no cursor. A document with
  no read in the seven days is not among them. It holds the documents the call's reader reaches alone, each with
  its permission where it reads it alone (「Readers」).
- **`GET /document-reads/recent` answers the documents the call's reader read last** in the last seven days,
  the one opened last first and, among equals, the newest first; at most `limit`, `more` where documents stand
  past it, and no cursor. The reader is the one `POST /documents/{documentId}/reads` keeps reads for, so it holds
  that reader's reads and never another's; a visitor's reads through a share link are no account's. It holds only
  the documents that reader still reaches, each with its permission where it reads it alone (「Readers」).
- **A read raises no event,** and goes with its document when the document is let go of.

## Attachments

| Field | Holds |
|---|---|
| `id`, `documentId` | the attachment and its document |
| `name` | the name it is shown and named by in the body; a last part such as `-ko` before the extension is the language it is in (docs/artifact.md, 「Attachments」) |
| `mediaType` | its type as kept |
| `kind` | what it is read as: `image`, `audio`, `video`, `text`, `page` or `file` |
| `byteCount` | its size |
| `role` | the caller's word for its part in the document, null for none; `head` marks a file a reader is shown at a markdown document's head, a narration's sound among them, which the reader plays in the listen band; a sound named as a head sound is with another language stands beside it there (docs/artifact.md, 「How a document is drawn」). A page stands its sounds where it writes them, by their names (docs/artifact.md, 「An HTML page」) |
| `createdAt` | when it was kept |

| Route | Takes | Answers |
|---|---|---|
| `GET /documents/{documentId}/attachments` | query `after?`, `limit?` | 200, a page of attachments, in the order they were kept |
| `POST /documents/{documentId}/attachments` | `name`, `mediaType`, `role?`, `content` in base64 | 201, the attachment |
| `GET /documents/{documentId}/attachments/{attachmentId}` | query `scheme?`, `language?`, `download?`, `width?`; the `Range`, `If-None-Match` and `If-Range` headers | 200 or 206, the bytes; 304 where the cache holds them |
| `PUT /documents/{documentId}/attachments/{attachmentId}` | `content` in base64, `mediaType?`, `role?` | 200, the attachment |
| `DELETE /documents/{documentId}/attachments/{attachmentId}` | nothing | 204 |

- **A file is kept as docs/artifact.md 「Attachments」 says:** its kind read from its bytes and its name, a
  picture kept upright as AVIF, a name the document already keeps refused `bad-request`. One file is at
  most 64 MiB, refused `too-large` past it. A kept file's nature fills the document's category where its
  filer left it blank, and a word the filer gave is never stood over (docs/artifact.md, 「A document's category」).
- **`PUT` replaces a kept file under its own number and name,** read and kept as a new file is; `role` absent keeps
  the role it had, and `createdAt` becomes the moment the new bytes were kept. **`DELETE` removes it** with its
  bytes. Both are refused 403 `forbidden` on a document the reader reads alone, and answer `not-found` for an
  attachment of another document. `PUT` is refused 409 `conflict` while a window has the file open in the office
  engine (「Office files」).
- **The bytes go out under a tag, `ETag`, that changes whenever the file is written,** with `Cache-Control:
  private, no-cache`: a cache keeps them and asks each time, answered 304 while they stand and the new bytes once
  they are replaced. A range asked under an `If-Range` that names another tag is answered with the whole file.
  The share and reading routes for an attachment, and the cover picture's routes, answer alike.
- **`width`** asks a kept picture drawn small: the copy at the first step of the ladder at or above it,
  answered 200 whole, as docs/artifact.md 「A picture drawn small」 says; a width a picture is not shrunk to
  sends the file as kept. The share and reading routes for an attachment take it alike.
- **The bytes are served** with `Range` answered 206, an HTML file as a hosted page as the content route
  does, and every other file under the policy that lets nothing on it run. `download=true` sends it to
  keep. A file sent as it is kept carries its name whether it is opened in place or sent to keep, and one no
  browser shows in place, such as an app or an archive, is sent to keep without `download` too; an office file
  is not. The share and reading routes for an attachment answer alike. An attachment of another document is
  `not-found`.

## Office files

A file the office engine reads opens in it (docs/artifact.md, 「Office files」). The engine is reached through this
service alone: its pages and its socket are relayed under `/office/editor/`, and the engine reaches the file's
bytes on the WOPI routes, which stand outside the bearer and read a token of their own.

| Route | Takes | Answers |
|---|---|---|
| `GET /office/formats` | nothing | 200, `edit` and `view`, the extensions the engine edits and those it only shows; both empty where no engine stands or it does not answer |
| `POST /documents/{documentId}/attachments/{attachmentId}/office` | `name?`, the name the engine shows beside the reader's changes, the reader's own full name or login at the account service where none is given; `language?`, the language of the engine's words | 200, `action`, the engine's page for the file, `accessToken` and `accessTokenTtl`, the moment it ends in epoch milliseconds, which a form posts to `action`, and `editable` |
| `POST /office/hosted` | `source`, a file's WOPI address at a host `office.hosts` names; `name`, the file's name; `language?` | 200, `action`, the engine's page for that file, and `edits`, whether the engine changes its extension |
| `GET`, `POST /office/editor/{rest}` | the engine's own path and query | the engine's answer, relayed as it comes; a socket asked for is relayed frame by frame |
| `GET /wopi/documents/{documentId}/attachments/{attachmentId}` | query `access_token` | 200, the file's WOPI CheckFileInfo |
| `GET /wopi/documents/{documentId}/attachments/{attachmentId}/contents` | query `access_token` | 200, the bytes, under `X-WOPI-ItemVersion` |
| `POST /documents/{documentId}/attachments/{attachmentId}/office/edits` | `actorName`, the name shown beside the cursor the changes are made at; `steps`, 1 to 200 changes made in order | 200, `steps`, each change's `changed`, and `attachment`, the file as kept after them |
| `POST /wopi/documents/{documentId}/attachments/{attachmentId}/contents` | query `access_token`; the bytes; `X-COOL-WOPI-Timestamp` | 200, `LastModifiedTime`; the file replaced (「Attachments」); 409 with `COOLStatusCode` 1010 over a file written since |

- **A session** is answered for a file whose extension the engine names, to a reader the document reaches;
  `editable` is true for a reader who reaches it wholly and the engine edits the extension. A file the engine
  does not read is `bad-request`; where no engine is set, `not-ready`.
- **Another WOPI host's file** is opened by that host, which the settings list under `office.hosts`: it keeps
  the file's access, issues its own token and answers the engine's WOPI calls at `<host>/wopi/…`. `POST
  /office/hosted` asks no document's access and answers the engine's page alone, to which the host's token is
  posted. A source outside the listed hosts, or a name whose extension the engine does not read, is
  `bad-request`; where no engine is set, `not-ready`.
- **The token** names the document, the file, the reader and whether it writes, signed with a key drawn from the
  service's token, so it outlives a restart. A WOPI call whose token does not open, has ended or names another
  file is 401 `unauthorized`; a save under a token that does not write, or by a reader who no longer reaches the
  document wholly, is 403 `forbidden`; a body past 64 MiB is `too-large`.
- **A save is made over the file as the engine read it alone.** CheckFileInfo names `LastModifiedTime`, the second
  the file was kept with a fraction drawn from its place's version, and a save hands it back as
  `X-COOL-WOPI-Timestamp`. A save without it, as a window told to overwrite sends, or with a moment the file has
  moved past, is answered 409 `{"COOLStatusCode": 1010}`, which the window shows as the file changed under it; a
  save that lands answers the new moment.
- **Changes are made as one more window on the file.** The edit route opens the file on the engine's socket under
  a token of its own, named `actorName`, so each window open on it shows the changes land at that cursor as they
  are made, each followed by the settings' `office.pace`. The steps are `cells`, a spreadsheet's cells filled from
  `at`, a plain cell such as `B2`, on `sheet` or the current one; `replace`, text found from the file's start
  matching case and typed over, the first occurrence or with `all` every one; `part`, the cursor moved to a sheet
  or slide by its number; and `uno`, one of the engine's commands with its arguments. A step that is not the shape
  is `bad-request` before the engine is asked, and one that does not fit the file the engine loaded, cells in a
  text document or a sheet it lacks, is `bad-request` before anything is changed. The engine then saves the file
  through the WOPI routes, and the route answers once that save has reached them, with the file as kept; a save
  refused there is `upstream-failed`, and so is a step that fails, naming it and saying whether the ones before it
  were saved. The reader must reach the document wholly and the engine edit the extension.
- **A window open on a file** is a socket relayed to the engine for it, or an edit route at work on it; while one
  stands, `PUT` on the attachment is refused 409 `conflict`, so no bytes land under the engine's copy.
- **The editor relay** lets through only the engine's editor files, and the socket and files of a file whose WOPI
  address is this service's own or a listed host's: named in the path, or as the one `WOPISrc` of the query of
  the engine's first socket (`cool/ws`) and its clipboard (`cool/clipboard`); every other path is `not-found`. A
  call the engine does not answer is 502 `upstream-failed`.

## References

A reference is a page a document refers to: a link its body makes, the page an import came from, or a
work that page cites.

| Field | Holds |
|---|---|
| `id`, `documentId` | the reference and its document |
| `url` | the page's address |
| `title` | the page's title as the document or its preview gives it, null where neither does |
| `preview` | the description the page declares for a preview, null where it declares none or has not been read |

| Route | Takes | Answers |
|---|---|---|
| `GET /documents/{documentId}/references` | query `after?`, `limit?` | 200, a page of references, in the document's order |
| `GET /documents/{documentId}/references/{referenceId}` | | 200, the reference, its preview read |
| `GET /documents/{documentId}/references/{referenceId}/image` | | 200, the page's preview picture |

- **A preview is read through bmo-explorer's client** (「What this service calls」) and kept under the file
  root: a preview for a week, a picture for a month, a failure for a day. The list answers what is kept; one
  reference read alone reads its preview where none is kept fresh, and waits for bmo-explorer's answer however
  long it takes.
- **The image** goes out as the type its bytes are, not sniffed and sandboxed; 404 `not-found` where the
  page declares none or it could not be fetched.

## Share links

A share link opens one document for whoever holds its token. A document has at most one live link.

| Field | Holds |
|---|---|
| `token` | the link's token, 8 to 128 letters, digits, `-` and `_` |
| `documentId` | the document it opens |
| `url` | the share address the settings name, a `/` and the token |
| `createdAt` | when it was made |
| `expiresAt` | when it stops opening, null for a link with no end |
| `password` | whether a password guards what it opens |

| Route | Takes | Answers |
|---|---|---|
| `GET /shares` | query `documentId?`, `after?`, `limit?` | 200, a page of live links, oldest first; `after` is a `createdAt` |
| `POST /shares` | `documentId`, `expiresAt?`, `password?` | 201, the link made; 200, the live link that already stands |
| `GET /shares/{token}` | | 200, the link |
| `PUT /shares/{token}/password` | `password`, a string or null | 200, the link |
| `DELETE /shares/{token}` | | 204 |

The **share reads** open, to whoever holds a live link's token, the one document it opens, each answering
what the route under `/documents/{documentId}` it stands for answers for that document:

| Route | Takes | Answers |
|---|---|---|
| `GET /shares/{token}/document` | query `visitor?` | 200, the document; with `visitor`, a read kept (「Reads」) |
| `GET /shares/{token}/kind` | | 200, the document's kind, as `GET /document-kinds` lists it |
| `GET /shares/{token}/content` | query `scheme?`, `language?`, `download?` | 200, the file |
| `GET /shares/{token}/picture` | | 200, the cover picture as JPEG |
| `GET /shares/{token}/attachments` | query `after?`, `limit?` | 200, a page of attachments |
| `GET /shares/{token}/attachments/{attachmentId}` | query `scheme?`, `language?`, `download?`, `width?`; the `Range`, `If-None-Match` and `If-Range` headers | 200 or 206, the bytes, answering any origin; 304 where the cache holds them |
| `GET /shares/{token}/references` | query `after?`, `limit?` | 200, a page of references |
| `GET /shares/{token}/references/{referenceId}` | | 200, the reference, its preview read |
| `GET /shares/{token}/references/{referenceId}/image` | | 200, the page's preview picture |
| `GET /shares/{token}/events` | query `after?`; the `Last-Event-ID` header | 200, the document's changes as server-sent events (「Events」) |
| `GET /shares/{token}/pass` | query `password` | 200, a pass to the link's document |

- **A page a share read sends** has its sounds play from the share route of their attachments
  (docs/artifact.md, 「An HTML page」).
- **Every read and every making sweeps away the links whose time has passed,** each a `share.deleted`.
- **`POST /shares`** refuses an `expiresAt` not in the future `bad-request`, and a document that does not
  stand `not-found`. A `password` guards the link it makes; the live link that already stands keeps the password
  it has, or none.
- **A password is 4 to 128 characters;** any other is `bad-request`. The service keeps its hash alone, and no
  route answers it.
- **`PUT /shares/{token}/password`** sets or changes the link's password, and `null` takes it off. It is held as
  `DELETE /shares/{token}` is: a reader who reads the document alone is refused `forbidden`.
- **A share read answers for a live token alone,** and only with what that link's document holds: an
  attachment or a reference of another document is `not-found`. `GET /shares/{token}` and the share reads
  are the whole of what the link opens.
- **A link that has ended leaves a note of what it opened** (docs/artifact.md, 「Share links」): its token and
  that token alone answers 410 `gone`, with the sentence naming the document's title and its number, where the
  link ended by its time, by `DELETE /shares/{token}` or by its document being let go of. `GET
  /shares/{token}` and every share read of that token answer so, and no live link stands there any more.
- **A token that never named a link is `not-found`,** with the plain sentence saying so.
- **A link with a password opens nothing on its token but `GET /shares/{token}`, its head and its pass.**
  Every other share read and the event stream asked with that token answer 403 `password-required`.
- **A pass opens what the link opens.** `GET /shares/{token}/pass` takes the password in the query `password`
  and answers 200 `{pass, expiresAt}`, kept by no cache. The pass stands in the token's place in every share
  read and the event stream, and every address the service writes for that document, the attachments a body
  draws among them, carries it. It lasts twelve hours and holds while the link is live and keeps the password it
  was given for: a password changed or taken off, or a link ended, leaves it `password-required`, and a link
  ended leaves its token `gone` as before. A link with no password answers the pass `bad-request`.
- **Wrong passwords hold the link.** A password that is not the link's is 403 `wrong-password`. After five in a
  row, every try, the right password among them, is 429 `too-many-attempts` with `Retry-After` until the wait
  has passed: thirty seconds, doubled with each further wrong password, to fifteen minutes at most. The right
  password clears the count. The count is kept in memory, for each link.
- **A reader with no token of the service's** opens a link through whoever serves the service to a
  browser: it reads the link, then the document and everything of it through the share reads, each carrying
  the token.

The **share head** answers what a live link reads as before it is opened, the preview a chat app or a browser
draws its card from, as data a console writes into the head of the page it serves at the link's address
(bmo-ui's `docs/console-bundles.md`, 「Share pages」; docs/artifact.md, 「Where a person reads it」):

| Route | Takes | Answers |
|---|---|---|
| `GET /shares/{token}/head` | query `language?` | 200, the head |

| Field | Holds |
|---|---|
| `title` | the document's title, as the page shows it |
| `description` | the document's description led by its kind's word where the page names the kind over the title, joined in the pack's sentence; absent where the document has none |
| `image` | `/shares/{token}/picture` with the link's token, the share read of the cover picture; absent where the document keeps none |
| `url` | the link's address, as `GET /shares/{token}` answers it |
| `locale` | the pack's `artifact.preview.locale` |
| `siteName` | the pack's `artifact.preview.site_name` |
| `type` | `article` |
| `kind` | the pack's word for the document's kind, as written where the pack has none; absent for a kind the page draws whole with no title over it |

- **The words are the console bundle's pack,** read through the console face: each word in the language
  `language` names, a locale of the bundle's words, and in English where none is named or the words hold that
  word in none of it.
- **It is held to the token** as a share read is: a token that never named a link is `not-found`, one whose
  link has ended `gone`, and where no console face stands it is `not-found`.
- **A link with a password answers a bare head:** `title` is the pack's `artifact.preview.protected_title`, with
  no `description`, `image` or `kind`, and `url`, `locale`, `siteName` and `type` as for any link.

### Readings

A reading token opens one document's attachments to the page the console's own reader opens, for twelve
hours, and the player's script goes out on its own (docs/artifact.md, 「Readings」). Both are share reads: a
console relays them with no session, as a sandboxed page asks for them with none.

| Route | Takes | Answers |
|---|---|---|
| `GET /readings/{token}/attachments/{attachmentId}` | query `scheme?`, `language?`, `download?`, `width?`; the `Range`, `If-None-Match` and `If-Range` headers | 200 or 206, the bytes, answering any origin; 304 where the cache holds them |
| `GET /player/{token}` | | 200, the player's script, the token being its file's name |

- **A reading token whose signature does not hold, or whose time has passed,** is `not-found`, and so is an
  attachment of another document, and one the account service does not hold as a link on the document
  (docs/artifact.md, 「Links」).
- **The player's file name** is `bmo-audio-player`, the first sixteen hexadecimal digits of the SHA-256 of
  its bytes and `.js`; it goes out as `text/javascript`, kept a year. Any other name, or a player folder with
  no script, is `not-found`.
- **The player's words** are the bundle's pack's `artifact.player` words of each locale, which the build writes
  beside the script in the player folder the settings name, where the console face does not answer them.

## Member shares

A member share opens one document to read to one member of the owner's company: the account the console's
people directory names by its key (bmo-ui's `docs/console-bundles.md`, 「How a bundle mounts」, the people
directory). A document is shared with each account at most once.

| Field | Holds |
|---|---|
| `id`, `documentId` | the member share and its document |
| `user` | the member's account key, as the console writes `Owner-Key` |
| `permission` | `read` |
| `sharedAt` | when it was shared, in epoch milliseconds |

| Route | Takes | Answers |
|---|---|---|
| `GET /documents/{documentId}/members` | query `after?`, `limit?` | 200, a page of member shares, in the order they were shared |
| `POST /documents/{documentId}/members` | `users`, `permission` | 200, a page of the member shares of those users, made now or already standing |
| `PATCH /documents/{documentId}/members/{user}` | `permission` | 200, the member share |
| `DELETE /documents/{documentId}/members/{user}` | | 204 |

- **Whoever edits the document shares it,** as the account service's relations answer (「Readers」). A reader that
  reads it alone is refused 403 `forbidden` on
  each route here, and one that does not read it at all is answered `not-found`.
- **A document that does not stand is `not-found`** on every route here.
- **`GET /documents/{documentId}/members`** pages by `after`, the `id` of the last member read, and `limit`, 30
  where none is given and 200 at most.
- **`POST /documents/{documentId}/members`** shares the document with every key in `users`, 1 to 200 keys of 1
  to 200 characters each, refused `bad-request` otherwise. A key already a member keeps its share as it stands.
  For a document with an owner, each key is asked of the account service (`GET /users/{user}/unit`) before
  anything is stored, and the owner's company as 「Unit shares」 reads it: a user whose company is not the owner's, or whom the account service does not know, is
  refused 422 `other-company`; an owner the account service knows in no company 409 `conflict`; and the account
  service failing, or none named, 502 `upstream-failed`.
- **`permission` is `read`.** The document screens write nothing, so a share opens reading alone: `edit` is
  refused 422 `read-only` before anything is stored, on `POST` and `PATCH` alike.
- **`PATCH /documents/{documentId}/members/{user}`** sets the permission; a key that is no member is
  `not-found`.
- **`DELETE /documents/{documentId}/members/{user}`** takes the member off, and their reading stops at once; a
  key that is no member is `not-found`.
- **A member share goes with its document,** and with the scope that held it. No event is raised for one.

## Unit shares

A unit share opens one document to read to everyone standing in one organisation unit of the owner's company or in
any unit under it (docs/artifact.md, 「Unit shares」). The unit is named by its number, as the account service
numbers its units (bmo-web's `docs/boundary.md`, 「Organisation units」); a company is the unit at the top of its
tree. A document is shared with each unit at most once.

| Field | Holds |
|---|---|
| `id`, `documentId` | the unit share and its document |
| `unit` | the unit's number |
| `sharedAt` | when it was shared, in epoch milliseconds |

The units a document may be shared with are its owner's company's tree, read from the account service when asked:

| Field | Holds |
|---|---|
| `company` | the company's number, the unit at the top of the tree |
| `units` | every unit of the company, the company first and each unit after its parent, its siblings in the account service's order: each `id`, `name`, `parent`, null for the company, and `picture?`, the path of its picture under the document carrying `v`, absent where it keeps none |

| Route | Takes | Answers |
|---|---|---|
| `GET /documents/{documentId}/company-units` | | 200, the units of the owner's company |
| `GET /documents/{documentId}/company-units/{unit}/picture` | query `v?` | 200, the unit's picture |
| `GET /documents/{documentId}/units` | query `after?`, `limit?` | 200, a page of unit shares, in the order they were shared |
| `POST /documents/{documentId}/units` | `units` | 200, a page of the unit shares of those units, made now or already standing |
| `DELETE /documents/{documentId}/units/{unit}` | | 204 |

- **Who shares, and reads the units to share with,** is as for member shares (「Member shares」): the document's
  editor; 403 `forbidden` for a reader that reads it alone,
  `not-found` for one that does not read it, and for a document that does not stand.
- **The owner's company** is the company of the account that owns the document, read through `GET
  /users/{user}/unit`, or of the unit that owns it, read through `GET /units/{unit}`.
- **`GET /documents/{documentId}/company-units`** reads the owner's company, then the company and each unit under it through `GET /units/{unit}`, one read a unit, and keeps none of it: a unit made
  or moved counts from the next ask. A document with no owner, or whose owner the account service knows in no
  company, is refused 409 `conflict`, and the account service failing, or none named, 502 `upstream-failed`.
- **`GET /documents/{documentId}/company-units/{unit}/picture`** checks the unit as a share does, then answers the
  unit's picture read through `GET /units/{unit}/picture`, typed by its own bytes: a unit keeping none is
  `not-found`, and bytes that are no PNG, JPEG, GIF or WebP 502 `upstream-failed`. `v`, the moment the account
  service's address of the picture carries and the tree hands on, changes as the picture does, so a picture asked
  with it is kept by the browser for good, and one asked without it is asked again each time.
- **`GET /documents/{documentId}/units`** pages by `after`, the `id` of the last unit share read, and `limit`, 30
  where none is given and 200 at most.
- **`POST /documents/{documentId}/units`** shares the document with every unit in `units`, 1 to 200 numbers,
  refused `bad-request` otherwise. Before anything is stored, the owner's company is read and each unit through `GET
  /units/{unit}`: a unit that does not stand is `not-found`, a unit
  of another company 422 `other-company`, and the account service failing, or none named, 502 `upstream-failed`.
  A document with no owner, or whose owner the account service knows in no company, is refused 409 `conflict`,
  since it belongs to no company. A unit already sharing it keeps its share as it stands.
- **`DELETE /documents/{documentId}/units/{unit}`** takes the unit off, and every reader who read the document only
  through it stops reading at once; a unit it is not shared with is `not-found`.
- **A unit share goes with its document,** and with the scope that held it. No event is raised for one.

## Linked documents

The service is attached to the account service as bmo-app-sdk's `docs/attach.md`, "What attaches", states:
as it serves, under its own key and after its relations are declared, it states its attachment, the one kind
`artifact`, which asks for a tab. Others link a document through the three reads under `/links`, and bmo-project
through the same three under `/project-source` (bmo-project's `docs/api.md`, 「The source contract」). Each read is
for the account reader the call names in `Owner-Key` (「Readers」), over the documents that reader reaches and
nothing else; a call naming no account, a unit reader among them, is refused. A document's reference is its
number as text.

A unit's key reaches `/links` by `viewer` on `artifact/link-read:root` alone, which `relations.toml` gives
`service:*`: the key is not asked whether it may act for the reader, and it opens no other route.

| Route | Takes | Answers |
|---|---|---|
| `GET /links/find` | query `kind?`, `q?`, `limit?` | 200, `items`: the reader's documents saying `q` as `GET /documents` matches it, newest first, each `ref`, `title` and `summary` (its description); at most 50, 20 where no limit is given |
| `POST /links/resolve` | `refs` | 200, `items`: each `ref` with `state` `ok`, `title`, `icon`, `summary`, `changedAt` and `path`, the console path that opens it; or `refused` for a document the reader does not reach, which answers as one that does not stand |
| `GET /links/read` | query `ref` | 200, `text` and `truncated`: the document's title and words as plain text, a page's read out of its HTML, at most 100,000 characters; 404 `not-found` for a document the reader does not reach |

## Removing an account or a unit

Deleting an account or an organisation unit for good takes what the service keeps of it (docs/artifact.md,
「Owners」). These routes are for a reader the account service answers holds `admin` on `platform:root`, on either
token (「Readers」); `Owner-Role` decides nothing here. Any other reader is refused 403 `forbidden`, a call naming no
owner among them, and one the account service fails 502 `upstream-failed`. An account
and a unit are their ids as the account service names them, positive whole numbers; any other is refused 400
`bad-request`.

| Route | Does |
|---|---|
| `GET /accounts/{account}/removal` | `counts`: what the removal below would take now, changing nothing |
| `DELETE /accounts/{account}` | `removed`: what it took |
| `GET /org-units/{unit}/removal` | `counts`; a `company` query is taken and not read |
| `DELETE /org-units/{unit}` | `removed` |

- **An account's removal** lets go of every document it owns, each as `DELETE /documents/{documentId}` lets go of
  one, with its files at its place, its attachments, its references and its share link, each publishing what that
  route publishes; takes the account off every document shared with it (「Member shares」); and forgets the imports it
  asked for and its reads. Its kinds are `documents`, `member-shares`, `imports` and `reads`.
- **A unit's removal** lets go of every document the unit owns, as an account's removal lets go of the account's;
  takes the unit off every document shared with it (「Unit shares」), the documents other owners own staying with
  them; and forgets the imports it asked for and its reads. Its kinds are `documents`, `unit-shares`, `imports` and
  `reads`.
- **Every kind is always answered,** zero where nothing stands, and a second removal takes nothing, so a removal
  broken half-way is finished by calling again. A document with no owner is never an account's or a unit's.

## Publications

A publication files a document and opens a link with no end to it in one call: what a document is handed to
somebody as, the address they keep rather than a copy they were sent.

| Field | Holds |
|---|---|
| `document` | the document filed, as `POST /documents` answers it |
| `share` | the link that opens it, its `expiresAt` null |

| Route | Takes | Answers |
|---|---|---|
| `POST /publications` | `kind`, `title`, `body?`, `html?`, `scope?`, `actorName`, `labels`, `description?` | 201, the document and its link |

- **The document is filed as `POST /documents` files one,** taking the same body, its owner the account the call
  names in `Owner-Key` or the unit it names in `Owner-Unit`, and refusing the same ways, a call naming neither
  among them.
- **The link has no end** and names the document rather than a body: a rewrite of that document keeps the
  link, and the link serves the newest body whenever it is opened (docs/artifact.md, 「Share links」).
- **The link is a share link like any other** once made: `GET /shares`, the share reads and `DELETE
  /shares/{token}` answer it, and its token answers what stood once it has ended.
- **The console does not publish.** Its token and its key do not reach the route, since no screen files a
  document.
- **Each half is told:** a `document.created` for the document and a `share.created` for the link.

## Imports

An import brings a page in whole as a document of kind `import` (docs/artifact.md, 「A page imported
whole」).

| Field | Holds |
|---|---|
| `id` | the import's number |
| `url` | the address asked for |
| `state` | `fetching`, `filed` or `failed` |
| `documentId` | the document it filed, null until it is `filed` |
| `error` | why it failed, null otherwise |
| `createdAt` | when it was asked for |

| Route | Takes | Answers |
|---|---|---|
| `POST /imports` | `url`, `title?`, `scope?`, `actorName` | 201, the import, `fetching` |
| `GET /imports/{importId}` | | 200, the import |

- **The page is read after the answer,** and the import moves to `filed` or `failed` once it is, each an
  `import.changed`. The document it files carries the import's `scope` and `actorName`, the `title`
  given, else the page's own, and as its owner the account the asking call named in `Owner-Key`, or the unit it
  named in `Owner-Unit`. A call naming neither is refused 403 `forbidden`, and nothing is asked.
- **`POST /imports`** refuses an address that is not http or https `bad-request`. A page that cannot be read
  is no refusal of the route: the import is `failed`, its error the page reader's sentence.
- **An import still `fetching` when the service stops** is `failed` when it starts again, its error saying
  the service stopped before the page was read.

## Storage places

Where a document's files are kept is chosen by the delegation chain's `artifact.storage` (docs/artifact.md,
「Places」 and 「The setting」). These routes are the place kinds a screen offers and the one way that setting's
value is written.

| Route | Takes | Answers |
|---|---|---|
| `GET /storage-places` | | 200, `places`: every kind of place, in the catalogue's order, each `name`, `description` and `fields`, each field `key`, `shape` (`text` or `number`) and `required` |
| `PUT /storage/{link}` | `Owner-Key`; `value`, an object naming its kind in `place` and its settings beside it, or null to follow the link above | 200, the link's entry as the account service answers it: `kind`, `link`, `value?`, `delegation`, `rules`, `setBy?`, `setAt?`, `lockedBy?`, `writable` |

- **Both are a screen's call** the console's token reaches, as the service's token does: bmo-web's organisation
  screen calls them for the person signed in.
- **A link** is the chain's: `platform` or `unit:<id>`.
- **The value is judged by the kind it names** and written as the kind answers it, fields trimmed. A value naming
  no kind, a field the kind does not take, a field missing or out of its shape, is refused 400 `bad-request` with
  the sentence naming it, and nothing is written.
- **It is written in the name of the account `Owner-Key` names,** as the unit that declared the setting, so the
  account service judges who writes the link and whether a lock above withholds it: its refusal is answered with
  its own status and code (「Codes」). A call naming no account, a unit reader among them, is refused 403
  `forbidden`, and one where the
  settings name no account service 502 `upstream-failed`.
- **The delegation is not written here:** whether the links below may change the setting is written on the
  account service's chain routes, as any kind's is.

## Scopes

| Route | Takes | Answers |
|---|---|---|
| `GET /scopes/{scope}` | | 200, what the service holds under the scope |
| `DELETE /scopes/{scope}` | query `dryRun?` | 200, what was let go of, or with `dryRun=true` what would be |

- **Only a reader holding `admin` on `platform:root`** reaches a scope (「Readers」): every other reader, a call
  naming no owner among them, is refused 403 `forbidden`.
- **The answer** is `scope`, `counts` (`documents`, `attachments`, `shares` and `imports` held under it)
  and `state`: null for a read, `released` once let go of, `preview` for a dry run. A scope holding
  nothing is `not-found`.
- **Letting go** removes every document held under the scope with its files, attachments, references, member
  and unit shares and share links, each as `DELETE /documents/{documentId}` lets go of one, and every import asked under it.
  Each document removed is a `document.deleted` and each link a `share.deleted`.

## Events

| Kind | When | `data` |
|---|---|---|
| `document.created` | a document filed, by a caller or an import | the document |
| `document.changed` | a document rewritten | the document |
| `document.deleted` | a document let go of, alone or with its scope | `id` |
| `attachment.created` | a file attached | the attachment |
| `attachment.replaced` | a kept file replaced under its number | the attachment |
| `attachment.deleted` | a kept file removed | the attachment as it stood |
| `share.created` | a link made | the link |
| `share.deleted` | a link taken away, swept or let go of | `token` |
| `import.created` | an import asked for | the import |
| `import.changed` | an import filed or failed | the import |

- **Only a reader holding `admin` on `platform:root`** reads the events, which carry every document filed or
  changed (「Readers」): every other reader, a call naming no owner among them, is refused 403 `forbidden`.
- **`GET /documents/{documentId}/events`** is one document's stream, open to every reader of that document and
  404 `not-found` to anyone else: the events of its own kinds that name it, `document.*` by `id` and
  `attachment.*` by `documentId`, in the same frames. A `document.created` or `document.changed` carries the
  document as the reader reads it at that moment. Opened with no cursor it starts at what comes next; it
  resumes as `GET /events` does, and ends after `document.deleted`, or once the reader no longer reads the
  document. The console's document screen follows it.
- **`GET /shares/{token}/events`** is the same stream of the document a live link opens, for whoever holds the
  link, its documents as the share reads answer them. It ends as well once the link ends, and a link that has ended
  answers it as every share read does. A share page follows it.
- **`GET /events`** is the stream, as server-sent events, each `event` its kind, `id` its number and `data`
  `{"id", "kind", "at", "data"}`; asked with `Accept: application/json` it answers a page of the same
  events, oldest first.
- **It narrows** by `kinds`, a comma-separated list, and by `scope`, to the events of members held under
  it; it resumes after `Last-Event-ID` or `after`, and pages by `limit`, 100 where none is given and 1000
  at most.
- **The service keeps a week of events.** A resume from before the window is refused 410 `gone`, and the
  reader reads the collections again.
- **A comment line every fifteen seconds** keeps the stream open, and an event reaches a reader within a
  second of being kept.
- **The stream ends when the service is stopped,** and the reader resumes after its last event once the
  service answers again.

## Health

- **`GET /health`** answers 200 with `ready`, `reason` (null when ready) and `version`. It is not ready
  while the database does not answer, and the reason says so.

## The command

`bmo-artifact` is the service's binary: the service, its command and its harness plugin alike. The crate's
other executable, `artifact-tool`, is the tool a tool host places (「The tool a tool host places」), which no
person runs.

- **`bmo-artifact serve`** answers the routes.
- **`bmo-artifact migrate`** brings the database the settings name up to the schema and prints how many
  migrations it ran; the deployment and the testbed's template run it.
- **`bmo-artifact health`** asks the service the settings name, waits for the answer however long it takes,
  and ends 0 where it answers ready; a refused or broken connection ends it 1.
- **`bmo-artifact openapi`** prints the OpenAPI document the code generates.
- **`bmo-artifact console-reach`** prints, as one JSON object on one line, how the testbed's console probe
  reaches the service the settings name: `address`, the address its routes answer at, with an unspecified
  listen address read as the loopback one; `consoleToken`, the console's token; and `token`, the service's.
- **`bmo-artifact office-engine [--dry-run]`** runs the office engine the settings' `office` table names in its
  container in place of itself, on the host's network, answering on the loopback address under the path of
  `office.address`, calling back `office.callback` and `office.hosts`, until it is stopped; `--dry-run` prints
  the docker command and runs nothing (「Office files」). Settings naming neither an engine nor an address run
  none: it says so and ends with success, so its unit stands stopped until they are set.
- **`bmo-artifact mcp [--address <url>]`** serves the harness tools (「The harness plugin」).
- **`bmo-artifact html-read <file> [--pictures <dir>] [--stem <name>] [--from <line>]`** reads an HTML file
  for its words in order, cut at the answer ceiling (docs/artifact.md, 「An HTML page」). The page it names and
  the folder `--pictures` writes into are opened beneath the caller's own ground, the rule 「The artifact verb」
  states, before anything is read or written.
- **`bmo-artifact artifact doc`** files or rewrites a document from a shell (「The artifact verb」).
- **`bmo-artifact nouns`** prints the nouns `bmo` dispatches to this command, one a line: `artifact doc` and
  `html-read`, then each former spelling of a noun, after a tab, with the mark `former`. It reads no settings,
  so it answers wherever the caller stands.
- **A former spelling** is words a verb was run by before and still runs by while its callers move to its noun.
  `bmo` dispatches it as it does the noun, and leaves it out of its help, as the mark `former` asks of it
  (bmo-cli's docs/api.md, 「The nouns a unit declares」); this command's own help leaves it out too.
  None of this command's nouns stands under a former spelling.
- **The nouns' words:** `html-read` is `bmo-artifact html-read <file> [--pictures <dir>] [--stem <name>]
  [--from <line>]`. It calls no route: it reads the page where it stands, beneath the caller's own ground as
  「The artifact verb」 states, and the `--pictures` folder is made only where that ground reaches. `artifact doc`
  is below.
- **The settings a command stands on** are the ones in the directory it was started in, where `settings.toml`
  stands there; from any other directory, the deployed release's own, above the binary's `bin/`. A path a
  setting names that is relative is read from the directory those settings stand in, wherever the process
  was started.
- **How a command ends:** 0 on success; a refusal on standard error and 1 otherwise.

## The artifact verb

`bmo artifact doc --title <words> (--body <file> | --html <file>) [--file <path>]... [--replace <id> [--remove <name>]...] [--password-file <path> | --no-password] [--chat <room>] [--by <name>]`
files a document from a shell and prints its number and the permanent link to hand to a reader, a line each,
then a line for each file it attached, replaced or removed, naming the attachment's number and its name, with
`replaced` or `removed` after it for those.

| Option | What it does |
|---|---|
| `--title <words>` | Its title; required |
| `--body <file>` | Its words, as markdown: a `record` |
| `--html <file>` | An HTML page as it stands: a `page`; exactly one of `--body` and `--html` is named |
| `--file <path>` | A file attached to the document filed or rewritten, under its own name, the last part of its path; named again for each file |
| `--replace <id>` | Rewrites that document under its number, which keeps its link and its attachments, in place of filing a new one; a `--file` under a name it keeps replaces that file |
| `--remove <name>` | With `--replace`, removes the file the document keeps under that name; named again for each file |
| `--password-file <path>` | Guards the document's link with the password the file's first line holds, its line end left off |
| `--no-password` | Takes the password off the document's link; not named with `--password-file` |
| `--chat <room>` | The room it is held under as its `scope`; it is the owner's own where left out |
| `--by <name>` | Who files it: the supervisor of the turn the call runs in where left out, then `USER`; where none of the three names one, the verb refuses |

- **It acts for the owner its environment names:** the account `BMO_OWNER_ACCOUNT` holds, named in `Owner-Key` on
  every call, else the unit `BMO_OWNER_UNIT` holds, named in `Owner-Unit`; a variable unset or empty names nothing,
  and the account is taken where both are set. So a document a supervisor of an account files is its user's, one a
  supervisor filed under a unit files is that unit's, and a rewrite reaches only what that owner owns (「Readers」).
  Where neither names an owner, the call names none: it reads only what a live share link opens, and the service
  refuses the filing 403 `forbidden`, which the verb says on standard error, the sentence saying the call names no
  owner. No option names the owner.
- **Every file the verb names on this machine is opened beneath the caller's own ground** (bmo-receiver's
  `docs/room-files.md`, 「Tools that take a path」, and the base library's one opening): where the environment
  names an account, the folders the receiver answers as that account's own — its isolation home, the work folder
  of each agent it owns, and the kept files, the pictures and the outbox of every room it stands in — and the
  whole machine where the call names no owner, files under an organisation unit, carries the job runner's
  `BMO_TASK_LOCKED`, or acts for an account the receiver answers keeps the machine. A path beyond that ground is refused with
  `path-outside: the path is not one of the caller's own`, which says nothing of whether the file stands: a file
  of another account's, one of the owner's, one that is nowhere, and one led out of the caller's own folder by a
  link or by `..` are answered alike. Where no unit can answer which folders are the account's own, the call is
  refused `ground-unknown` and nothing is read or filed. The folders are never taken from the call, and the
  receiver is asked once a call, before any file is opened. Where no receiver is named anywhere the call reads,
  the service itself answers whether the account holds `admin` on `platform:root` (`GET /ground`, 「The ground」),
  and such an account keeps the whole machine; any other account is refused `ground-unknown`.

- **The turn a call runs in is read where the program records it, at each call.** Where the environment names an
  agent's place, `BMO_AGENT_PLACE`, the turn is the one that place's `run.json` records: the supervisor in its
  `env.BMO_RUN_AGENT` and the job runner's marker in its `env.BMO_TASK_LOCKED`. A turn a person typed by hand, and a
  place whose record does not read, are no turn. Where no place is named, the process's own `BMO_RUN_AGENT` and
  `BMO_TASK_LOCKED` are the turn. A turn that has ended is still the turn the program stands in: a call a background
  fork makes after it is made in it.

- **A new document goes through `POST /publications`,** a rewrite through `PATCH /documents/{documentId}` and
  `POST /shares`, which answers the live link that stands.
- **A password is set once the link is read,** filed or rewritten alike, through `PUT /shares/{token}/password`. It is
  read from a file alone, so it stands in no command line.
- **Each file is attached through `POST /documents/{documentId}/attachments`** once the document is filed
  or rewritten, in the order the files are named, its type the one the service reads from its first bytes and
  its name (docs/artifact.md, 「Attachments」). A body draws or links a file so attached by that name.
- **With `--replace`, a file under a name the document keeps replaces that file** through `PUT
  /documents/{documentId}/attachments/{attachmentId}`, which keeps its number, its name and the body that draws
  it; the names and numbers are read through `GET /documents/{documentId}/attachments`. Each `--remove` goes
  through `DELETE /documents/{documentId}/attachments/{attachmentId}` after the files are attached.
- **A file is refused before anything is filed** where it cannot be read, where it weighs over the ceiling of
  one file, or where two files share a name; a `--remove` naming no file the document keeps, or a file also
  handed, is refused alike.
- **A file the body leaves out is refused, and nothing is filed.** A document's files stand in its body
  (docs/artifact.md, 「Attachments」), so every picture handed with a markdown body is one the body draws by its
  name, as a markdown picture whose target is that name or as a `figure` block's image, and every other file
  is one it links, or draws, by its name. The refusal names each file left out and the forms that stand one in
  the body. A page carries what it shows inside itself, so a file handed with `--html` is held to nothing here.
- **It speaks no narration.** A narration is a sound a client attaches (`POST /documents/{documentId}/attachments`)
  and puts anew in place of the one it keeps (`PUT /documents/{documentId}/attachments/{attachmentId}`).

## The client

`bmo_artifact::client` is the service's own Rust client: one method for each route its callers call,
sending and reading the types of `bmo_artifact::wire`, which the routes answer with and the OpenAPI document is
generated from.
A refusal comes back as the route's status with its `code` and `error`. A call waits for its answer however
long the service takes, and ends only with the answer or a refused or broken connection. The command and the
MCP server reach the service through it. The console bundle reads the TypeScript types generated from `docs/openapi.json`.

## The harness plugin

The plugin is `bmo-artifact`: the MCP server `bmo-artifact mcp` starts and the skill
`skills/bmo-artifact/SKILL.md`, which says how the tools are used: filing a document for a person and handing over
its link, the pictures and files its body draws and links, labels, rewriting a topic already filed, the
plain-writing habits a document avoids, each tool's required arguments, and the refusals with what to do next. When to reach for the
service is not the skill's. The server reaches the service at `--address`, or at the settings' `server.listen`
where none is given, with the settings' token. Each tool is one call of the client, answered as structured
content; a refusal is a tool result marked `isError` whose text is the route's status, `code` and `error`. A
tool's input schema states what a caller may send, an argument the tool reads with a default left optional, and
its output schema what the service answers. A harness publishes what it wrote with `artifact_publish`, which hands
it back the document's number and the link to hand to a reader; finds earlier documents with `artifact_search`;
and opens a link on a document already filed with `artifact_share`.

**The server acts for the owner the environment it is started in names,** as the artifact verb does (「The artifact
verb」): the account `BMO_OWNER_ACCOUNT` holds in `Owner-Key`, else the unit `BMO_OWNER_UNIT` holds in `Owner-Unit`.
A supervisor of an account files its user's documents and finds and reads only what its user reads, and a
supervisor filed under a unit files and reads as that unit. Where neither names an owner, it names none and reads
only what a live share link opens; a tool that files or changes is refused 403 `forbidden`, the tool result saying
the call names no owner. No tool's input names the owner.

**`artifact_attach` refuses a file the document's body leaves out,** as the artifact verb does (「The artifact
verb」): before it attaches a file to a markdown document it reads the body as filed, and a picture the body
does not draw, or another file it neither links nor draws by that name, is refused `bad-request` with the forms
that stand it there, and nothing is attached. So the body is filed, or rewritten, naming its files first, and
the files attached after. A page's files and a file attached with the role `head` are attached as handed.

| Tool | Calls | Input | Output |
|---|---|---|---|
| `artifact_documents` | `GET /documents` | the route's query | a page of documents |
| `artifact_file` | `POST /documents` | `body`, the document's input | the document |
| `artifact_publish` | `POST /publications` | `title`, `description?`, `body` or `path`, `kind?`, `scope?`, `actorName` | the document and its permanent link |
| `artifact_document` | `GET /documents/{documentId}` | `documentId` | the document |
| `artifact_rewrite` | `PATCH /documents/{documentId}` | `documentId` and the route's body | the document |
| `artifact_edit` | `POST /documents/{documentId}/edits` | `documentId` and the route's body | the document |
| `artifact_content` | `GET /documents/{documentId}/content` | `documentId` | `content`, the file in base64, and `mediaType` |
| `artifact_attach` | `POST /documents/{documentId}/attachments` | `documentId` and the route's body | the attachment |
| `artifact_attachments` | `GET /documents/{documentId}/attachments` | `documentId` and the route's query | a page of attachments |
| `artifact_replace_attachment` | `PUT /documents/{documentId}/attachments/{attachmentId}` | `documentId`, `attachmentId` and the route's body | the attachment |
| `artifact_remove_attachment` | `DELETE /documents/{documentId}/attachments/{attachmentId}` | `documentId`, `attachmentId` | an empty object |
| `artifact_office_edit` | `POST /documents/{documentId}/attachments/{attachmentId}/office/edits` | `documentId`, `attachmentId` and the route's body | the changes done and the attachment |
| `artifact_shares` | `GET /shares` | the route's query | a page of links |
| `artifact_share` | `POST /shares` | the route's body | the link |
| `artifact_unshare` | `DELETE /shares/{token}` | `token` | an empty object |
| `artifact_share_password` | `PUT /shares/{token}/password` | `token`, `password` | the link |
| `artifact_import` | `POST /imports` | the route's body | the import |
| `artifact_search` | `GET /documents` | `q`, `kind?`, `scope?` | a page of documents |

- **`artifact_publish`'s `kind`, where absent, is `record`.**
- **`artifact_publish`'s words come as `body`, or as the `path` of a file on the machine the harness runs
  on,** read whole and refused over the size one call may carry. Its link is absolute to the share address the
  settings name, so the harness hands the reader what the service answered and adds nothing to it.

- **That file is opened beneath the caller's own ground**, the rule 「The artifact verb」 states. The plugin runs
  where a supervisor's program runs and reads a file of that machine for it, so a call acting for an account
  reaches the folders the receiver answers as that account's own and nothing else, and the whole machine is
  reached by an account the receiver answers keeps the machine, a run the job runner holds and a call acting for no
  owner. The server outlives the turns of its supervisor, so it reads the turn at each call, as 「The artifact verb」
  states, and the supervisor's own call is judged for the turn it is made in.
  Beyond that ground the call is a failed tool result saying `path-outside: the path is not one of the caller's
  own`; where no unit can answer which folders are the account's own it says `ground-unknown` and names `body` as
  the argument the words go in. Where no receiver is named anywhere the call reads, the service answers whether
  the account holds `admin` on `platform:root` (`GET /ground`, 「The ground」), and such an account keeps the whole
  machine. Nothing is opened before that answer has been read.

## The tool a tool host places

The same harness tools are a placed tool of the tool host, bmo-pocket (bmo-pocket's `docs/authoring.md` and
`docs/mcp-host.md`, 「Placed tools」), so a program whose machine holds neither the service's address nor its token,
a supervisor's program on a person's PC or on an isolation node among them, reaches them through the tool host it
is handed. Its folder is `tools/artifact/`; its executable is `artifact-tool`.

- **One tool, `artifact`, of protocol 1 and mode `call`:** the host starts one process a call at home, in the
  placed folder, hands it the call and the session record on standard input, and reads one tool result off its
  standard output.
- **Its entries stand in the namespace `artifact`,** one for each harness tool and named as it is, from
  `artifact_attach` to `artifact_unshare` (「The harness plugin」), so a program calls the same name through the
  tool host as through the MCP server. Each takes the tool's input and answers its output, the schema files beside
  the manifest being what the tool generates, states the tool's description, and names its manual, the file
  `<entry>.md` beside the manifest: how it is called, its arguments, its answer and each refusal with what to do
  next. Those that call a `GET` route — `artifact_documents`, `artifact_search`, `artifact_document`,
  `artifact_content`, `artifact_attachments` and `artifact_shares` — are marked read-only; `artifact_unshare` and
  `artifact_remove_attachment` are marked destructive and `artifact_import` as reaching outside the machine.
- **Each entry asks the capability `documents.file`,** so a session is shown them only where its issuer grants it.
- **Each call acts for the record's owner:** its `ownerAccount`, named in `Owner-Key` as the MCP server names
  `BMO_OWNER_ACCOUNT`, else the unit its `labels.unit` names, a positive whole number written as a number or as its
  decimal digits, named in `Owner-Unit` as the MCP server names `BMO_OWNER_UNIT`. So the documents it files are that
  owner's and it finds and reads only what that owner reads (「Readers」). A record naming neither, or naming them
  empty, is refused with a failed tool result saying the session acts for no account and no unit: the hosted tools
  never call naming no owner.
- **No file of the caller's machine is read.** The tool runs at home, so an argument naming a file on the machine
  the caller stands on — `artifact_publish`'s `path` — is refused with a failed tool result saying so and naming
  the argument the words go as instead, `body`; the entry's manual says the same. A file
  attached goes as its bytes in base64, as `artifact_attach` takes it.
- **The service's address and token are the deployment's own settings, read at home by each call,** never handed
  in the record, a variable or a log: the defaults from the `settings.toml` the deployment places beside the
  executable, the deployment's local settings at `env/artifact.toml` under the data root laid over them, and the
  call's environment over both (「Settings」). The data root is `BMO_DATA_DIR`, which the session's record hands
  every call. A call handed no data root, or whose settings do not read, is a failed tool result after `ERROR: `,
  naming the files and nothing of their values.
- **Each call is made under the agency's key,** `env/identity/agency.token` of the data root, to the service and to
  the receiver that answers a ground, and once more under the settings' token where the key is refused 401 or 403.
  Where no key file stands the settings' token alone is presented; an empty or unreadable one fails the call. The
  command's `mcp`, `artifact doc` and `html-read` do the same where the environment names the owner they act for.
- **A failed call is a failed tool result** whose text is the route's status, `code` and `error`, or the sentence
  saying why nothing answered, as the MCP server's refusals are.
- **The deployment places and registers it** before it flips the release: the executable, the release's
  `settings.toml`, the manifest, the schema files and the manuals laid into one folder and put with
  `bmo pocket put --placed --service bmo-artifact --allow documents.file` (bmo-pocket's `docs/registry.md`,
  「Put」), served from the tool host's next call.

## The console

The document screens are a console bundle by bmo-ui's console plugin contract (bmo-ui's
`docs/console-bundles.md`), the one statement of what a bundle, its manifest and its guard are. The service
serves its console face through bmo-chat's `bmo-console-face` (bmo-chat's `docs/console-face.md`), which
answers the manifest, the bundle's files and their guard, and lays the screens' guard over the service's own
routes. The bundle is built from `client/` (docs/layout.md, 「The console bundle」). This service uses these
parts of the contract: a share page with its head, a former screen path, the console's title bar and the
screen's own row, and the console's translator. What follows is what this service hands the face.

```mermaid
flowchart TD
  D["the declaration:<br/>this service's choices"] --> F["bmo-console-face"]
  B["the bundle folder<br/>the build of client/ writes"] --> F
  T["the settings'<br/>console token"] --> F
  F --> M["the manifest and<br/>the bundle's files"]
  F --> G["the screens' guard<br/>over this service's routes"]
  F --> H["the share head's<br/>words (「Share links」)"]
```

- **The declaration.** The bundle `artifact`, its menu title the key `artifact.title.screen`, its icon, its
  screens under `/artifact`, the former screen path `/archive`, the service `artifact`, the role `member`,
  and the API prefix left at its default. The document screen reads that document's event stream
  (「Events」); the office file screen opens the engine's socket through the console, so the declaration asks
  the console to relay sockets (「Office files」); no screen needs the owner key, and no event is raised as a
  notice.
- **The app.** The service name `artifact` is the key of the Artifact app the screens are, which a person's
  settings switch on and off on the account service's delegation chain. The service ships no tool, so its
  deployment publishes the app from `deploy/app.toml`, the `[app]` table alone, offered and on by default, with
  `bmo pocket app` once the service answers ready (bmo-pocket's `docs/api.md`, 「An app on the delegation
  chain」).
- **The share reads** are the share link's own read, `GET /shares/{token}`, and every read of what it opens
  under it (「Share links」), the reading's attachment read and the player's script (「Readings」); the share
  head is `GET /shares/{token}/head`, which is no share read.
- **The calls** are the other services the settings' `console.calls` names (「What this service calls」), none
  where they name none; the service names no other service itself.
- **The bundle folder** is the one the settings' `console.bundle` names, holding the module `bundle.js`, the
  stylesheet `bundle.css` and the words `words.json` beside what bmo-ui's bundle build writes there.
- **Where no face stands.** With no console token set, or where the face refuses the folder or the
  declaration when the service starts, the service runs with no face: `serve` says why, the console's token
  is refused 401 `unauthorized` on every route and never asked of the account service as a key, and the face's
  routes are `no-route` to the service's token, so a console leaves the service out.
- **The routes the screens use** are the reads of documents, their content, pictures, attachments,
  references, kinds and label values, one document's event stream, the keeping of a read and the documents most read, the reading, making and ending of share links, the reading, granting,
  changing and taking back of member shares, and the reading of the owner's company's units and the reading, granting
  and taking back of unit shares, and the office formats, a file's office session, the engine's page for
  another host's file and the engine's relayed pages; the share reads and the share head are reached as well. Past the
  face's guard, each route reads for the reader 「Readers」 states. The face's guard holds the console's calls to them; the service's token
  reaches them too. Every other route refuses the console's token 403 `forbidden`.

## What this service calls

| Unit | Through | For |
|---|---|---|
| bmo-explorer | its published client crate, `bmo_explorer::client` | an import's page and figures; a reference's preview and picture |
| the account service, bmo-web's server | its published client crate, `bmo_web_client` | the relations that decide which documents a reader reaches, checked, listed, written and removed; the company a member, a unit and a document's owner stand in; the units of an owner's company and their pictures; the setting `artifact.storage`, declared, resolved for a document's owner and written for a link; an owner's login; the name an office file's reader goes by |
| an optional page-token service | its page token road, `POST /page-tokens` | the Graph token it lends for a person, for the SharePoint place |
| Microsoft Graph | HTTPS, with that token | a SharePoint place's files written, read, asked after and let go of |
| the office engine, Collabora Online | HTTP and its socket at the settings' `office.engine`, as WOPI and the engine's discovery define them | the extensions it edits and shows and the page each opens at; its editor's pages and sockets, relayed to a browser; a file's socket of the service's own, for the changes the edit route makes |
| bmo-node | its published client crate, `bmo_node_client` | a synced place's one read of the node's host; one command each to open a folder, to state a file and to let one go; a file's bytes written to the node and read back |

- **The client is opened over the data root the settings name,** where bmo-explorer keeps its own folder
  (bmo-explorer's `docs/api.md`, 「The client」). It checks every address before it connects and paces each
  host.
- **The office engine is no unit of this set:** it is a container this service's `office-engine` verb runs, so
  no client crate of it is a dependency. Its discovery, `GET /hosting/discovery`, is read and kept for ten
  minutes; its pages and sockets under its root are relayed as they come; it calls back the WOPI routes
  (「Office files」).
- **An import** reads the page's markup with `fetch_page` and each of its pictures with `fetch_raster`.
- **A reference's preview** is `link_preview`, and its picture `fetch_raster`.
- **The account service is reached at the settings' `accounts.address` with `accounts.token`,** its server's
  token (bmo-web's `docs/boundary.md`, 「Wire conventions」), through the relation routes, its attachment and four reads, and nothing
else:
  - `POST /relations/checks`, whether a reader holds `editor` and `viewer` on one document, and `admin` on
    `platform:root` for the routes that reach every document (「Readers」);
  - `POST /relations/objects`, the documents of the kind `artifact/document` a reader views and edits, for a list;
  - `PUT /relations` and `DELETE /relations`, the `owner` and `viewer` relations the documents call for, and the
    links' own (docs/artifact.md, 「Links」), written and removed; a 404 is a subject that no longer stands, taken
    as done;
  - `POST /callers/check`, whether the unit a key belongs to holds the relation a call asks (「Callers」);
  - `PUT /relations/designed`, the relations of `relations.toml`, under the service's key;
  - `PUT /attachments`, the service's attachment, under its key, through `bmo-app-attach` (「Linked documents」);
  - `GET /users/{user}/unit`, the user's unit, its company and the path from the company down to it: the company of
    a member and of a document's owner, for a member or unit share made;
  - `GET /units/{unit}`, a unit with its company, its name, the path from the company down to it and the units
    directly under it: the company of a unit, for a unit share made and for a document a unit owns; and the tree of an owner's company, walked down
    from the company for the units a document may be shared with, each with its picture's address (「Unit shares」);
  - `GET /units/{unit}/picture`, a unit's picture, its bytes and their type, for the unit dialog (「Unit shares」);
  - `GET /users/{user}`, a user's view: an owner's login, as a SharePoint document's folder is laid out, and the
    name an office file's reader goes by.
  - A 404 is a user or a unit that does not stand; any other failure is refused 502 `upstream-failed`. Nothing it
    answers is kept: each read asks again, so a move or a new unit counts from the next call on.
  - Every call carries the service's key in `Caller-Key` where it has one, so what it writes stands on
    `artifact/…` alone.
- **The delegation chain is reached the same way,** for the setting this service declares (docs/artifact.md, 「The
  setting」):
  - `PUT /chain/kinds/artifact.storage`, the declaration, as the server stands and again where a resolution
    answers 404 `no-such-kind`;
  - `GET /chain/kinds/artifact.storage/resolve?person=`, as a document an account owns is filed, and `?unit=`, as a
    document a unit owns is filed: the value is the place, and the first unit of the answer's `path` the company the
    document keeps; a person or a unit that does not stand is answered with the local place;
  - `PUT /chain/kinds/artifact.storage/links/{link}/value` with `Owner-Key` and `Declared-By` `artifact`, for
    `PUT /storage/{link}`.
- **The optional page-token service's page token road** is reached at the settings' `sharepoint.tokens`, under
  this service's key where it has one, and once more under `sharepoint.token`, the caller token of this service's
  own the deployment gives it there, where the key is refused 401 or 403; its body `account` and `scopes` `Files.ReadWrite.All` and `Sites.ReadWrite.All`, its answer
  `token` and `expiresAt` read and nothing else. The page-token service is no unit of this set, so no client crate of it is a
  dependency this repository can name: the route is called as this document fixes it. A refusal is said back as
  502 `upstream-failed` with its sentence.
- **Microsoft Graph** is reached at the settings' `sharepoint.graph`, under `/sites/{site}/drives/{drive}/root:/
  {path}`: `PUT …:/content` and `POST …:/createUploadSession` to write, `GET …:/content` with `Range` to read,
  `GET` of the item to ask after a file and `DELETE` of the item to let a folder go.
- **The node service is reached at the settings' `node.address`,** every call under this service's key
  and once more under the old token where the key is refused: `node.token` for the reads, `node.caller_token` for
  the runs and file transfers (bmo-node's `docs/api.md`, 「Runs」 and 「File transfer」). The calls are for the
  document's owner and nothing else:
  - `GET /nodes/{nodeName}/target`, the language the node's host takes a command in;
  - `POST /nodes/{nodeName}/runs`, one command in that language: opening the folders along a path, stating a
    file's size and the moment it was written, letting a folder go;
  - `POST /nodes/{nodeName}/file`, a file's whole bytes with their count and sha256 declared, which the
    node's hub carries to the node and its agent renames into place only whole;
  - `GET /nodes/{nodeName}/file`, a file's whole bytes back, whose count the `Content-Length` names.
  The node service judges every one of them (a file the node does not hold is its own 404, answered here as
  absent); any other refusal is said back as 502 `upstream-failed` with its sentence. The node service is a
  unit of this set, so its client crate stands among the dependencies this repository's check holds.

The console bundle makes two calls of its own, through the console rather than through this service:

| Unit | Through | For |
|---|---|---|
| the console's translator, the gate | bmo-ui's `translation` module, relayed by the console | a document's reading in the reader's language (`docs/artifact.md`, 「Where a person reads it」) |
| the console's people directory | the object the console provides under `bmo-console-people` (bmo-ui's `docs/console-bundles.md`, 「How a bundle mounts」) | the people a document may be shared with, and the name, organization and job title each member stands by (`docs/artifact.md`, 「Member shares」) |

- **The people are the console's to find.** The directory answers the accounts under the top-level organization
  the reader's own unit belongs to; the bundle keeps none of them and the service keeps each member by the account
  key alone, asking the account service only the company of a member it is asked to share an owned document with. Where the console provides no directory, the share dialog shares by link
  alone.

- **The translator is the console's to name.** The console names the service and its translating route in its
  runtime configuration (bmo-ui's `docs/console-bundles.md`, 「Translation」), the gate's `POST /translations`
  wherever the gate translates; the bundle names neither, and where the console names none, nothing is
  translated. The deployment names the same service in `console.calls`, so the manifest names it under
  `calls` and the console relays the screen's call to it.
- **The ask** is `language`, the reader's language tag, and `originals`, the title and the sections of the body
  as markdown; the answer is one reading for each, its `text` and whether it is `whole`. The module carries as
  many originals in one ask, and holds as many asks out at once, as the console names, waits out a busy
  translator, and keeps each whole reading for the life of the tab.
- **The gate keeps every translation it makes** under its original and its language and answers a kept one
  without its translator, so a section is translated once whoever asks for it again.

## Settings

The settings are read at start in layers, each overriding the one before: the repository's
`settings.toml`, then `settings.local.toml` beside it, then `BMO_ARTIFACT_<TABLE>__<KEY>` in the
environment. A path a key names that is relative is read from the directory those settings stand in,
wherever the process was started. The tool a tool host places reads the same keys with its local file at the
data root's `env/artifact.toml` (「The tool a tool host places」).

| Table | Key | What it is |
|---|---|---|
| `server` | `listen` | where the service answers, as `host:port` |
| `server` | `token` | the service's token, which reaches every route and which the keys of readings and office tokens are drawn from; with none, the server does not start |
| `console` | `token` | the console's token, which reaches what the screens use (「The console」) |
| `console` | `bundle` | the folder the build of `client/` writes the bundle into (「The console」); `client/dist` where none is named |
| `console` | `calls` | the other services the screens call through the console, each by the name the console relays it under, which the manifest names under `calls`; none where none is named |
| `player` | `folder` | the folder the build of `client/` writes bmo-ui's audio player script and its words into (「Readings」); `client/player` where none is named |
| `database` | `url` | the PostgreSQL database the document tables stand in |
| `files` | `root` | the folder each document's folder stands under |
| `explorer` | `data_root` | the data root bmo-explorer's client is opened over |
| `accounts` | `address` | the account service's base address (「What this service calls」); none where none is named, and then no owner reaches any document, the events, the scopes and the removals refuse every caller, and a unit share and a member share of an owned document are refused |
| `accounts` | `token` | the account service's server token, presented as its bearer |
| `sharepoint` | `graph` | Microsoft Graph's base address; `https://graph.microsoft.com/v1.0` where none is named |
| `sharepoint` | `tokens` | the optional page-token service's base address, where the page token road answers; none where none is named, and then a SharePoint place is refused 502 `upstream-failed` |
| `sharepoint` | `token` | this service's own caller token on the page token road |
| `share` | `address` | the address a link's `url` stands under |
| `office` | `engine` | the office engine's own address on this machine (「Office files」); none where none is named, and then no file opens in it |
| `office` | `address` | the address a browser reaches the engine's pages at, the console's public address with the path the console relays this service's `/office/editor` under; the engine is started to answer under its path; with an engine named and no address here, the server does not start |
| `office` | `callback` | the address the engine reaches the WOPI routes at; the server's own where none is named |
| `office` | `image` | the engine's container image, pinned by its digest; the one the service was checked against where none is named |
| `office` | `hosts` | the other WOPI hosts the engine reads files from (「Office files」), each a name with the address the engine reaches it at; none where none is listed; read by the engine as it starts |
| `office` | `pace` | how long, in milliseconds, the edit route waits after each change it shows, so a window open on the file watches them land; 150 where none is named |
| `wording` | `file` | the document wording file; the English default in `lang/` where none is named |
| `receiver` | `address` | the receiver's base address, asked whose account a call acts as and which folders are that account's own (「The artifact verb」); none where none is named, and then the environment names the receiver, or its `env/receiver.env` under the data root does, and where none of these name one the service answers whether the account holds `admin` on `platform:root` (`GET /ground`, 「The ground」), and any other account is refused `ground-unknown` |
| `receiver` | `token_file` | the file holding the token that reaches it, read as it stands |

## The document wording

- **The lines the service writes into a document a person reads,** an import's line for a figure that
  could not be captured among them, come from the wording file, each filled in by its `{name}` marks. A
  file holds every key the English default holds and no other; the service does not start on one that
  cannot be read, lacks a key or holds one more, and the refusal names the file and the key.
- **A deployment names the file bmo-web's server renders from its language pack** in the language its documents
  are written in, which stands in bmo-web's deploy tree as `documents.<language>.yaml` (bmo-web's
  `docs/boundary.md`, 「The document wording file」); the install declaration names it by the input
  `artifact.language`, English where none is given. bmo-web is deployed before this service, so the file stands
  when the service first starts.

## Missing in siblings

What another repository must gain or settle for this one to stand on it, each for that repository's own
worker:

- **The console that serves this bundle** follows bmo-ui's `docs/console-bundles.md` on the release of bmo-ui
  the bundle names as its layer, and sets this service's share address to the bundle's share page; this
  service answers only callers holding one of its tokens or a unit's key (「Callers」).
- **The deployment's settings** name the account service's address and its server token under `accounts`, or no
  owner reaches any document, no owned document is shared with a member or a unit, and nobody reads the events or
  the scopes or removes an account or a unit.
- **bmo-web's client crate** carries `PUT /chain/kinds/{key}/links/{link}/value` with `Owner-Key` and
  `Declared-By`, which `PUT /storage/{link}` writes through; this service is built against a bmo-web that has it.
- **The page-token service's configuration**, where a deployment has one, admits this service's key on its page
  token road, or names this service among the road's callers with the token the deployment's `sharepoint.token`
  holds, before a document is filed at a SharePoint place.
- **Agency's chat line** starts `bmo-artifact mcp` in the supervisor's program, whose environment carries the owner
  that supervisor acts for: `BMO_OWNER_ACCOUNT`, its user's account for one of an account and the account agency names
  for the platform's own work for one of no account and no unit, or `BMO_OWNER_UNIT`, the unit's number for one filed under a unit. A job's
  program carries the variables of the supervisor that ordered it. Whatever wraps the start keeps those variables,
  or the supervisor's calls name no owner and file nothing. It keeps `BMO_AGENT_PLACE` too, where the turn a call
  runs in is recorded, or the supervisor's calls naming a file by path are refused `ground-unknown`. A supervisor
  whose program runs where the service's address and token are not, on a person's PC or an isolation node, is handed the tool host's namespace `artifact`
  in its place (「The tool a tool host places」), and its session's record names its account in `ownerAccount`, or
  its unit in `labels.unit`, holds `documents.file`, and hands `BMO_DATA_DIR` in its variables.
- **Every other caller of the service's token** names the owner it files for, an account in `Owner-Key` or a unit in
  `Owner-Unit`: a call naming none reads only what a live share link opens and files nothing (「Readers」).
- **bmo-ui's share dialog** has a link part and a member part and takes no part a host brings, so the document screen
  offers unit shares in a dialog of its own beside it (docs/artifact.md, 「Where a person reads it」).
