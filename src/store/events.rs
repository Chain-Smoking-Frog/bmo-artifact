//! The service's events, as rows of `events` (`docs/api.md`, "Events"): each kept with the scope of the
//! member it is about, so a reader narrows by scope, and swept once it is older than the window.

use sea_orm::ConnectionTrait;
use serde_json::Value;

use super::{all, now_ms, one, page, run};
use crate::plumbing::refusal::Refusal;
use crate::wire::Event;

/// How long an event is kept: a week.
pub const WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// An event kept: its kind, the scope of the member it is about and the member. The event as it is read.
pub async fn keep<C: ConnectionTrait>(
  db: &C,
  kind: &str,
  scope: Option<&str>,
  data: &Value,
) -> Result<Event, Refusal> {
  let at = now_ms();
  let id: i64 = one(
    db,
    r#"INSERT INTO "events" ("kind", "at", "scope", "data") VALUES ($1, $2, $3, $4::jsonb) RETURNING "id""#,
    vec![kind.into(), at.into(), scope.map(str::to_owned).into(), data.to_string().into()],
  )
  .await?
  .ok_or_else(|| Refusal::failed("the event was not kept"))?
  .try_get("", "id")?;

  Ok(Event {
    id,
    kind: kind.to_owned(),
    at,
    data: data.clone(),
  })
}

/// The events older than the window, swept.
pub async fn sweep<C: ConnectionTrait>(db: &C) -> Result<(), Refusal> {
  run(db, r#"DELETE FROM "events" WHERE "at" < $1"#, vec![(now_ms() - WINDOW_MS).into()])
    .await
    .map(drop)
}

/// The oldest event still kept, none where none is.
pub async fn oldest<C: ConnectionTrait>(db: &C) -> Result<Option<i64>, Refusal> {
  Ok(
    one(db, r#"SELECT MIN("id") AS "id" FROM "events""#, Vec::new())
      .await?
      .and_then(|row| row.try_get("", "id").ok()),
  )
}

/// The newest event kept, none where none is.
pub async fn newest<C: ConnectionTrait>(db: &C) -> Result<Option<i64>, Refusal> {
  Ok(
    one(db, r#"SELECT MAX("id") AS "id" FROM "events""#, Vec::new())
      .await?
      .and_then(|row| row.try_get("", "id").ok()),
  )
}

/// The events after `after`, oldest first, of the kinds named where any are and under the scope named where
/// one is, at most `limit`; and whether more stand past them.
pub async fn after<C: ConnectionTrait>(
  db: &C,
  after: i64,
  kinds: &[String],
  scope: Option<&str>,
  limit: i64,
) -> Result<(Vec<Event>, bool), Refusal> {
  let rows = all(
    db,
    r#"SELECT "id", "kind", "at", "data"::text AS "data" FROM "events"
        WHERE "id" > $1 AND ($2::text = '' OR "kind" = ANY(string_to_array($2::text, ',')))
          AND ($3::text IS NULL OR "scope" = $3)
        ORDER BY "id" LIMIT $4"#,
    vec![
      after.into(),
      kinds.join(",").into(),
      scope.map(str::to_owned).into(),
      (limit + 1).into(),
    ],
  )
  .await?;

  paged(&rows, limit)
}

/// The events after `after` about one document, oldest first, at most `limit`; and whether more stand past them.
/// `fields` names, for each kind that is about one document, the field of its data that holds the document's
/// number.
pub async fn of_document<C: ConnectionTrait>(
  db: &C,
  after: i64,
  document: i64,
  fields: &[(&str, &str)],
  limit: i64,
) -> Result<(Vec<Event>, bool), Refusal> {
  let fields: Value = fields
    .iter()
    .map(|(kind, field)| serde_json::json!({ "kind": kind, "field": field }))
    .collect();
  let rows = all(
    db,
    r#"SELECT e."id", e."kind", e."at", e."data"::text AS "data" FROM "events" e
        WHERE e."id" > $1
          AND EXISTS (SELECT 1 FROM jsonb_to_recordset($2::text::jsonb) AS f("kind" text, "field" text)
                       WHERE f."kind" = e."kind" AND e."data" ->> f."field" = $3::bigint::text)
        ORDER BY e."id" LIMIT $4"#,
    vec![after.into(), fields.to_string().into(), document.into(), (limit + 1).into()],
  )
  .await?;

  paged(&rows, limit)
}

// Rows of events read as a page of at most `limit`, and whether more stood past it.
fn paged(rows: &[sea_orm::QueryResult], limit: i64) -> Result<(Vec<Event>, bool), Refusal> {
  let events = rows
    .iter()
    .map(|row| {
      let data: String = row.try_get("", "data")?;
      let id: i64 = row.try_get("", "id")?;

      Ok(Event {
        id,
        kind: row.try_get("", "kind")?,
        at: row.try_get("", "at")?,
        data: serde_json::from_str(&data)
          .map_err(|why| Refusal::failed(format!("event {id} keeps data that is no JSON: {why}")))?,
      })
    })
    .collect::<Result<Vec<_>, Refusal>>()?;
  Ok(page(events, limit))
}
