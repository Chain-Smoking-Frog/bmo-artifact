//! A document's cover picture (`docs/api.md`, "Documents"): the first picture its body draws by a kept
//! file's name (`docs/artifact.md`, "Attachments"), else the first picture it keeps, drawn as a link's
//! preview card shows it. A page's cover is the first picture written inside it as data that can be drawn
//! (`docs/artifact.md`, "An HTML page"), else the first it keeps.

use percent_encoding::percent_decode_str;
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag, TagEnd};
use sea_orm::ConnectionTrait;
use serde::Deserialize;
use url::Url;

use super::ground::card_picture;
use super::page_reading::{PICTURE_STEM, read_html};
use crate::Refusal;
use crate::store::attachments;

/// The names a markdown body draws pictures by, in its order, their percent-encoding undone: each picture's
/// target, and the picture each `figure` block marks (`docs/artifact.md`, "How a document is drawn").
pub fn drawn_names(body: &str) -> Vec<String> {
  let mut targets = Vec::new();
  let mut figure: Option<String> = None;

  for event in Parser::new(body) {
    match event {
      Event::Start(Tag::Image { dest_url, .. }) => targets.push(dest_url.into_string()),
      Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if names_figure(&info) => {
        figure = Some(String::new());
      }
      Event::Text(text) => {
        if let Some(source) = figure.as_mut() {
          source.push_str(&text);
        }
      }
      Event::End(TagEnd::CodeBlock) => {
        targets.extend(figure.take().and_then(|source| figure_picture(&source)));
      }
      _ => {}
    }
  }

  targets.iter().map(|target| decoded(target)).collect()
}

fn names_figure(info: &str) -> bool {
  info
    .split_whitespace()
    .next()
    .is_some_and(|language| language.eq_ignore_ascii_case("figure"))
}

// A `figure` block's JSON, held to what the screen holds it to: one written otherwise is drawn as code.
#[derive(Deserialize)]
struct Figure {
  image: String,
  #[serde(default, rename = "caption")]
  _caption: String,
  marks: Vec<Mark>,
}

#[derive(Deserialize)]
struct Mark {
  x: f64,
  y: f64,
  #[serde(rename = "label")]
  _label: String,
}

// The picture a `figure` block's source draws; none where it writes no figure.
fn figure_picture(source: &str) -> Option<String> {
  let figure: Figure = serde_json::from_str(source).ok()?;
  let share = 0.0..=1.0;

  figure
    .marks
    .iter()
    .all(|mark| share.contains(&mark.x) && share.contains(&mark.y))
    .then_some(figure.image)
}

/// The names a target a body draws may name a kept file by: the target whole, and where it is a path with no
/// scheme, its last part. A web address names no kept file but by its whole.
pub fn kept_names(target: &str) -> Vec<&str> {
  let last = target.rsplit('/').next().unwrap_or(target);

  if last == target || last.is_empty() || Url::parse(target).is_ok() {
    vec![target]
  } else {
    vec![target, last]
  }
}

/// The files a markdown body leaves out, in the order given, each handed with whether it is a picture: a picture
/// is one the body draws, any other file one the body links or draws by its name (`docs/artifact.md`,
/// "Attachments").
pub fn left_out<'a>(body: &str, files: impl IntoIterator<Item = (&'a str, bool)>) -> Vec<&'a str> {
  let drawn = drawn_names(body);
  let linked = linked_names(body);
  let names =
    |targets: &[String], name: &str| targets.iter().any(|target| kept_names(target).contains(&name));

  files
    .into_iter()
    .filter(|&(name, picture)| !(names(&drawn, name) || !picture && names(&linked, name)))
    .map(|(name, _)| name)
    .collect()
}

// The names a markdown body's links name, their percent-encoding undone.
fn linked_names(body: &str) -> Vec<String> {
  Parser::new(body)
    .filter_map(|event| match event {
      Event::Start(Tag::Link { dest_url, .. }) => Some(decoded(&dest_url)),
      _ => None,
    })
    .collect()
}

fn decoded(target: &str) -> String {
  percent_decode_str(target).decode_utf8_lossy().into_owned()
}

/// The sentence refusing files a body leaves out, which names them and the forms that stand one in it.
pub fn left_out_refusal(names: &[&str]) -> String {
  format!(
    "the body draws or links no file named {}; a document's files stand in its body, each where its words speak \
     of it: a picture drawn as ![caption](name), any other file linked as [what it is](name), a name with a space \
     in it written <name>",
    names.join(", ")
  )
}

/// The path of the kept file a document's cover is drawn from: the first picture its body draws, else the first it
/// keeps; none where it keeps no picture.
pub async fn cover_file<C: ConnectionTrait>(
  db: &C,
  document_id: i64,
  body: Option<&str>,
) -> Result<Option<String>, Refusal> {
  for target in body.map(drawn_names).unwrap_or_default() {
    for name in kept_names(&target) {
      if let Some(kept) = attachments::named(db, document_id, name).await?
        && kept.attachment.kind == "image"
      {
        return Ok(Some(kept.path));
      }
    }
  }

  Ok(attachments::first_of_kind(db, document_id, "image").await?.map(|kept| kept.path))
}

/// The card of the first picture a page writes inside itself as data that can be drawn; none where it writes none.
pub fn inline_cover(html: &str) -> Option<Vec<u8>> {
  read_html(html, PICTURE_STEM)
    .pictures
    .iter()
    .find_map(|picture| cover_card(&picture.bytes))
}

/// The cover drawn as a preview card shows it: upright, inside its edge, laid on white, as JPEG. None where
/// the file is no picture.
pub fn cover_card(bytes: &[u8]) -> Option<Vec<u8>> {
  card_picture(bytes)
}
