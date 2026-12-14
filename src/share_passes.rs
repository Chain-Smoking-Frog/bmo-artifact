//! A share link's password (`docs/artifact.md`, "Share links"): kept as the argon2id hash of it, in its PHC
//! string, and checked against that hash, each off the async threads since both are slow on purpose.

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};

use crate::Refusal;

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
