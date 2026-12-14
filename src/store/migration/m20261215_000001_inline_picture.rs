//! Whether a page writes a cover picture inside itself (`docs/artifact.md`, "An HTML page"), filled once for the
//! pages already filed from the picture names their words hold.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261215_000001_inline_picture";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("inline_picture.sql")).await?;
    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "the pages' cover pictures are not undone; a later migration changes them".into(),
    ))
  }
}
