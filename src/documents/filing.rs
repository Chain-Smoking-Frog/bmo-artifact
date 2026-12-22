//! A document filed and rewritten (`docs/artifact.md`, "Filing a document"): its kind decides whether it
//! takes a markdown body or HTML, its row and its body are written together with its file at the place the
//! delegation chain chooses for its owner, and each distinct web link its body makes becomes one of its
//! references. Nothing is written for a refusal.

use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};

use super::ground::card_picture;
use super::editing;
use super::page_reading::{
  PICTURE_STEM, collapsed, cut_description, markdown_description, page_description, read_html,
};
use crate::Refusal;
use crate::kinds::{self, Kind};
use crate::places::{Located, Places};
use crate::store::documents::{self, NewRow};
use crate::store::reach::Owner;
use crate::store::references;
use crate::wire::{DocumentChange, DocumentEdit, DocumentInput};

/// The file a markdown document reads from, under its folder.
pub const MARKDOWN_FILE: &str = "document.md";
/// The file a page reads from, under its folder.
pub const PAGE_FILE: &str = "page.html";

/// What a document's file and body come to once its input is read: its title, its description, the words
/// its body is searched by, the file's text and name, the pages it refers to, and whether it writes a cover picture
/// inside itself.
struct Written {
  title: String,
  description: Option<String>,
  words: String,
  file: String,
  file_name: &'static str,
  references: Vec<(String, Option<String>)>,
  inline_picture: bool,
}

fn kind_of(name: &str) -> Result<&'static dyn Kind, Refusal> {
  kinds::known(Some(name)).ok_or_else(|| {
    let names: Vec<&str> = kinds::KINDS.iter().map(|kind| kind.name()).collect();

    Refusal::bad(format!("no kind is named {name:?}; the kinds are {}", names.join(", ")))
  })
}

// A page read for its title, its description and its words; the title given wins over the page's own.
fn page(title: Option<&str>, html: &str) -> Result<Written, Refusal> {
  if html.trim().is_empty() {
    return Err(Refusal::bad("a page needs its HTML"));
  }

  let reading = read_html(html, PICTURE_STEM);
  let title = title
    .map(str::trim)
    .filter(|title| !title.is_empty())
    .map(str::to_owned)
    .or_else(|| reading.title.clone())
    .ok_or_else(|| Refusal::bad("the page has no title element: give it a title"))?;

  Ok(Written {
    title,
    description: page_description(&reading),
    words: reading.lines.join("\n"),
    file: html.to_owned(),
    file_name: PAGE_FILE,
    references: Vec::new(),
    inline_picture: reading.pictures.iter().any(|picture| card_picture(&picture.bytes).is_some()),
  })
}

// A markdown body read for its description and the pages it refers to.
fn markdown(title: &str, body: &str) -> Result<Written, Refusal> {
  if title.trim().is_empty() {
    return Err(Refusal::bad("a document needs a title"));
  }

  if body.trim().is_empty() {
    return Err(Refusal::bad("the body is empty"));
  }

  Ok(Written {
    title: title.trim().to_owned(),
    description: markdown_description(body),
    words: body.to_owned(),
    file: body.to_owned(),
    file_name: MARKDOWN_FILE,
    references: links_of(body),
    inline_picture: false,
  })
}

/// Each distinct http or https link a markdown body makes, in its order, with the words it is written as.
pub fn links_of(body: &str) -> Vec<(String, Option<String>)> {
  let mut links: Vec<(String, Option<String>)> = Vec::new();
  let mut open: Option<(String, String)> = None;

  for event in Parser::new(body) {
    match event {
      Event::Start(Tag::Link { dest_url, .. }) => open = Some((dest_url.into_string(), String::new())),
      Event::Text(text) | Event::Code(text) => {
        if let Some((_, words)) = open.as_mut() {
          words.push_str(&text);
        }
      }
      Event::End(TagEnd::Link) => {
        let Some((url, words)) = open.take() else { continue };
        let web = url::Url::parse(&url).is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https"));

        if web && !links.iter().any(|(seen, _)| *seen == url) {
          let words = collapsed(&words);

          links.push((url, Some(words).filter(|words| !words.is_empty())));
        }
      }
      _ => {}
    }
  }

  links
}

