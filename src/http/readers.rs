//! Who a call reads for, and which documents that reader reaches (`docs/api.md`, "Readers"; `docs/artifact.md`,
//! "Owners"): an account or a unit reaches a document as far as the account service's relations say, wholly where it
//! edits it and to read alone where it views it; a call naming no owner reads alone the documents a live share link
//! opens and files and changes nothing. The relations the documents call for are written before each decision.

use bmo_console_face::OWNER_KEY_HEADER;

use super::documents::{self, document};
use crate::Refusal;
use crate::links;
use crate::plumbing::http::{Call, Credential, Refused, Standing};
use crate::relations::{self, Held, PLATFORM};
use crate::store::documents as rows;
use crate::store::reach::{self, Owner};
use crate::store::shares;
use crate::wire::{OWNER_UNIT_HEADER, Permission};

/// Who a call reads for. A caller on the service's side below is one holding the service's token, or the key of a
/// unit holding a relation on the documents (`Credential::Service`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reader {
  /// The account a call names in its owner key: the console relaying for any reader, or a caller on the service's
  /// side acting for one.
  Account(AccountReader),
  /// The organisation unit a caller on the service's side names in `Owner-Unit`, by its number.
  Unit(i64),
  /// A caller on the service's side that names no owner: it reads what a live share link opens alone.
  Keyless,
}

/// An account a call reads for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountReader {
  /// Its account key, empty where the console's call names none.
  pub key: String,
}

/// How far a reader reaches one document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
  /// Wholly: it reads, changes and shares it.
  Whole,
  /// To read alone, under a permission: through a share or a share link.
  Shared(Permission),
}

impl Reach {
  /// The permission a document is answered with for a reader of this reach: none where it reaches it wholly.
  pub fn permission(self) -> Option<Permission> {
    match self {
      Self::Whole => None,
      Self::Shared(permission) => Some(permission),
    }
  }
}

/// A reader as a list is read for it: the documents the account service answered it views and edits for one call
/// (for a call naming no owner, the documents whose link it answered holds `viewer`), or, where no account service is
/// named, the documents a live link opens by the rows alone.
pub enum Listing {
  Holding { reads: Held, edits: Held },
  Linked,
}

impl Listing {
  /// The reader as the document tables are read for it.
  pub fn reader(&self) -> reach::Reader<'_> {
    match self {
      Self::Holding { reads, edits } => reach::Reader::Holding { reads, edits },
      Self::Linked => reach::Reader::Linked,
    }
  }
}

/// What a call naming no owner is refused with where it files or changes.
pub fn no_owner() -> Refused {
  Refusal::forbidden(
    "the call names no owner: name the account it acts for in Owner-Key or the unit in Owner-Unit; a call naming \
     neither reads only what a share link opens and files and changes nothing",
  )
  .into()
}

impl Reader {
  /// The reader a call reads for. A caller on the service's side reads for the account its owner key names, else
  /// for the unit `Owner-Unit` names, else for no owner, and is refused where it names both or a unit that is no
  /// positive whole number; the console always reads for the account its owner key names, and never for a unit.
  pub fn of(call: &Call) -> Result<Self, Refused> {
    let key = call.header(OWNER_KEY_HEADER).filter(|key| !key.is_empty());

    if let Some(key) = &key
      && !key.bytes().all(|byte| byte.is_ascii_digit())
    {
      return Err(Refused::bad(format!(
        "{OWNER_KEY_HEADER} is an account's number, a whole number, not {key:?}"
      )));
    }

    let console = call.request.extensions().get::<Credential>() == Some(&Credential::Console);

    if console {
      return Ok(Self::Account(AccountReader {
        key: key.unwrap_or_default(),
      }));
    }

    let unit = call.header(OWNER_UNIT_HEADER).filter(|unit| !unit.trim().is_empty());

    match (key, unit) {
      (Some(_), Some(_)) => Err(Refused::bad(format!(
        "a call names the account it acts for in {OWNER_KEY_HEADER} or the unit in {OWNER_UNIT_HEADER}, never both"
      ))),
      (Some(key), None) => Ok(Self::Account(AccountReader { key })),
      (None, Some(unit)) => match unit.trim().parse::<i64>() {
        Ok(unit) if unit > 0 => Ok(Self::Unit(unit)),
        _ => Err(Refused::bad(format!(
          "{OWNER_UNIT_HEADER} is a unit's number, a positive whole number, not {unit:?}"
        ))),
      },
      (None, None) => Ok(Self::Keyless),
    }
  }

  /// The account key this reader is read for in the document tables; empty for a reader that is no account.
  pub fn key(&self) -> &str {
    match self {
      Self::Account(account) => &account.key,
      Self::Unit(_) | Self::Keyless => "",
    }
  }

