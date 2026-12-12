//! The binary as a caller runs it: from the repository's root, so its settings are the committed
//! ones, with the settings a test gives in the environment over them and none the test's own environment
//! carries.

use std::io::Write;
use std::process::{Command, Stdio};

use super::ROOT;

/// How a run ended.
pub struct Ran {
  pub ok: bool,
  pub code: Option<i32>,
  pub out: String,
  pub err: String,
}

/// The binary run on `args` with the settings in `env` and `stdin` on its standard input.
pub fn cli(env: &[(&str, String)], args: &[&str], stdin: Option<&str>) -> Ran {
  let mut command = Command::new(env!("CARGO_BIN_EXE_bmo-artifact"));

  // The service's settings, the job runner's marker, the agent a harness's turn runs as, which the artifact verb
  // files under where no filer is named, and the account or the unit a supervisor's program works for, which it
  // acts for.
  // The receiver that answers a call's ground is named by the test that needs one, never inherited from the
  // machine the suite runs on: a run that names none reaches no unit and opens no file of anybody else's.
  for (name, _) in std::env::vars().filter(|(name, _)| {
    name.starts_with("BMO_ARTIFACT_")
      || name == "BMO_TURN_AGENT"
      || name == "BMO_TASK_LOCKED"
      || name == "BMO_AGENT_PLACE"
      || name == "BMO_OWNER_ACCOUNT"
      || name == "BMO_OWNER_UNIT"
      || name == "RECEIVER_ADDRESS"
      || name == "RECEIVER_TOKEN"
      || name == "BMO_RECEIVER_URL"
      || name == "BMO_RECEIVER_TOKEN_FILE"
  }) {
    command.env_remove(name);
  }

  // A data root holding nothing, so no key or env file of the machine the suite runs on is read.
  command
    .args(args)
    .env("BMO_DATA_DIR", "/nonexistent-data-root")
    .envs(env.iter().map(|(name, value)| (*name, value)))
    .current_dir(ROOT)
    .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

  let mut child = command.spawn().expect("the CLI starts");

  if let Some(text) = stdin {
    let mut pipe = child.stdin.take().expect("a standard input");

    pipe.write_all(text.as_bytes()).expect("the standard input is written");
  }

  let done = child.wait_with_output().expect("the CLI ends");

  Ran {
    ok: done.status.success(),
    code: done.status.code(),
    out: String::from_utf8_lossy(&done.stdout).into_owned(),
    err: String::from_utf8_lossy(&done.stderr).into_owned(),
  }
}
