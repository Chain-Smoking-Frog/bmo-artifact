//! The relations the documents call for and those this service wrote to the account service
//! (`docs/artifact.md`, "Owners"): a document owned by an account or a unit calls for that owner's `owner` relation,
//! each member or unit it is shared with for a `viewer` relation, and a live share link for a `viewer` relation of
//! the link's own subject, on the document's object. What was written is kept in `artifact_relation_writes`, so the
//! relations still to write and those no longer called for are read as the difference of the two.

use sea_orm::{ConnectionTrait, QueryResult};

use super::documents::LEFT_A_DOCUMENT;
use super::{all, run};
use crate::plumbing::refusal::Refusal;

/// The kind of object a document is to the account service.
pub const KIND: &str = "artifact/document";

/// One relation: a subject, `user:<id>`, `unit:<id>` or `link:<hash>`, holding a relation on an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tuple {
  pub object: String,
  pub relation: String,
  pub subject: String,
  /// The moment the relation ends, in epoch milliseconds; none for one that does not end.
  pub expires_at: Option<i64>,
}

/// The object a document is to the account service.
pub fn object(id: i64) -> String {
  format!("{KIND}:{id}")
}

/// The document an object of the kind names; none for another kind or a name that is no document's number.
pub fn document_of(object: &str) -> Option<i64> {
  object.strip_prefix(KIND)?.strip_prefix(':')?.parse().ok()
}

// Every relation the documents call for, as rows of (object, relation, subject, expires_at). An account is named by
// its number, so a key that is no number names no subject; a link is named by the digest of its token, and only
// while it is live.
fn wanted() -> String {
  format!(
    r#"SELECT '{KIND}:' || d."id" AS "object", 'owner' AS "relation", 'user:' || d."owner" AS "subject",
              NULL::bigint AS "expires_at"
         FROM "searches" d WHERE {LEFT_A_DOCUMENT} AND d."owner" ~ '^[0-9]+$'
       UNION SELECT '{KIND}:' || d."id", 'owner', 'unit:' || d."owner_unit", NULL::bigint
         FROM "searches" d WHERE {LEFT_A_DOCUMENT} AND d."owner_unit" IS NOT NULL
       UNION SELECT '{KIND}:' || d."id", 'viewer', 'user:' || m."user_key", NULL::bigint
         FROM "artifact_member_shares" m JOIN "searches" d ON d."id" = m."search_id"
        WHERE {LEFT_A_DOCUMENT} AND m."user_key" ~ '^[0-9]+$'
       UNION SELECT '{KIND}:' || d."id", 'viewer', 'unit:' || u."unit_id", NULL::bigint
         FROM "artifact_unit_shares" u JOIN "searches" d ON d."id" = u."search_id"
        WHERE {LEFT_A_DOCUMENT}
       UNION SELECT '{KIND}:' || d."id", 'viewer',
                    'link:' || encode(sha256(convert_to(s."share_token", 'UTF8')), 'hex'), s."expires_at" * 1000
         FROM "web_search_shares" s JOIN "searches" d ON d."id" = s."search_id"
        WHERE {LEFT_A_DOCUMENT}
          AND (s."expires_at" IS NULL OR s."expires_at" > EXTRACT(EPOCH FROM now())::bigint)"#
  )
}

const WRITTEN: &str =
  r#"SELECT "object", "relation", "subject", NULL::bigint AS "expires_at" FROM "artifact_relation_writes""#;

fn tuple_of(row: &QueryResult) -> Result<Tuple, Refusal> {
  Ok(Tuple {
    object: row.try_get("", "object")?,
    relation: row.try_get("", "relation")?,
    subject: row.try_get("", "subject")?,
    expires_at: row.try_get("", "expires_at")?,
  })
}

async fn difference(db: &impl ConnectionTrait, sql: String) -> Result<Vec<Tuple>, Refusal> {
  all(db, &sql, Vec::new()).await?.iter().map(tuple_of).collect()
}

/// The relations the documents call for that were not written yet.
pub async fn missing(db: &impl ConnectionTrait) -> Result<Vec<Tuple>, Refusal> {
  // What stands written is told apart by object, relation and subject, never by when it ends.
  difference(
    db,
    format!(
      r#"SELECT w.* FROM ({}) w WHERE NOT EXISTS (
           SELECT 1 FROM "artifact_relation_writes" x
            WHERE x."object" = w."object" AND x."relation" = w."relation" AND x."subject" = w."subject")"#,
      wanted()
    ),
  )
  .await
}

/// The relations written that no document calls for any longer.
pub async fn stale(db: &impl ConnectionTrait) -> Result<Vec<Tuple>, Refusal> {
  difference(
    db,
    format!(
      r#"SELECT x.* FROM ({WRITTEN}) x WHERE NOT EXISTS (
           SELECT 1 FROM ({}) w
            WHERE x."object" = w."object" AND x."relation" = w."relation" AND x."subject" = w."subject")"#,
      wanted()
    ),
  )
  .await
}

/// One relation kept as written.
pub async fn written(db: &impl ConnectionTrait, tuple: &Tuple) -> Result<(), Refusal> {
  run(
    db,
    r#"INSERT INTO "artifact_relation_writes" ("object", "relation", "subject") VALUES ($1, $2, $3)
       ON CONFLICT DO NOTHING"#,
    vec![tuple.object.clone().into(), tuple.relation.clone().into(), tuple.subject.clone().into()],
  )
  .await
  .map(drop)
}

/// One relation no longer kept as written.
pub async fn removed(db: &impl ConnectionTrait, tuple: &Tuple) -> Result<(), Refusal> {
  run(
    db,
    r#"DELETE FROM "artifact_relation_writes" WHERE "object" = $1 AND "relation" = $2 AND "subject" = $3"#,
    vec![tuple.object.clone().into(), tuple.relation.clone().into(), tuple.subject.clone().into()],
  )
  .await
  .map(drop)
}