// The file written where it stands at its place.
async fn write_file(at: &Located, written: &Written) -> Result<(), Refusal> {
  at.place.write(&at.at, written.file.as_bytes().to_vec()).await
}

// The body as the document's one finding, its references beside it, and whether it writes its own cover.
async fn write_body<C: ConnectionTrait>(db: &C, id: i64, written: &Written) -> Result<(), Refusal> {
  let finding = documents::set_body(db, id, &written.words).await?;

  documents::set_inline_picture(db, id, written.inline_picture).await?;

  for (url, title) in &written.references {
    references::insert(db, id, finding, url, title.as_deref()).await?;
  }

  Ok(())
}

/// A document filed for `owner`, none for a document with no owner: its input read by its kind, its row, body,
/// references and file written together. Its number.
pub async fn file(
  db: &DatabaseConnection,
  places: &Places,
  input: &DocumentInput,
  owner: Option<Owner<'_>>,
) -> Result<i64, Refusal> {
  let kind = kind_of(&input.kind)?;
  let body = input.body.as_deref().unwrap_or_default();
  let html = input.html.as_deref().unwrap_or_default();

  if input.actor_name.trim().is_empty() {
    return Err(Refusal::bad("a document needs an actorName"));
  }

  let written = if kind.hosted() {
    if !body.trim().is_empty() {
      return Err(Refusal::bad("a page is filed as its HTML, with no body"));
    }

    page(Some(&input.title), html)?
  } else {
    if !html.trim().is_empty() {
      return Err(Refusal::bad(format!("a {} is filed as a markdown body, with no HTML", kind.name())));
    }

    markdown(&input.title, body)?
  };

  file_written(db, places, kind, input, owner, &written).await
}

/// A document filed for `owner` out of what is already read of it, as an import files the page it read.
pub async fn file_markdown(
  db: &DatabaseConnection,
  places: &Places,
  input: &DocumentInput,
  owner: Option<Owner<'_>>,
  references: Vec<(String, Option<String>)>,
) -> Result<i64, Refusal> {
  let kind = kind_of(&input.kind)?;
  let mut written = markdown(&input.title, input.body.as_deref().unwrap_or_default())?;

  written.references = references;
  file_written(db, places, kind, input, owner, &written).await
}

async fn file_written(
  db: &DatabaseConnection,
  places: &Places,
  kind: &dyn Kind,
  input: &DocumentInput,
  owner: Option<Owner<'_>>,
  written: &Written,
) -> Result<i64, Refusal> {
  // The description the filer gives stands over the one read out of the body or the page.
  let given = input.description.as_deref().and_then(cut_description);
  let chosen = places.choose(owner).await?;
  let tx = db.begin().await?;
  let id = documents::insert(
    &tx,
    NewRow {
      kind: kind.name(),
      title: &written.title,
      scope: input.scope.as_deref().filter(|scope| !scope.is_empty()),
      actor_name: input.actor_name.trim(),
      owner,
      labels: &input.labels,
      description: given.as_deref().or(written.description.as_deref()),
    },
  )
  .await?;

  write_body(&tx, id, written).await?;

  let folder = chosen.place.folder(id, owner.and_then(Owner::account)).await?;
  let at = Located {
    place: chosen.place,
    at: format!("{folder}/{}", written.file_name),
  };

  write_file(&at, written).await?;
  documents::set_place(&tx, id, chosen.value.as_ref(), chosen.company).await?;
  documents::set_file(&tx, id, &at.path()).await?;
  tx.commit().await?;

  Ok(id)
}

