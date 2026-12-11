//! A token the service hands out and reads back itself: what it opens, then a signature over it, written in
//! URL-safe base64. Nothing of a token is kept; the key is drawn from the service's token, so a token outlives a
//! restart, and each use draws its own key under its own purpose. With no service token there is no key, and
//! the service does not stand.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

// How many bytes of the signature a token carries.
const SIGNATURE_BYTES: usize = 16;

/// Why no key could be drawn: the settings name no service token (`server.token`).
#[derive(Debug, thiserror::Error)]
#[error(
  "server.token is not set, so no token the service hands out can be signed; set the service's token"
)]
pub struct NoServiceToken;

/// How a signed token stands with the account service (`docs/artifact.md`, "Links"): a token of this release carries
/// the second it was issued, signed with the rest, and is a link the account service holds; one signed before the
/// release judged tokens by links carries no such claim and is judged by its signature and its end alone, until it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
  /// Signed before links were written for tokens: no claim of the second it was issued.
  Legacy,
  /// Issued at this second, in epoch seconds, with its link written.
  Tracked(i64),
}

/// The key one kind of token is signed with.
#[derive(Clone)]
pub struct SigningKey([u8; 32]);

impl std::fmt::Debug for SigningKey {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str("SigningKey")
  }
}

impl SigningKey {
  /// The key for tokens of `purpose` on a service whose token is `token`, drawn from that token; an empty token
  /// draws none.
  pub fn of(token: &str, purpose: &[u8]) -> Result<Self, NoServiceToken> {
    if token.is_empty() {
      return Err(NoServiceToken);
    }

    Ok(Self(
      Sha256::new().chain_update(purpose).chain_update(token.as_bytes()).finalize().into(),
    ))
  }

  fn mac(&self) -> Hmac<Sha256> {
    Hmac::<Sha256>::new_from_slice(&self.0).expect("a key of any length")
  }

  /// The token carrying `opened`.
  pub fn seal(&self, opened: &[u8]) -> String {
    let mut mac = self.mac();

    mac.update(opened);

    let signature = mac.finalize().into_bytes();
    let mut token = opened.to_vec();

    token.extend_from_slice(&signature[..SIGNATURE_BYTES]);

    URL_SAFE_NO_PAD.encode(token)
  }

  /// What a token carries, none where it does not read or its signature does not hold.
  pub fn open(&self, token: &str) -> Option<Vec<u8>> {
    let mut bytes = URL_SAFE_NO_PAD.decode(token).ok()?;
    let split = bytes.len().checked_sub(SIGNATURE_BYTES)?;
    let signature = bytes.split_off(split);
    let mut mac = self.mac();

    mac.update(&bytes);
    mac.verify_truncated_left(&signature).ok()?;

    Some(bytes)
  }
}
