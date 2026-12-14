//! A share link's password (`docs/artifact.md`, "Share links"): kept as the argon2id hash of it, in its PHC
//! string, and checked against that hash, each off the async threads since both are slow on purpose; the pass the
//! right password is answered with, signed with the service's key (`crate::signing`); and the count of wrong tries
//! that holds a link.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use sha2::{Digest, Sha256};

use crate::Refusal;
use crate::signing::{NoServiceToken, SigningKey};
use crate::store::shares::Link;

/// The fewest characters a password holds.
pub const SHORTEST: usize = 4;
/// The most characters a password holds.
pub const LONGEST: usize = 128;

/// Whether a password is one a link takes: 4 to 128 characters.
pub fn fits(password: &str) -> bool {
  (SHORTEST..=LONGEST).contains(&password.chars().count())
}

/// The hash a password is kept as: argon2id with its default cost, under a salt of its own.
pub async fn hash(password: String) -> Result<String, Refusal> {
  tokio::task::spawn_blocking(move || {
    let salt = SaltString::encode_b64(&rand::random::<[u8; 16]>())
      .map_err(|failure| Refusal::failed(format!("the password's salt was not written: {failure}")))?;

    Argon2::default()
      .hash_password(password.as_bytes(), &salt)
      .map(|hashed| hashed.to_string())
      .map_err(|failure| Refusal::failed(format!("the password was not hashed: {failure}")))
  })
  .await
  .map_err(|failure| Refusal::failed(format!("the password was not hashed: {failure}")))?
}

/// Whether a password is the one a kept hash was made from.
pub async fn verify(password: String, hash: String) -> Result<bool, Refusal> {
  tokio::task::spawn_blocking(move || {
    let kept = PasswordHash::new(&hash)
      .map_err(|failure| Refusal::failed(format!("the link's password hash is unreadable: {failure}")))?;

    Ok(Argon2::default().verify_password(password.as_bytes(), &kept).is_ok())
  })
  .await
  .map_err(|failure| Refusal::failed(format!("the password was not checked: {failure}")))?
}

/// How long a pass lasts, in seconds: twelve hours.
pub const PASS_SECONDS: i64 = 12 * 60 * 60;

/// How many wrong passwords in a row a link takes before it is held.
pub const WRONG_IN_A_ROW: u32 = 5;
/// The first wait a held link asks, in seconds.
pub const FIRST_WAIT: i64 = 30;
/// The longest wait a held link asks, in seconds.
pub const LONGEST_WAIT: i64 = 15 * 60;

// How many bytes of the digest of the kept hash a pass carries, so a password set anew within the same second
// still leaves the passes of the one before it.
const HASH_TAG_BYTES: usize = 8;

// The digest bytes of a kept hash a pass carries.
fn hash_tag(hash: &str) -> [u8; HASH_TAG_BYTES] {
  let digest = Sha256::digest(hash.as_bytes());
  let mut tag = [0; HASH_TAG_BYTES];

  tag.copy_from_slice(&digest[..HASH_TAG_BYTES]);
  tag
}

/// The key passes are signed with.
#[derive(Clone, Debug)]
pub struct PassKey(SigningKey);

/// What a pass carries once its signature holds: the link it was issued for, the password it was issued under and
/// the second it ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
  pub token: String,
  set_at: i64,
  hash: [u8; HASH_TAG_BYTES],
  until: i64,
}

impl Pass {
  /// Whether the pass opens `link` at `now`, in epoch seconds: the link it was issued for, still guarded by the
  /// password it was issued under, and its time not passed.
  pub fn holds(&self, link: &Link, now: i64) -> bool {
    link.token == self.token
      && link.password_set_at == Some(self.set_at)
      && link.password_hash.as_deref().map(hash_tag) == Some(self.hash)
      && now < self.until
  }
}

impl PassKey {
  /// The key for a service whose token is `token`.
  pub fn of(token: &str) -> Result<Self, NoServiceToken> {
    SigningKey::of(token, b"share-pass:").map(Self)
  }

  /// The pass to `link` from `now`, in epoch seconds, for a pass's length, and the second it ends; none where the
  /// link has no password.
  pub fn issue(&self, link: &Link, now: i64) -> Option<(String, i64)> {
    let (Some(hash), Some(set_at)) = (link.password_hash.as_deref(), link.password_set_at) else {
      return None;
    };
    let until = now + PASS_SECONDS;
    let sealed = [
      set_at.to_be_bytes().as_slice(),
      &until.to_be_bytes(),
      &hash_tag(hash),
      link.token.as_bytes(),
    ]
    .concat();

    Some((self.0.seal(&sealed), until))
  }

  /// What a pass carries, none where it is not one this key signed.
  pub fn opened(&self, pass: &str) -> Option<Pass> {
    let opened = self.0.open(pass)?;
    let set_at = i64::from_be_bytes(opened.get(..8)?.try_into().ok()?);
    let until = i64::from_be_bytes(opened.get(8..16)?.try_into().ok()?);
    let hash = opened.get(16..16 + HASH_TAG_BYTES)?.try_into().ok()?;
    let token = String::from_utf8(opened.get(16 + HASH_TAG_BYTES..)?.to_vec()).ok()?;

    Some(Pass {
      token,
      set_at,
      hash,
      until,
    })
  }
}

// The wrong passwords in a row one link has taken, and the second it is held until.
#[derive(Clone, Copy, Debug, Default)]
struct Tries {
  wrong: u32,
  held_until: i64,
}

/// The tries at each link's password, kept in memory: after five wrong in a row the link is held, thirty seconds
/// at first and twice as long with each further wrong one, fifteen minutes at most, and the right one clears it.
#[derive(Debug, Default)]
pub struct Attempts(Mutex<HashMap<String, Tries>>);

impl Attempts {
  /// A try at `token`'s password begun at `now`, in epoch seconds, and counted as wrong until `right` clears it, so
  /// tries made at once are held as they are counted: the seconds left where the link is held.
  pub fn begin(&self, token: &str, now: i64) -> Result<(), i64> {
    let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
    let tries = kept.entry(token.to_owned()).or_default();

    if now < tries.held_until {
      return Err(tries.held_until - now);
    }

    tries.wrong += 1;

    if tries.wrong >= WRONG_IN_A_ROW {
      let doubled = 2_i64.saturating_pow(tries.wrong - WRONG_IN_A_ROW);

      tries.held_until = now + FIRST_WAIT.saturating_mul(doubled).min(LONGEST_WAIT);
    }

    Ok(())
  }

  /// The right password given for `token`: its count cleared.
  pub fn right(&self, token: &str) {
    self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(token);
  }
}
