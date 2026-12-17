//! A document filed from a shell (`docs/api.md`, "The artifact verb"): `bmo artifact doc` files it, or rewrites it
//! under its number, attaches the files it is handed, replacing a rewritten document's file of the same name and
//! removing those it is told to, and prints its number, the link to hand to a reader and the files it touched.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use clap::Args;

use crate::client::ArtifactClient;
use crate::documents::cover::{left_out, left_out_refusal};
use crate::documents::keeper::{ATTACHMENT_CEILING, SNIFF_BYTES, attachment_kind};
use crate::ground::Ground;
use crate::kinds::{Kind, RecordKind};
use crate::plumbing::verb::{Answer, Shell, Verb, VerbError};
use crate::wire::{
  AttachmentInput, AttachmentReplacement, Document, DocumentChange, DocumentInput, Labels, PageQuery,
  Share, ShareInput,
};

// The most attachments one read of a document's files answers.
const MOST_PER_PAGE: i64 = 200;

// The kind an HTML page is filed under.
const PAGE: &str = "page";

/// What `bmo artifact doc` is given.
#[derive(Args)]
pub struct ArtifactDocArgs {
  /// Its title.
  #[arg(long, allow_hyphen_values = true)]
  title: Option<String>,
  /// A markdown file: its words.
  #[arg(long)]
  body: Option<PathBuf>,
  /// An HTML file: the page as it stands.
  #[arg(long)]
  html: Option<PathBuf>,
  /// A file attached to it under its own name; named again for each file. The markdown body names it where its
  /// words speak of it: a picture drawn as ![caption](name), any other file linked as [what it is](name).
  #[arg(long = "file")]
  files: Vec<PathBuf>,
  /// The document rewritten under its number, in place of a new one. A file handed under a name it already keeps
  /// replaces that file under its number.
  #[arg(long)]
  replace: Option<i64>,
  /// A file the document rewritten with --replace keeps, removed by its name; named again for each file.
  #[arg(long = "remove", requires = "replace")]
  removed: Vec<String>,
  /// A file whose first line, its line end left off, is the password the document's link opens with.
  #[arg(long)]
  password_file: Option<PathBuf>,
  /// The document's link opens with no password.
  #[arg(long, conflicts_with = "password_file")]
  no_password: bool,
  /// The room it is held under; the owner's own where left out.
  #[arg(long)]
  chat: Option<i64>,
  /// Who files it; the run's agent where left out.
  #[arg(long)]
  by: Option<String>,
}

/// `artifact doc`.
pub struct ArtifactDoc;

impl Verb for ArtifactDoc {
  const NAME: &'static str = "artifact doc";
  const ABOUT: &'static str = "Files a document from a shell, or rewrites it under its number, attaches the files it is \
                               handed, replaces a rewritten document's file of the same name or removes those it is \
                               told to, and prints its number, the permanent link to hand to a reader and the files \
                               it touched.";

  type Args = ArtifactDocArgs;

  async fn run(&self, args: ArtifactDocArgs, shell: &Shell) -> Result<Answer, VerbError> {
    let client = ArtifactClient::of_settings(&shell.settings, None)
      .for_environment_owner()
      .and_then(|client| client.under_agency_key(&crate::designed::data_root()?))
      .map_err(refused)?;

    artifact_doc(&client, &args).await.map(Answer::from)
  }
}

crate::verb!(ArtifactDoc);

fn refused(why: impl std::fmt::Display) -> VerbError {
  VerbError::Refused(format!("artifact doc: {why}"))
}

fn words(ground: &Ground, file: &Path) -> Result<String, VerbError> {
  let said = format!("{}", file.display());
  let bytes = ground.read(&file.to_string_lossy()).map_err(refused)?;

  String::from_utf8(bytes).map_err(|_| refused(format!("{said}: is not text this service can keep")))
}

// The password the link is set to: `None` leaves it as it stands, `Some(None)` takes it off.
fn password(ground: &Ground, args: &ArtifactDocArgs) -> Result<Option<Option<String>>, VerbError> {
  if args.no_password {
    return Ok(Some(None));
  }

  let Some(file) = &args.password_file else {
    return Ok(None);
  };
  let words = words(ground, file)?;
  let line = words.lines().next().unwrap_or_default();

  Ok(Some(Some(line.to_owned())))
}

