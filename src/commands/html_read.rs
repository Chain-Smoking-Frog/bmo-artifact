//! An HTML file read for what it says, before a document is written out of it (`docs/artifact.md`, "An HTML
//! page"): `bmo-artifact html-read`. It prints the page's title and its words, a block to a line, every picture the
//! page carries inside itself standing as `![](<name>)` where it stood, named after `picture` or the stem asked for
//! where one document takes the pictures of two pages; with `--pictures` those pictures are written into that
//! folder under the same names. The words are cut at the answer ceiling, and `--from` carries on from the line the
//! cut names.
//!
//! The page and the pictures folder are opened beneath the ground of the hand running it, judged as every path a
//! filing call names (`docs/api.md`, 「The artifact verb」): a call acting for an account reaches that account's own
//! folders and nothing else, and a hand keeping the machine whole reads and writes where it stands, as before.

use std::path::PathBuf;
use std::sync::LazyLock;

use clap::Args;
use regex::Regex;

use crate::client::ArtifactClient;
use crate::documents::page_reading::{PICTURE_STEM, read_html};
use crate::ground::Ground;
use crate::helpers::ceiling::{Said, cap_items};
use crate::plumbing::verb::{Answer, Shell, Verb, VerbError};

/// What `bmo-artifact html-read` is given.
#[derive(Args)]
pub struct HtmlReadArgs {
  /// The HTML file.
  file: PathBuf,
  /// The folder the pictures inside the page are written into.
  #[arg(long)]
  pictures: Option<PathBuf>,
  /// What the pictures are named after, where it is not `picture`.
  #[arg(long)]
  stem: Option<String>,
  /// The line to read on from, by its number from 1.
  #[arg(long)]
  from: Option<String>,
}

/// `html-read`.
pub struct HtmlRead;

impl Verb for HtmlRead {
  const NAME: &'static str = "html-read";
  const ABOUT: &'static str = "Reads an HTML file for what it says before a document is written out of it: its \
                               title and its words a block to a line, the pictures inside it named where they \
                               stood and with --pictures written out, cut at the answer ceiling with --from \
                               carrying on.";

  type Args = HtmlReadArgs;

  async fn run(&self, args: HtmlReadArgs, shell: &Shell) -> Result<Answer, VerbError> {
    let client = ArtifactClient::of_settings(&shell.settings, None)
      .for_environment_owner()
      .and_then(|client| client.under_agency_key(&crate::designed::data_root()?))
      .map_err(|why| VerbError::Refused(format!("html-read: {why}")))?;
    // The page and the pictures folder are opened beneath the ground of the hand running it, before anything
    // is read or written (`docs/api.md`, 「The artifact verb」).
    let ground = Ground::of(&client)
      .await
      .map_err(|why| VerbError::Refused(format!("html-read: {why}")))?;

    html_read(&ground, &args).map(Answer::from)
  }
}

crate::verb!(HtmlRead);

/// The file's reading, cut at the ceiling, with its pictures written where they were asked to be. Every path is
/// opened beneath `ground`, the one judging the paths a filing call names.
pub fn html_read(ground: &Ground, asked: &HtmlReadArgs) -> Result<Vec<String>, VerbError> {
  static STEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}_-]{1,40}$").expect("a pattern"));

  let refused = |why: String| Err(VerbError::Refused(format!("html-read: {why}")));
  let bytes = match ground.read(&asked.file.to_string_lossy()) {
    Ok(bytes) => bytes,
    Err(why) => return refused(why),
  };
  let from = match asked.from.as_deref().map_or(Ok(1), str::parse::<usize>) {
    Ok(from) if from >= 1 => from,
    _ => return refused("--from names a line by its number, from 1.".to_owned()),
  };
  let stem = asked.stem.as_deref().unwrap_or(PICTURE_STEM);

  if !STEM.is_match(stem) {
    return refused("--stem is a short name of letters, digits, - and _.".to_owned());
  }

  let reading = read_html(&String::from_utf8_lossy(&bytes), stem);

  if let Some(folder) = asked.pictures.as_ref().filter(|_| !reading.pictures.is_empty()) {
    let written = ground.create_dir_all(&folder.to_string_lossy()).and_then(|()| {
      reading
        .pictures
        .iter()
        .try_for_each(|picture| ground.write(&folder.join(&picture.name).to_string_lossy(), &picture.bytes))
    });

    if let Err(why) = written {
      return refused(format!("the pictures could not be written into {}: {why}", folder.display()));
    }
  }

  let pictures = match (reading.pictures.len(), &asked.pictures) {
    (0, _) => "pictures: none inside the page".to_owned(),
    (count, None) => format!("pictures: {count} inside the page, not written — pass --pictures <dir>"),
    (count, Some(folder)) => format!("pictures: {count} inside the page, written to {}", folder.display()),
  };
  let head = vec![
    format!("title: {}", reading.title.as_deref().unwrap_or("(none)")),
    format!("lines: {}", reading.lines.len()),
    pictures,
    String::new(),
  ];
  let numbered: Vec<String> = reading
    .lines
    .iter()
    .enumerate()
    .skip(from - 1)
    .map(|(at, line)| format!("{}\t{line}", at + 1))
    .collect();
  let capped = cap_items(
    &numbered,
    |kept| [head.as_slice(), kept].concat().join("\n"),
    Said::new("lines", "Give --from the next line number to read on."),
  );
  let mut lines = [head.as_slice(), capped.kept].concat();

  if let Some(note) = &capped.note {
    lines.push(format!("{note} Next: --from {}", from + capped.kept.len()));
  }

  Ok(lines)
}
