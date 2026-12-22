//! The organisation units a document is shared with (`docs/api.md`, "Unit shares"): listed, shared with and taken
//! off by whoever keeps the document, each unit of its owner's company, opening the document to read to everyone
//! standing in it or under it; and that company's tree, which they are picked from, each unit with its picture.

use axum::body::Body;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use schemars::generate::SchemaGenerator;
use url::{Url, form_urlencoded};

use super::members::{other_company, owners_company};
use super::readers::kept;
use crate::Refusal;
use crate::helpers::picture::raster_type;
use crate::now_ms;
use crate::plumbing::http::{Call, ConsoleReach, Refused, Route, Standing, answer};
use crate::plumbing::openapi::{Operation, bytes_answer, id_parameter, json_answer, json_body, query};
use crate::store::{page_limit, unit_shares};
use crate::wire::{CompanyUnits, PageQuery, UnitPictureQuery, UnitShareInput, UnitSharePage};

/// The most units one call shares a document with.
const MOST_UNITS: usize = 200;

/// What a unit's picture asked under its moment is kept for by whoever loaded it: a year, since its address changes
/// as the picture does.
const KEPT_PICTURE: &str = "private, max-age=31536000, immutable";

/// What a unit's picture asked without its moment is kept for: nothing, without asking again.
const ASKED_AGAIN: &str = "private, no-cache";

/// The ground the account service's picture address, a path, is read against to reach its query.
const ACCOUNTS_GROUND: &str = "http://accounts.invalid/";

// The company the document's owner stands in; a document with no owner belongs to none and shares with no unit.
async fn sharing_company(standing: &Standing, id: i64) -> Result<i64, Refused> {
  owners_company(standing, id).await?.ok_or_else(|| {
    Refusal::conflict(format!("document {id} has no owner, so it belongs to no company")).into()
  })
}

// Every unit asked standing in the company the document's owner stands in; any other is refused before anything is
// stored.
async fn of_owners_company(standing: &Standing, id: i64, units: &[i64]) -> Result<(), Refused> {
  let company = sharing_company(standing, id).await?;

  for unit in units {
    match standing.accounts.company_of_unit(*unit).await? {
      Some(standing_in) if standing_in == company => {}
      Some(_) => {
        return Err(other_company(format!(
          "unit {unit} stands in another company than the owner of document {id}"
        )));
      }
      None => return Err(Refusal::absent(format!("there is no unit {unit}")).into()),
    }
  }

  Ok(())
}

// The address this service serves `unit`'s picture under for `document`, carrying the `v` of the account service's
// address, so it changes as the picture does.
fn picture_address(document: i64, unit: i64, upstream: &str) -> String {
  let path = format!("/documents/{document}/company-units/{unit}/picture");
  let moment = Url::parse(ACCOUNTS_GROUND)
    .and_then(|ground| ground.join(upstream))
    .ok()
    .and_then(|at| at.query_pairs().find(|(name, _)| name == "v").map(|(_, value)| value.into_owned()));

  match moment {
    Some(moment) => {
      let query = form_urlencoded::Serializer::new(String::new()).append_pair("v", &moment).finish();

      format!("{path}?{query}")
    }
    None => path,
  }
}

pub struct ListCompanyUnits;

impl Route for ListCompanyUnits {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/documents/{documentId}/company-units";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let company = sharing_company(call.standing(), id).await?;
    let mut units = call.standing().accounts.tree_of(company).await?;

    for unit in &mut units {
      unit.picture = unit.picture.as_deref().map(|upstream| picture_address(id, unit.id, upstream));
    }

    Ok(answer(StatusCode::OK, &CompanyUnits { company, units }))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "listDocumentsCompanyUnitsByDocumentId",
      tag: "units",
      summary: "The organisation units of the company a document's owner stands in, which it may be shared with: \
                the company first and each unit after its parent, each with its picture's address where it keeps one.",
      parameters: vec![id_parameter("documentId")],
      body: None,
      answers: vec![(200, json_answer::<CompanyUnits>(generator))],
      codes: &["unauthorized", "bad-request", "not-found", "conflict", "upstream-failed"],
    }
  }
}

crate::route!(ListCompanyUnits);

pub struct ReadCompanyUnitPicture;

impl Route for ReadCompanyUnitPicture {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/documents/{documentId}/company-units/{unit}/picture";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let unit = call.path_id("unit").await?;
    let asked: UnitPictureQuery = call.query()?;