// The link set to the password asked for, its address answered.
async fn guarded(
  client: &ArtifactClient,
  share: Share,
  password: Option<Option<String>>,
) -> Result<String, VerbError> {
  let Some(password) = password else {
    return Ok(share.url);
  };
  let document_id = share.document_id;
  let set = client.set_share_password(&share.token, password.as_deref()).await.map_err(|why| {
    refused(format!("document {document_id} stands, but its link's password is not set: {why}"))
  })?;

  Ok(set.url)
}

fn answered(document: &Document, url: &str, attached: Vec<String>) -> Vec<String> {
  [format!("document {}: {}", document.id, document.title), url.to_owned()]
    .into_iter()
    .chain(attached)
    .collect()
}

/// A file to attach, read whole before anything is filed: the name it is kept under and its bytes.
struct Handed {
  name: String,
  bytes: Vec<u8>,
}

// Every file named, read and held to what the service keeps: a file that cannot be read, one over the ceiling of
// one file and two that share a name are refused here, so nothing is filed for them.
fn handed(ground: &Ground, files: &[PathBuf]) -> Result<Vec<Handed>, VerbError> {
  let mut handed: Vec<Handed> = Vec::with_capacity(files.len());

  for file in files {
    let Some(name) = file.file_name().map(|name| name.to_string_lossy().into_owned()) else {
      return Err(refused(format!("{}: names no file", file.display())));
    };
    let bytes = ground.read(&file.to_string_lossy()).map_err(refused)?;

    if bytes.len() > ATTACHMENT_CEILING {
      return Err(refused(format!(
        "{} weighs {} bytes, over the ceiling of {ATTACHMENT_CEILING}",
        file.display(),
        bytes.len()
      )));
    }

    if handed.iter().any(|one| one.name == name) {
      return Err(refused(format!("two files are named {name}")));
    }

    handed.push(Handed { name, bytes });
  }

  Ok(handed)
}

// What the service reads a handed file as, from its first bytes and its name.
fn kind_of(file: &Handed) -> (&'static str, String) {
  attachment_kind(&file.bytes[..file.bytes.len().min(SNIFF_BYTES)], &file.name)
}

// A document's files stand in its body: every picture handed with a markdown body is one the body draws by its
// name and every other file one it links or draws, and a file it leaves out is refused before anything is filed.
fn none_left_out(body: &str, files: &[Handed]) -> Result<(), VerbError> {
  let left = left_out(body, files.iter().map(|file| (file.name.as_str(), kind_of(file).0 == "image")));

  if left.is_empty() {
    return Ok(());
  }

  Err(refused(format!("{}, so nothing was filed", left_out_refusal(&left))))
}

// The files a document keeps, each one's number by its name, read page by page.
async fn kept_names(client: &ArtifactClient, document_id: i64) -> Result<HashMap<String, i64>, VerbError> {
  let mut names = HashMap::new();
  let mut after = None;

  loop {
    let page = client
      .attachments(
        document_id,
        &PageQuery {
          after,
          limit: Some(MOST_PER_PAGE),
        },
      )
      .await
      .map_err(refused)?;

    after = page.items.last().map(|one| one.id);
    names.extend(page.items.into_iter().map(|one| (one.name, one.id)));

    if !page.more || after.is_none() {
      return Ok(names);
    }
  }
}

