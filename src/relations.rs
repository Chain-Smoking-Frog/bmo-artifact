//! The relations that decide who reaches a document, kept in the account service (`docs/artifact.md`, "Owners"):
//! each pass writes the relations the documents call for and were not written yet, and removes those written that no
//! document calls for any longer. A pass runs before every decision that asks the account service, so a filing, a
//! share or a document let go counts from the next call on, and the first pass writes the relations of every
//! document filed before them. Passes run one at a time.

use futures_util::{TryStreamExt, stream};

use crate::plumbing::http::{Refused, Standing};
use crate::store::relations::{self, Tuple};
use bmo_web_client::Relation;

pub use crate::store::relations::{KIND, document_of, object};

/// The object whose `admin` relation is the platform administrator's standing.
pub const PLATFORM: &str = "platform:root";

/// How many relations a pass writes or removes at once.
const AT_ONCE: usize = 8;

fn relation_of(tuple: &Tuple) -> Relation {
  Relation {
    subject: tuple.subject.clone(),
    relation: tuple.relation.clone(),
    object: tuple.object.clone(),
    expires_at: tuple.expires_at,
  }
}

/// One pass: the relations missing written and the stale ones removed, each kept or forgotten as it is done. Nothing
/// is done where no account service is named; a decision asking it is refused on its own.
pub async fn settle(standing: &Standing) -> Result<(), Refused> {
  if !standing.accounts.named() {
    return Ok(());
  }

  let _pass = standing.relations.lock().await;
  let db = standing.db().await?;
  let accounts = &standing.accounts;

  stream::iter(relations::missing(db).await?.into_iter().map(Ok))
    .try_for_each_concurrent(AT_ONCE, |tuple| async move {
      accounts.write_relation(&relation_of(&tuple)).await?;
      relations::written(db, &tuple).await
    })
    .await?;

  stream::iter(relations::stale(db).await?.into_iter().map(Ok))
    .try_for_each_concurrent(AT_ONCE, |tuple| async move {
      accounts.remove_relation(&relation_of(&tuple)).await?;
      relations::removed(db, &tuple).await
    })
    .await?;

  Ok(())
}

/// The documents a subject holds `relation` on: every document, or those listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
  Every,
  Listed(Vec<i64>),
}

/// The documents `subject` holds `relation` on, as the account service answers them.
pub async fn held(standing: &Standing, subject: &str, relation: &str) -> Result<Held, Refused> {
  let answer = standing.accounts.held(subject, relation, KIND).await?;

  if answer.every {
    return Ok(Held::Every);
  }

  Ok(Held::Listed(answer.objects.iter().filter_map(|object| document_of(object)).collect()))
}

/// Whether `subject` holds each relation asked on the object named, in the order asked.
pub async fn holds(
  standing: &Standing,
  subject: &str,
  asked: &[(&str, &str)],
) -> Result<Vec<bool>, Refused> {
  let checks = asked
    .iter()
    .map(|(relation, object)| Relation {
      subject: subject.to_owned(),
      relation: (*relation).to_owned(),
      object: (*object).to_owned(),
      expires_at: None,
    })
    .collect();

  Ok(standing.accounts.holds(checks).await?)
}
