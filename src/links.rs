//! A link is judged by the account service (`docs/artifact.md`, "Links"): a share link, a reading and an office
//! access token are each the subject `link:<sha256 of the token, in lowercase hex>`, written with `viewer`, or
//! `editor` for a token that changes the file, on the one document it opens, ending where the token ends. A link
//! presented is asked of the account service, never taken from the token's own signature or row alone.

use bmo_web_client::Relation;
use sha2::{Digest, Sha256};

use crate::plumbing::http::{Refused, Standing};
use crate::relations::{self, object};

/// The subject a link token is to the account service: `link:` and the digest of the token in lowercase hex.
pub fn subject(token: &str) -> String {
  let digest = Sha256::digest(token.as_bytes());

  format!("link:{}", digest.iter().map(|byte| format!("{byte:02x}")).collect::<String>())
}

/// A token's link written, as `relation` on `document`, ending at `until` in epoch seconds. Nothing is written where
/// no account service is named; one that fails refuses, since a token no one can judge opens nothing.
pub async fn issued(
  standing: &Standing,
  token: &str,
  relation: &str,
  document: i64,
  until: i64,
) -> Result<(), Refused> {
  if !standing.accounts.named() {
    return Ok(());
  }

  standing
    .accounts
    .write_relation(&Relation {
      subject: subject(token),
      relation: relation.to_owned(),
      object: object(document),
      expires_at: Some(until * 1000),
    })
    .await?;

  Ok(())
}

/// Whether the account service answers that a token's link holds `relation` on `document`. Every token is taken
/// where no account service is named; one that does not answer refuses.
pub async fn holds(
  standing: &Standing,
  token: &str,
  relation: &str,
  document: i64,
) -> Result<bool, Refused> {
  if !standing.accounts.named() {
    return Ok(true);
  }

  let object = object(document);

  Ok(relations::holds(standing, &subject(token), &[(relation, &object)]).await?.first() == Some(&true))
}