/// A document rewritten under its number: the title, the body or the HTML given replace their own, the labels
/// replace the labels whole; its attachments and links stay. A body for a page or HTML for any other kind is
/// refused as the kind's conflict.
pub async fn rewrite(
  db: &DatabaseConnection,
  places: &Places,
  id: i64,
  change: &DocumentChange,
) -> Result<(), Refusal> {
  let row = documents::read(db, id)
    .await?
    .ok_or_else(|| Refusal::absent(format!("there is no document {id}")))?;
  let kind = kinds::kind(Some(&row.document.kind));

  if change.title.as_deref().is_some_and(|title| title.trim().is_empty()) {
    return Err(Refusal::bad("a title, where one is given, is not empty"));
  }

  let written = match (kind.hosted(), change.body.as_deref(), change.html.as_deref()) {
    (true, Some(_), _) => {
      return Err(Refusal::conflict(format!("document {id} is a page: it takes HTML, not a body")));
    }
    (false, _, Some(_)) => {
      return Err(Refusal::conflict(format!(
        "document {id} is a {}: it takes a body, not HTML",
        kind.name()
      )));
    }
    (true, None, Some(html)) => Some(page(change.title.as_deref().or(Some(&row.document.title)), html)?),
    (false, Some(body), None) => {
      Some(markdown(change.title.as_deref().unwrap_or(&row.document.title), body)?)
    }
    _ => None,
  };
  let tx = db.begin().await?;

  documents::rewrite(
    &tx,
    id,
    change.title.as_deref().map(str::trim),
    &change.labels,
    written.as_ref().map(|written| written.description.as_deref()),
  )
  .await?;

  if let Some(written) = &written {
    write_body(&tx, id, written).await?;

    let owner = row.document.owner.as_deref();
    let at = match &row.file {
      Some(path) => places.locate(row.storage.as_ref(), owner, path)?,
      None => {
        let place = places.open(row.storage.as_ref(), owner)?;
        let folder = place.folder(id, owner).await?;

        Located {
          place,
          at: format!("{folder}/{}", written.file_name),
        }
      }
    };

    write_file(&at, written).await?;
    documents::set_file(&tx, id, &at.path()).await?;
  }

  tx.commit().await?;

  Ok(())
}

/// A document's words changed in place under its number: the changes made on its file as it stands, in their
/// order, its row held so no other change comes between the reading and the writing; its title, labels,
/// attachments and links stay, and its description and references are read again as a rewrite reads them. A
/// change whose words stand nowhere or more than once refuses them all, and nothing is written.
pub async fn edit(
  db: &DatabaseConnection,
  places: &Places,
  id: i64,
  edits: &[DocumentEdit],
) -> Result<(), Refusal> {
  let tx = db.begin().await?;

  documents::hold(&tx, id).await?;

  let row = documents::read(&tx, id)
    .await?
    .ok_or_else(|| Refusal::absent(format!("there is no document {id}")))?;
  let kind = kinds::kind(Some(&row.document.kind));
  let path = row.file.as_deref().ok_or_else(|| {
    Refusal::conflict(format!("document {id} keeps no file to change in place: rewrite it whole"))
  })?;
  let at = places.locate(row.storage.as_ref(), row.document.owner.as_deref(), path)?;
  let text = String::from_utf8(at.whole().await?)
    .map_err(|_| Refusal::conflict(format!("document {id} is not text: rewrite it whole")))?;
  let edited = editing::applied(&text, edits)?;
  let written = if kind.hosted() {
    page(Some(&row.document.title), &edited)?
  } else {
    markdown(&row.document.title, &edited)?
  };

  documents::rewrite(&tx, id, None, &row.document.labels, Some(written.description.as_deref())).await?;
  write_body(&tx, id, &written).await?;
  write_file(&at, &written).await?;
  tx.commit().await?;

  Ok(())
}
