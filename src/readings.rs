//! Readings (`docs/artifact.md`, "Readings"): a token opening one document's attachments to the page the
//! console's own reader opens, which is the document's number, the second the reading ends and the second it was
//! issued, signed with the service's key (`crate::signing`).

use crate::signing::{NoServiceToken, SigningKey};

/// How long a reading lasts, in seconds: twelve hours.
pub const READING_SECONDS: i64 = 12 * 60 * 60;

/// The key reading tokens are signed with.
#[derive(Clone, Debug)]
pub struct ReadingKey(SigningKey);

impl ReadingKey {
  /// The key for a service whose token is `token`.
  pub fn of(token: &str) -> Result<Self, NoServiceToken> {
    SigningKey::of(token, b"reading:").map(Self)
  }

  /// The token opening `document` from `now`, in epoch seconds, for a reading's length, carrying `now` as the second
  /// it was issued.
  pub fn issue(&self, document: i64, now: i64) -> String {
    self
      .0
      .seal(&[document.to_be_bytes(), (now + READING_SECONDS).to_be_bytes(), now.to_be_bytes()].concat())
  }

  /// The document a token opens at `now`, none where its signature does not hold, its claims do not read or
  /// its time has passed.
  pub fn opened(&self, token: &str, now: i64) -> Option<i64> {
    let opened: [u8; 24] = self.0.open(token)?.try_into().ok()?;
    let document = i64::from_be_bytes(opened[..8].try_into().ok()?);
    let until = i64::from_be_bytes(opened[8..16].try_into().ok()?);

    (now < until).then_some(document)
  }
}

/// Now, in epoch seconds.
pub fn now_seconds() -> i64 {
  chrono::Utc::now().timestamp()
}
