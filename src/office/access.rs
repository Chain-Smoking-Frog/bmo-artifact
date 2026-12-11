//! The token that opens one kept file to the engine for one reader: the document, the file, the account or the unit
//! it acts for, whether it may change the file, the second it ends and the second it was issued, sealed with the
//! service's key (`crate::signing`). The engine hands it back on every call it makes for the file.

use serde::{Deserialize, Serialize};

use crate::signing::{Issue, NoServiceToken, SigningKey};

/// How long a token lasts, in seconds: ten hours, a working day at one file.
pub const ACCESS_SECONDS: i64 = 10 * 60 * 60;

/// What a token opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
  #[serde(rename = "d")]
  pub document: i64,
  #[serde(rename = "a")]
  pub attachment: i64,
  /// The account key the reader read for; empty for a unit.
  #[serde(rename = "k")]
  pub key: String,
  /// The unit the reader read for, where it is a unit and no account.
  #[serde(rename = "o", default, skip_serializing_if = "Option::is_none")]
  pub unit: Option<i64>,
  /// The name the engine shows for the reader, where one was given.
  #[serde(rename = "n", default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  /// Whether it changes the file.
  #[serde(rename = "w")]
  pub write: bool,
  /// The second it ends, in epoch seconds.
  #[serde(rename = "u")]
  pub until: i64,
  /// The second it was issued, in epoch seconds: none on a token signed before links were written for tokens, the
  /// legacy kind (`Issue`).
  #[serde(rename = "i", default, skip_serializing_if = "Option::is_none")]
  pub issued: Option<i64>,
}

impl Access {
  /// How this token stands with the account service.
  pub fn issue(&self) -> Issue {
    self.issued.map_or(Issue::Legacy, Issue::Tracked)
  }

  /// Who the engine is told reads the file: the account, else the unit, by a name of its own.
  pub fn user_id(&self) -> String {
    match self.unit {
      Some(unit) if self.key.is_empty() => format!("unit-{unit}"),
      _ => self.key.clone(),
    }
  }
}

/// The key office tokens are signed with.
#[derive(Clone, Debug)]
pub struct AccessKey(SigningKey);

impl AccessKey {
  /// The key for a service whose token is `token`.
  pub fn of(token: &str) -> Result<Self, NoServiceToken> {
    SigningKey::of(token, b"office:").map(Self)
  }

  /// The token carrying `access`.
  pub fn issue(&self, access: &Access) -> String {
    self.0.seal(&serde_json::to_vec(access).unwrap_or_default())
  }

  /// What a token opens at `now`, none where its signature does not hold or its time has passed.
  pub fn opened(&self, token: &str, now: i64) -> Option<Access> {
    let access: Access = serde_json::from_slice(&self.0.open(token)?).ok()?;

    (now < access.until).then_some(access)
  }
}
