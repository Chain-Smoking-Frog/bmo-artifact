//! A share link's password (`docs/artifact.md`, "Share links"): the hash it is kept as and the second it was set,
//! both empty for a link with none.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20261216_000001_share_passwords";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("share_passwords.sql")).await?;
    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "the links' passwords are not undone: a link with one would open to anybody".into(),
    ))
  }
}
