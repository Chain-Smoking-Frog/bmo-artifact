//! Readings (`docs/artifact.md`, "Readings"): a token opening one document's attachments to the page the
//! console's own reader opens, which is the document's number, the second the reading ends and the second it was
//! issued, signed with the service's key (`crate::signing`). A token signed before the issue second was carried is
//! the legacy kind and stays without it.

use crate::signing::{Issue, NoServiceToken, SigningKey};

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

  /// The token a service of the release before the issue second was carried would have issued, kept to stand for the
  /// readings people still hold.
  pub fn issue_legacy(&self, document: i64, now: i64) -> String {
    self.0.seal(&[document.to_be_bytes(), (now + READING_SECONDS).to_be_bytes()].concat())
  }

  /// The document a token opens at `now` and how it was issued, none where its signature does not hold, its claims do
  /// not read or its time has passed.
  pub fn opened(&self, token: &str, now: i64) -> Option<(i64, Issue)> {
    let opened = self.0.open(token)?;
    let document = i64::from_be_bytes(opened.get(..8)?.try_into().ok()?);
    let until = i64::from_be_bytes(opened.get(8..16)?.try_into().ok()?);
    let issue = match opened.get(16..) {
      Some([]) => Issue::Legacy,
      Some(issued) => Issue::Tracked(i64::from_be_bytes(issued.try_into().ok()?)),
      None => return None,
    };

    (now < until).then_some((document, issue))
  }
}

/// Now, in epoch seconds.
pub fn now_seconds() -> i64 {
  chrono::Utc::now().timestamp()
}
