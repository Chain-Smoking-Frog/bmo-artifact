//! How the office engine is started (`docs/artifact.md`, "Office files"): its pinned container on the host's
//! network, listening on the loopback address at the port the settings' engine address names, answering under the
//! path the settings' office address names, framed only by that address's origin, and reading files only from this
//! service and the other hosts the settings list.

use url::Url;

use super::public_parts;
use crate::settings::Settings;

/// The container the engine runs in, by name.
pub const CONTAINER: &str = "bmo-artifact-office";

/// The port the engine listens on where its address names none.
/// The `docker` arguments that run the engine the settings name, or why they name none.
pub fn arguments(settings: &Settings) -> Result<Vec<String>, String> {
  let office = &settings.office;
  let engine = Url::parse(office.engine.trim())
    .map_err(|why| format!("office.engine is no address ({why}); the settings name no office engine"))?;
  let (origin, root) = public_parts(&office.address).ok_or_else(|| {
    "office.address is no address; the settings name no public address for the office engine".to_owned()
  })?;
  let public = Url::parse(&origin).map_err(|why| why.to_string())?;
  let host = public.host_str().unwrap_or_default();
  let server_name = match public.port() {
    Some(port) => format!("{host}:{port}"),
    None => host.to_owned(),
  };
  let port = engine
    .port_or_known_default()
    .ok_or_else(|| format!("office.engine {engine} names no port and its scheme has none known"))?;
  let terminated = public.scheme() == "https";
  let callback = super::callback(settings);

  let mut arguments: Vec<String> = vec![
    "run".into(),
    "--rm".into(),
    "--name".into(),
    CONTAINER.into(),
    "--network".into(),
    "host".into(),
    "--env".into(),
    format!("aliasgroup1={callback}"),
  ];

  for (group, host) in (2..).zip(office.host_addresses()) {
    arguments.extend(["--env".into(), format!("aliasgroup{group}={host}")]);
  }

  arguments.extend([
    office.image.clone(),
    format!("--port={port}"),
    "--o:net.proto=IPv4".into(),
    "--o:net.listen=loopback".into(),
    format!("--o:server_name={server_name}"),
    format!("--o:net.service_root={root}"),
    format!("--o:net.frame_ancestors={origin}"),
    "--o:ssl.enable=false".into(),
    format!("--o:ssl.termination={terminated}"),
    "--o:welcome.enable=false".into(),
    "--o:admin_console.enable=false".into(),
  ]);

  Ok(arguments)
}