    of_owners_company(call.standing(), id, &[unit]).await?;

    let picture = call
      .standing()
      .accounts
      .picture_of_unit(unit)
      .await?
      .ok_or_else(|| Refusal::absent(format!("unit {unit} keeps no picture")))?;
    let kind = raster_type(&picture.bytes).ok_or_else(|| {
      Refusal::upstream(format!("the account service answered no picture for unit {unit}"))
    })?;
    let cache = if asked.v.is_some() { KEPT_PICTURE } else { ASKED_AGAIN };
    let mut response = Response::new(Body::from(picture.bytes));

    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));

    Ok(response)
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "listDocumentsCompanyUnitsPictureByDocumentIdUnit",
      tag: "units",
      summary: "The picture of an organisation unit of the company a document's owner stands in, as the account \
                service keeps it.",
      parameters: [
        vec![id_parameter("documentId"), id_parameter("unit")],
        query::<UnitPictureQuery>(generator),
      ]
      .concat(),
      body: None,
      answers: vec![(200, bytes_answer())],
      codes: &[
        "unauthorized",
        "bad-request",
        "not-found",
        "conflict",
        "other-company",
        "upstream-failed",
      ],
    }
  }
}

crate::route!(ReadCompanyUnitPicture);

pub struct ListUnits;

impl Route for ListUnits {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/documents/{documentId}/units";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let asked: PageQuery = call.query()?;
    let limit = page_limit(asked.limit).ok_or_else(|| Refused::bad("limit is a whole number from 1"))?;
    let (items, more) = unit_shares::list(call.standing().db()?, id, asked.after, limit).await?;

    Ok(answer(StatusCode::OK, &UnitSharePage { items, more }))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "listDocumentsUnitsByDocumentId",
      tag: "units",
      summary: "The organisation units a document is shared with, in the order they were shared.",
      parameters: [vec![id_parameter("documentId")], query::<PageQuery>(generator)].concat(),
      body: None,
      answers: vec![(200, json_answer::<UnitSharePage>(generator))],
      codes: &["unauthorized", "bad-request", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(ListUnits);

pub struct ShareWithUnits;

impl Route for ShareWithUnits {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/documents/{documentId}/units";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let asked: UnitShareInput = call.json().await?;

    if asked.units.is_empty() || asked.units.len() > MOST_UNITS {
      return Err(Refused::bad(format!("units names 1 to {MOST_UNITS} units")));
    }

    of_owners_company(call.standing(), id, &asked.units).await?;

    let items = unit_shares::add(call.standing().db()?, id, &asked.units, now_ms()).await?;

    Ok(answer(StatusCode::OK, &UnitSharePage { items, more: false }))
  }

  fn operation(&self, generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "createDocumentsUnitsByDocumentId",
      tag: "units",
      summary: "Share a document with organisation units of its owner's company, to be read by everyone standing in \
                or under each; a unit already sharing it keeps its share.",
      parameters: vec![id_parameter("documentId")],
      body: json_body::<UnitShareInput>(generator),
      answers: vec![(200, json_answer::<UnitSharePage>(generator))],
      codes: &[
        "unauthorized",
        "bad-request",
        "not-found",
        "conflict",
        "other-company",
        "upstream-failed",
      ],
    }
  }
}

crate::route!(ShareWithUnits);

pub struct RemoveUnit;

impl Route for RemoveUnit {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/documents/{documentId}/units/{unit}";
  const CONSOLE: ConsoleReach = ConsoleReach::Screen;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = kept(&mut call).await?;
    let unit = call.path_id("unit").await?;

    if !unit_shares::remove(call.standing().db()?, id, unit).await? {
      return Err(Refusal::absent(format!("document {id} is not shared with unit {unit}")).into());
    }

    Ok(StatusCode::NO_CONTENT.into_response())
  }

  fn operation(&self, _generator: &mut SchemaGenerator) -> Operation {
    Operation {
      id: "deleteDocumentsUnitsByDocumentIdUnit",
      tag: "units",
      summary: "Take a unit off a document; whoever read it only through that unit stops reading at once.",
      parameters: vec![id_parameter("documentId"), id_parameter("unit")],
      body: None,
      answers: vec![(204, None)],
      codes: &["unauthorized", "bad-request", "not-found", "upstream-failed"],
    }
  }
}

crate::route!(RemoveUnit);
