//! The platform administrator's deletion of an account or a unit for good (`docs/api.md`, 「Removing an account or
//! a unit」): what the service keeps of it, counted and taken. The documents an account or a unit owns are let go of
//! one by one as `DELETE /documents/{documentId}` lets go of one.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use schemars::generate::SchemaGenerator;

use super::documents::let_go;
use super::readers::Reader;
use super::reads::ReadBy;
use crate::plumbing::http::{Call, ConsoleReach, Refused, Route, Standing, answer};
use crate::plumbing::openapi::{Operation, id_parameter, json_answer, query};
use crate::store::removal;
use crate::wire::{AccountHeld, RemovalCounts, Removed, UnitHeld, UnitRemovalQuery};

const CODES: &[&str] = &["unauthorized", "bad-request", "forbidden", "upstream-failed"];

// Refused where the call's reader does not hold `admin` on the platform, as the account service answers it: a call
// naming no owner as such. The call is read before the answer is awaited, so no reference to it is held across it.
fn administrator(call: &Call) -> impl Future<Output = Result<(), Refused>> + Send + '_ {
  let reader = Reader::of(call);
  let standing = call.standing();

  async move { reader?.administers(standing).await }
}

// Every document of `owned` let go of as its own route lets go of one; how many went.
async fn let_go_of(standing: &Standing, owned: Vec<(i64, Option<String>)>) -> Result<i64, Refused> {
  let mut gone = 0;

  for (id, scope) in owned {
    let_go(standing, id, scope.as_deref()).await?;
    gone += 1;
  }

  Ok(gone)
}

// The account or unit the path names: a positive whole number.
async fn key(call: &mut Call, name: &str) -> Result<i64, Refused> {
  let id = call.path_id(name).await?;
  if id > 0 {
    Ok(id)
  } else {
    Err(Refused::bad(format!("{name} is a positive whole number, not {id}")))
  }
}

pub struct CountAccountRemoval;

impl Route for CountAccountRemoval {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/accounts/{account}/removal";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    administrator(&call).await?;
    let account = key(&mut call, "account").await?.to_string();
    let reads = ReadBy::Account(&account).key();
    let counts = removal::account_held(call.standing().db()?, &account, &reads).await?;
    Ok(answer(StatusCode::OK, &RemovalCounts { counts }))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "getAccountsRemovalByAccount",
      tag: "removal",
      summary: "What removing the account for good would take now; nothing changes.",
      parameters: vec![id_parameter("account")],
      body: None,
      answers: vec![(200, json_answer::<RemovalCounts<AccountHeld>>(generator))],
      codes: CODES,
    }
  }
}

crate::route!(CountAccountRemoval);

pub struct RemoveAccount;

impl Route for RemoveAccount {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/accounts/{account}";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    administrator(&call).await?;
    let account = key(&mut call, "account").await?.to_string();
    let standing = call.standing();
    let db = standing.db()?;
    let reads = ReadBy::Account(&account).key();
    let mut removed = AccountHeld {
      documents: let_go_of(standing, removal::owned(db, &account).await?).await?,
      ..AccountHeld::default()
    };

    (removed.member_shares, removed.imports, removed.reads) =
      removal::forget_account(db, &account, &reads).await?;

    Ok(answer(StatusCode::OK, &Removed { removed }))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "deleteAccountsByAccount",
      tag: "removal",
      summary: "Remove the account for good: its documents let go of, its shares, imports and reads forgotten.",
      parameters: vec![id_parameter("account")],
      body: None,
      answers: vec![(200, json_answer::<Removed<AccountHeld>>(generator))],
      codes: CODES,
    }
  }
}

crate::route!(RemoveAccount);

pub struct CountUnitRemoval;

impl Route for CountUnitRemoval {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/org-units/{unit}/removal";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    administrator(&call).await?;
    call.query::<UnitRemovalQuery>()?;
    let unit = key(&mut call, "unit").await?;
    let reads = ReadBy::Unit(unit).key();
    let counts = removal::unit_held(call.standing().db()?, unit, &reads).await?;
    Ok(answer(StatusCode::OK, &RemovalCounts { counts }))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    let mut parameters = vec![id_parameter("unit")];
    parameters.extend(query::<UnitRemovalQuery>(generator));
    Operation {
      id: "getOrgUnitsRemovalByUnit",
      tag: "removal",
      summary: "What removing the unit for good would take now; nothing changes.",
      parameters,
      body: None,
      answers: vec![(200, json_answer::<RemovalCounts<UnitHeld>>(generator))],
      codes: CODES,
    }
  }
}

crate::route!(CountUnitRemoval);

pub struct RemoveUnit;

impl Route for RemoveUnit {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/org-units/{unit}";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    administrator(&call).await?;
    call.query::<UnitRemovalQuery>()?;
    let unit = key(&mut call, "unit").await?;
    let standing = call.standing();
    let db = standing.db()?;
    let reads = ReadBy::Unit(unit).key();
    let mut removed = UnitHeld {
      documents: let_go_of(standing, removal::owned_by_unit(db, unit).await?).await?,
      ..UnitHeld::default()
    };

    (removed.unit_shares, removed.imports, removed.reads) = removal::forget_unit(db, unit, &reads).await?;

    Ok(answer(StatusCode::OK, &Removed { removed }))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    let mut parameters = vec![id_parameter("unit")];
    parameters.extend(query::<UnitRemovalQuery>(generator));
    Operation {
      id: "deleteOrgUnitsByUnit",
      tag: "removal",
      summary: "Remove the unit for good: its documents let go of, its shares, imports and reads forgotten.",
      parameters,
      body: None,
      answers: vec![(200, json_answer::<Removed<UnitHeld>>(generator))],
      codes: CODES,
    }
  }
}

crate::route!(RemoveUnit);