  /// The owner a document this reader files is owned by; refused where the reader names none.
  pub fn owner(&self) -> Result<Owner<'_>, Refused> {
    match self {
      Self::Account(account) if !account.key.is_empty() => Ok(Owner::Account(&account.key)),
      Self::Unit(unit) => Ok(Owner::Unit(*unit)),
      Self::Account(_) | Self::Keyless => Err(no_owner()),
    }
  }

  /// The subject the account service decides this reader's reach for: `user:<key>` for an account, `unit:<number>`
  /// for a unit, none for a reader naming no owner.
  pub fn subject(&self) -> Option<String> {
    match self {
      Self::Account(account) if !account.key.is_empty() => Some(format!("user:{}", account.key)),
      Self::Unit(unit) => Some(format!("unit:{unit}")),
      Self::Account(_) | Self::Keyless => None,
    }
  }

  /// Whether the account service answers that this reader holds `admin` on the platform; no for a reader naming no
  /// owner, which is not asked.
  pub async fn holds_platform(&self, standing: &Standing) -> Result<bool, Refused> {
    let Some(subject) = self.subject() else {
      return Ok(false);
    };

    Ok(relations::holds(standing, &subject, &[("admin", PLATFORM)]).await?.first() == Some(&true))
  }

  /// Refused where this reader does not hold `admin` on the platform, on a route that reaches every document: a call
  /// naming no owner as such, any other reader as forbidden.
  pub async fn administers(&self, standing: &Standing) -> Result<(), Refused> {
    if *self == Self::Keyless {
      return Err(no_owner());
    }

    if self.holds_platform(standing).await? {
      return Ok(());
    }

    Err(Refusal::forbidden("only an account holding admin on the platform reaches this route").into())
  }

  /// What a list is read for: for an owner the documents the account service answers it views and edits, both asked
  /// at once after the relations are written; for a call naming no owner the documents whose live link the account
  /// service answers holds `viewer` on them, each to read alone. Where no account service is named, a call naming no
  /// owner reads the documents a live link opens by the rows alone.
  pub async fn listing(&self, standing: &Standing) -> Result<Listing, Refused> {
    let Some(subject) = self.subject() else {
      return match self {
        Self::Keyless if !standing.accounts.named() => Ok(Listing::Linked),
        Self::Keyless => {
          relations::settle(standing).await?;

          Ok(Listing::Holding {
            reads: Held::Listed(links::opened(standing).await?),
            edits: Held::Listed(Vec::new()),
          })
        }
        _ => Ok(Listing::Holding {
          reads: Held::Listed(Vec::new()),
          edits: Held::Listed(Vec::new()),
        }),
      };
    };

    relations::settle(standing).await?;

    let (reads, edits) = tokio::try_join!(
      relations::held(standing, &subject, "viewer"),
      relations::held(standing, &subject, "editor"),
    )?;

    Ok(Listing::Holding { reads, edits })
  }

  /// How far this reader reaches one document; a document it does not read is refused as one that does not stand.
  /// An owner reaches it wholly where the account service answers it edits it and to read alone where it views it;
  /// a call naming no owner reads it where a live link opens it.
  pub async fn reach(&self, standing: &Standing, id: i64) -> Result<Reach, Refused> {
    let linked = reach::linked(standing.db().await?, id).await?.ok_or_else(|| documents::absent(id))?;

    let Some(subject) = self.subject() else {
      return match self {
        Self::Keyless if linked => Self::linked(standing, id).await,
        _ => Err(documents::absent(id)),
      };
    };

    relations::settle(standing).await?;

    let object = relations::object(id);
    let holds = relations::holds(standing, &subject, &[("editor", &object), ("viewer", &object)]).await?;

    match holds.as_slice() {
      [true, _] => Ok(Reach::Whole),
      [false, true] => Ok(Reach::Shared(Permission::Read)),
      _ => Err(documents::absent(id)),
    }
  }

  // A call naming no owner reads a document its live link opens as that link is judged: the account service answers
  // that the link holds `viewer` on it, the relation written first where it is not yet. A document whose link the
  // account service does not answer for, or a link with a password guards, is one that does not stand.
  async fn linked(standing: &Standing, id: i64) -> Result<Reach, Refused> {
    let link = shares::of_document(standing.db().await?, id)
      .await?
      .filter(|link| link.password_hash.is_none())
      .ok_or_else(|| documents::absent(id))?;

    relations::settle(standing).await?;

    if links::holds(standing, &link.token, "viewer", id).await? {
      Ok(Reach::Shared(Permission::Read))
    } else {
      Err(documents::absent(id))
    }
  }

  /// Refused where this reader does not reach one document wholly: one it reads alone is forbidden, one it does
  /// not read refused as one that does not stand. A call naming no owner is refused before the document is asked.
  pub async fn keeps(&self, standing: &Standing, id: i64) -> Result<(), Refused> {
    if *self == Self::Keyless {
      return Err(no_owner());
    }

    match self.reach(standing, id).await? {
      Reach::Whole => Ok(()),
      Reach::Shared(_) => Err(
        Refusal::forbidden(format!(
          "this reader reads document {id} alone; only one who edits it changes or shares it"
        ))
        .into(),
      ),
    }
  }

  /// The document as this reader reads it, with the permission it reads it under where it reads it alone; a
  /// document it does not read reads to it as one that does not stand.
  pub async fn document(&self, standing: &Standing, id: i64) -> Result<rows::Row, Refused> {
    let reach = self.reach(standing, id).await?;
    let mut row = document(standing, id).await?;

    row.document.permission = reach.permission();

    Ok(row)
  }
}

/// The document the path's `documentId` names, as the call's reader reaches it.
pub async fn reached(call: &mut Call) -> Result<i64, Refused> {
  let id = call.path_id("documentId").await?;

  Reader::of(call)?.reach(call.standing(), id).await?;

  Ok(id)
}

/// The document the path's `documentId` names, which the call's reader reaches wholly.
pub async fn kept(call: &mut Call) -> Result<i64, Refused> {
  let id = call.path_id("documentId").await?;

  Reader::of(call)?.keeps(call.standing(), id).await?;

  Ok(id)
}
