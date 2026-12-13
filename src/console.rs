//! The document screens' console face (`docs/api.md`, "The console"): this service's declaration and the bundle
//! folder the build of `client/` writes, handed to bmo-chat's `bmo-console-face`, which answers the manifest,
//! the bundle's files and their guard; and how a deployment's console probe reaches the service.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use async_trait::async_trait;
use bmo_console_face::{
  BundleFolder, Call, Console as KeyedConsole, ConsoleCredential, ConsoleFace, ConsoleFaceError,
};
use serde_json::{Value, json};

use crate::accounts::Accounts;
use crate::designed::{SCREENS, relation_for};
use crate::http::share_head::SHARE_HEAD;
use crate::http::share_reads::SHARE_READS;
use crate::settings::{Console, Settings};

// The files the build writes into the bundle folder that the manifest names.
const MODULE_FILE: &str = "bundle.js";
const STYLESHEET_FILE: &str = "bundle.css";
const WORDS_FILE: &str = "words.json";

/// The locale a word is read in where the reader's holds none.
pub const WORDS_LOCALE: &str = "en";

/// Every manifest field this service decides, naming the other services the screens call as `calls` names them.
pub fn declaration(calls: &[String]) -> Value {
  json!({
    "name": "artifact",
    "title": "artifact.title.screen",
    "icon": "i-material-symbols-archive-outline",
    "screenPath": "/artifact",
    "formerScreenPaths": ["/archive"],
    "serviceName": "artifact",
    "role": "member",
    "ownerKey": false,
    "events": true,
    "websocket": true,
    "pushKinds": [],
    "shareReads": SHARE_READS,
    "shareHead": SHARE_HEAD,
    "calls": calls,
  })
}

/// The console as a unit calling under a key of its own: whether the account service answers that the unit the key
/// belongs to holds the relation the call's method asks, `viewer` to read and `editor` to write, on the screens.
struct Keyed {
  accounts: Accounts,
  /// The service's token, which is no key and is never asked of the account service.
  service_token: String,
}

#[async_trait]
impl KeyedConsole for Keyed {
  async fn admits(&self, key: &str, call: &Call<'_>) -> bool {
    if key == self.service_token || !self.accounts.named() {
      return false;
    }

    // The face takes a yes or a no alone, so an account service that did not answer is said here.
    self
      .accounts
      .caller_holds(key, relation_for(call.method), SCREENS)
      .await
      .unwrap_or_else(|why| {
        eprintln!(
          "whether a key may call the console face was not answered, so the call is refused: {why}"
        );
        false
      })
  }
}

/// The face the settings' console stands on: none where they name no console token, or the face's refusal of
/// the bundle folder or the declaration. It is guarded by the console's token, and by a key the account service
/// answers holds a relation on the screens, asked of `accounts`; `service_token` is the service's own, which is
/// never taken for a key.
pub fn face(
  console: &Console,
  accounts: &Accounts,
  service_token: &str,
) -> Result<Option<ConsoleFace>, ConsoleFaceError> {
  if console.token.is_empty() {
    return Ok(None);
  }

  let folder = BundleFolder::new(&console.bundle, MODULE_FILE, WORDS_FILE).with_stylesheet(STYLESHEET_FILE);
  let credential = ConsoleCredential::new(&console.token).with_console(Arc::new(Keyed {
    accounts: accounts.clone(),
    service_token: service_token.to_owned(),
  }));

  ConsoleFace::new(&declaration(&console.calls).to_string(), &folder, credential).map(Some)
}

/// A word of the bundle's words by its dotted key, in the locale `language` names, else in English.
pub fn word<'a>(face: &'a ConsoleFace, language: Option<&str>, key: &str) -> Option<&'a str> {
  language
    .and_then(|language| face.word(language, key))
    .or_else(|| face.word(WORDS_LOCALE, key))
}

/// How the testbed's console probe reaches the service the settings name: the address its routes answer at,
/// an unspecified listen address read as the loopback one, the console's token and the service's.
pub fn reach(settings: &Settings) -> Value {
  let listen = loopback(settings.server.listen);

  json!({
    "address": format!("http://{listen}"),
    "consoleToken": settings.console.token,
    "token": settings.server.token,
  })
}

/// A listen address as a caller on this machine reaches it: an unspecified one read as the loopback one.
pub fn loopback(mut listen: SocketAddr) -> SocketAddr {
  if listen.ip().is_unspecified() {
    listen.set_ip(match listen {
      SocketAddr::V4(_) => Ipv4Addr::LOCALHOST.into(),
      SocketAddr::V6(_) => Ipv6Addr::LOCALHOST.into(),
    });
  }

  listen
}
