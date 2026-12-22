//! The reads of the last seven days, as rows of `artifact_reads` (`docs/artifact.md`, "Reads"): one reader's day on
//! one document, kept once however often the reader opens it that day and moved to its latest opening, the documents
//! most read across them, and the documents one reader read last.

use sea_orm::{ConnectionTrait, Value};

use super::documents::{COLUMNS, LEFT_A_DOCUMENT, row_of};
use super::member_shares::permission_of;
use super::reach::Reader;
use super::{all, now_ms, page, run};
use crate::plumbing::refusal::Refusal;
use crate::wire::{Document, DocumentReads, RecentRead};

/// How many days of reads are kept and counted, today among them.
pub const DAYS: i64 = 7;

const DAY_MS: i64 = 86_400_000;

// The day a moment falls in, counted in whole days of the service clock's UTC from the epoch.
fn day_of(ms: i64) -> i64 {
  ms.div_euclid(DAY_MS)
}

// The first day the reads are counted from.
fn first_day(today: i64) -> i64 {
  today - (DAYS - 1)
}

/// A read of one document kept for one reader today, only moved to now where the reader already read it today;
/// every read older than the days kept let go of.
pub async fn keep<C: ConnectionTrait>(db: &C, id: i64, reader: &str) -> Result<(), Refusal> {
  let now = now_ms();
  let today = day_of(now);

  run(db, r#"DELETE FROM "artifact_reads" WHERE "day" < $1"#, vec![first_day(today).into()]).await?;
  run(
    db,
    r#"INSERT INTO "artifact_reads" ("search_id", "reader", "day", "read_at") VALUES ($1, $2, $3, $4)
       ON CONFLICT ("search_id", "reader", "day") DO UPDATE SET "read_at" = EXCLUDED."read_at""#,
    vec![id.into(), reader.into(), today.into(), now.into()],
  )
  .await
  .map(drop)
}

/// The documents with the most reads in the days counted, the most first and the newest first among equals; at
/// most `limit`, and whether more stand past them. It holds the documents the `reader` reads alone, each with the
/// permission it reads it under where it reads it alone.
pub async fn most_read<C: ConnectionTrait>(
  db: &C,
  limit: i64,
  reader: &Reader<'_>,
) -> Result<(Vec<DocumentReads>, bool), Refusal> {
  let values: Vec<Value> = vec![first_day(day_of(now_ms())).into(), (limit + 1).into()];
  let (reads, permission) = (format!(" AND {}", reader.reads()), reader.permission());
  let rows = all(
    db,
    &format!(
      r#"SELECT {COLUMNS}, {permission} AS "permission", r."reads"
           FROM "searches" d
           JOIN (SELECT "search_id", COUNT(*) AS "reads" FROM "artifact_reads" WHERE "day" >= $1 GROUP BY 1) r
             ON r."search_id" = d."id"
          WHERE {LEFT_A_DOCUMENT}{reads}
          ORDER BY r."reads" DESC, d."id" DESC
          LIMIT $2"#
    ),
    values,
  )
  .await?;
  let items = rows
    .iter()
    .map(|row| -> Result<DocumentReads, Refusal> {
      Ok(DocumentReads {
        document: Document {
          permission: permission_of(row.try_get("", "permission")?),
          ..row_of(row)?.document
        },
        reads: row.try_get("", "reads")?,
      })
    })
    .collect::<Result<Vec<_>, _>>()?;
  Ok(page(items, limit))
}

/// The documents one reader opened in the days counted, the one opened last first and the newest first among equals;
/// at most `limit`, and whether more stand past them. It holds only the documents the `reader` still reads, each
/// with the permission it reads it under where it reads it alone.
pub async fn recent<C: ConnectionTrait>(
  db: &C,
  by: &str,
  limit: i64,
  reader: &Reader<'_>,
) -> Result<(Vec<RecentRead>, bool), Refusal> {
  let values: Vec<Value> = vec![by.into(), first_day(day_of(now_ms())).into(), (limit + 1).into()];
  let (reads, permission) = (format!(" AND {}", reader.reads()), reader.permission());
  let rows = all(
    db,
    &format!(
      r#"SELECT {COLUMNS}, {permission} AS "permission", r."read_at"
           FROM "searches" d
           JOIN (SELECT "search_id", MAX("read_at") AS "read_at" FROM "artifact_reads"
                  WHERE "reader" = $1 AND "day" >= $2 GROUP BY 1) r
             ON r."search_id" = d."id"
          WHERE {LEFT_A_DOCUMENT}{reads}
          ORDER BY r."read_at" DESC, d."id" DESC
          LIMIT $3"#
    ),
    values,
  )
  .await?;
  let items = rows
    .iter()
    .map(|row| -> Result<RecentRead, Refusal> {
      Ok(RecentRead {
        document: Document {
          permission: permission_of(row.try_get("", "permission")?),
          ..row_of(row)?.document
        },
        read_at: row.try_get("", "read_at")?,
      })
    })
    .collect::<Result<Vec<_>, _>>()?;
  Ok(page(items, limit))
}