// Each file attached to the document in the order it was named, its type the one the service reads from its
// first bytes and its name, a file under a name in `kept` put in place of the one kept under it; a line naming
// each.
async fn attach(
  client: &ArtifactClient,
  document_id: i64,
  files: Vec<Handed>,
  kept: &HashMap<String, i64>,
) -> Result<Vec<String>, VerbError> {
  let mut lines = Vec::with_capacity(files.len());

  for file in files {
    let (_, media_type) = kind_of(&file);

    if let Some(&id) = kept.get(&file.name) {
      let input = AttachmentReplacement {
        content: STANDARD.encode(&file.bytes),
        media_type: Some(media_type),
        role: None,
      };
      let attachment = client.replace_attachment(document_id, id, &input).await.map_err(|why| {
        refused(format!("document {document_id} stands, but {} is not replaced: {why}", file.name))
      })?;

      lines.push(format!("attachment {}: {} replaced", attachment.id, attachment.name));
      continue;
    }

    let input = AttachmentInput {
      content: STANDARD.encode(&file.bytes),
      name: file.name,
      media_type,
      role: None,
    };
    let attachment = client.attach(document_id, &input).await.map_err(|why| {
      refused(format!("document {document_id} stands, but {} is not attached: {why}", input.name))
    })?;

    lines.push(format!("attachment {}: {}", attachment.id, attachment.name));
  }

  Ok(lines)
}

/// The document filed or rewritten with the files it is handed: its lines, its number, its link and the files
/// attached.
pub async fn artifact_doc(
  client: &ArtifactClient,
  args: &ArtifactDocArgs,
) -> Result<Vec<String>, VerbError> {
  // Every file this step names on this machine is opened beneath the ground of the hand running it, read
  // before anything is filed (`docs/api.md`, 「The artifact verb」).
  let ground = Ground::of(client).await.map_err(refused)?;
  let (kind, body, html) = match (&args.body, &args.html) {
    (Some(file), None) => (RecordKind.name(), Some(words(&ground, file)?), None),
    (None, Some(file)) => (PAGE, None, Some(words(&ground, file)?)),
    _ => return Err(refused("name its words with exactly one of --body <file> and --html <file>")),
  };
  let title = args.title.as_deref().map(str::trim).filter(|title| !title.is_empty());
  let files = handed(&ground, &args.files)?;
  let password = password(&ground, args)?;

  if let Some(body) = &body {
    none_left_out(body, &files)?;
  }

  if let Some(id) = args.replace {
    // A rewrite names every label it keeps, so the labels it stands under are carried across.
    let standing = client.document(id).await.map_err(refused)?;

    // A file to remove is one the document keeps and none handed, which is settled before it is rewritten.
    let kept = kept_names(client, id).await?;
    let mut removed = Vec::with_capacity(args.removed.len());

    for name in &args.removed {
      let Some(&number) = kept.get(name) else {
        return Err(refused(format!("document {id} keeps no file named {name} to remove")));
      };

      if files.iter().any(|one| &one.name == name) {
        return Err(refused(format!("{name} is both handed and removed; hand it alone to replace it")));
      }

      removed.push((number, name));
    }

    let change = DocumentChange {
      title: title.map(str::to_owned),
      body,
      html,
      labels: standing.labels,
    };
    let document = client.rewrite(id, &change).await.map_err(refused)?;
    let share = client
      .share(&ShareInput {
        document_id: id,
        expires_at: None,
        password: None,
      })
      .await
      .map_err(refused)?;
    let url = guarded(client, share, password).await?;

    let mut touched = attach(client, id, files, &kept).await?;

    for (number, name) in removed {
      client
        .remove_attachment(id, number)
        .await
        .map_err(|why| refused(format!("document {id} stands, but {name} is not removed: {why}")))?;
      touched.push(format!("attachment {number}: {name} removed"));
    }

    return Ok(answered(&document, &url, touched));
  }

  let Some(title) = title else {
    return Err(refused("name its title with --title <words>"));
  };
  let actor = args
    .by
    .clone()
    .or_else(|| client.turn().agent)
    .or_else(|| std::env::var("USER").ok())
    .filter(|name| !name.is_empty())
    .ok_or_else(|| {
      refused("no one files it: name --by <name>, or run it in a turn (BMO_TURN_AGENT) or as a user (USER)")
    })?;
  let published = client
    .publish(&DocumentInput {
      kind: kind.to_owned(),
      title: title.to_owned(),
      body,
      html,
      scope: args.chat.map(|room| room.to_string()),
      actor_name: actor,
      labels: Labels::default(),
      description: None,
    })
    .await
    .map_err(refused)?;

  let url = guarded(client, published.share, password).await?;
  let attached = attach(client, published.document.id, files, &HashMap::new()).await?;

  Ok(answered(&published.document, &url, attached))
}
