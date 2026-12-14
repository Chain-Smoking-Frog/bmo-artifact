//! Which documents a reader reads, as conditions on a document's row and as what one document holds for it
//! (`docs/artifact.md`, "Owners"; `docs/api.md`, "Readers"): for an owner, the documents the account service answers
//! it views and edits, listed or every one; for a call naming no owner, the documents a live share link opens.

use sea_orm::ConnectionTrait;

use super::documents::LEFT_A_DOCUMENT;
use super::one;
use crate::plumbing::refusal::Refusal;
use crate::relations::Held;
/// What owns a document: an account by its key, or an organisation unit by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner<'a> {
  Account(&'a str),
  Unit(i64),
}

impl<'a> Owner<'a> {
  /// The owning account's key, none for a unit.
  pub fn account(self) -> Option<&'a str> {
    match self {
      Self::Account(key) => Some(key),
      Self::Unit(_) => None,
    }
  }

  /// The owning unit's number, none for an account.
  pub fn unit(self) -> Option<i64> {
    match self {
      Self::Account(_) => None,
      Self::Unit(unit) => Some(unit),
    }
  }

  /// The owner a row keeps in its two columns, none where it keeps neither.
  pub fn of_columns(account: Option<&'a str>, unit: Option<i64>) -> Option<Self> {
    account.map(Self::Account).or(unit.map(Self::Unit))
  }
}

/// A reader as the document tables are read for it.
#[derive(Clone, Copy, Debug)]
pub enum Reader<'a> {
  /// An account or a unit, by the documents the account service answers it views and edits.
  Holding { reads: &'a Held, edits: &'a Held },
  /// A call naming no owner where no account service is named, which reads what a live share link's row opens.
  Linked,
}

// The condition a document's row, `d`, meets where it is among `held`. The numbers are whole numbers read from the
// account service's answer, so they are written into the statement.
fn among(held: &Held) -> String {
  match held {
    Held::Every => "TRUE".to_owned(),
    Held::Listed(ids) if ids.is_empty() => "FALSE".to_owned(),
    Held::Listed(ids) => {
      let ids = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

      format!(r#"d."id" IN ({ids})"#)
    }
  }
}

impl Reader<'_> {
  /// The condition a document's row, `d`, meets where this reader reads it.
  pub fn reads(&self) -> String {
    match self {
      Self::Holding { reads, edits } => format!("({} OR {})", among(reads), among(edits)),
      Self::Linked => LINKED.to_owned(),
    }
  }

  /// The permission this reader reads a document's row, `d`, under, as a column read beside it: null where it edits
  /// the document, else `read`.
  pub fn permission(&self) -> String {
    match self {
      Self::Holding { edits, .. } => format!("CASE WHEN {} THEN NULL ELSE 'read' END", among(edits)),
      Self::Linked => "'read'".to_owned(),
    }
  }
}

// The condition a document's row, `d`, meets where a live share link with no password opens it: one with no end, or
// whose end, in epoch seconds, is still to come. A link whose time has passed is no live link, swept or not, and a
// link with a password opens nothing to a call naming no owner.
const LINKED: &str = r#"EXISTS (SELECT 1 FROM "web_search_shares" l WHERE l."search_id" = d."id"
  AND l."password_hash" IS NULL
  AND (l."expires_at" IS NULL OR l."expires_at" > FLOOR(EXTRACT(EPOCH FROM now()))::bigint))"#;

/// Whether a live share link with no password opens one document; none where the document does not stand or its row left no
/// document.
pub async fn linked(db: &impl ConnectionTrait, id: i64) -> Result<Option<bool>, Refusal> {
  let Some(row) = one(
    db,
    &format!(r#"SELECT {LINKED} AS "linked" FROM "searches" d WHERE d."id" = $1 AND {LEFT_A_DOCUMENT}"#),
    vec![id.into()],
  )
  .await?
  else {
    return Ok(None);
  };

  Ok(Some(row.try_get("", "linked")?))
}
