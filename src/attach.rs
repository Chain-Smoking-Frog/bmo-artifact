//! What the service tells the account service it offers others to link (bmo-app-sdk's `docs/attach.md`), stated as
//! it serves. The names in each language are the console bundle's words.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use bmo_app_attach::{Account, Fill, LinkKind, Offer, Section, SectionDefault};
use serde_json::Value;

use crate::console::loopback;
use crate::settings;

/// The bundle's words by language.
const PACKS: [(&str, &str); 4] = [
  ("en", include_str!("../client/i18n/en.json")),
  ("ja", include_str!("../client/i18n/ja.json")),
  ("ko", include_str!("../client/i18n/ko.json")),
  ("zh-CN", include_str!("../client/i18n/zh-CN.json")),
];

// The word at `pointer` in every language.
fn named(pointer: &str) -> Result<BTreeMap<String, String>, String> {
  PACKS
    .iter()
    .map(|(language, pack)| {
      let words: Value =
        serde_json::from_str(pack).map_err(|why| format!("the words in {language} do not read: {why}"))?;
      let word = words
        .pointer(pointer)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("the words in {language} hold nothing at {pointer}"))?;

      Ok(((*language).to_owned(), word.to_owned()))
    })
    .collect()
}

/// The attachment: the documents, which ask for a tab of their own.
pub fn offer() -> Result<Offer, String> {
  Ok(Offer {
    name: named("/artifact/title/screen")?,
    icon: "i-material-symbols-archive-outline".to_owned(),
    links: vec![LinkKind {
      kind: "artifact".to_owned(),
      name: named("/artifact/title/linked")?,
      icon: "i-material-symbols-article-outline".to_owned(),
      tab: true,
    }],
    fills: vec![
      Fill {
        slot: "common/documents".to_owned(),
        settings: Default::default(),
      },
      Fill {
        slot: "common/office".to_owned(),
        settings: Default::default(),
      },
    ],
    section: Some(Section {
      id: "artifact".to_owned(),
      default: SectionDefault::Read,
      writes: false,
      // The drive's screen opens office files through here for a reader of files.
      open: vec!["/office".to_owned()],
    }),
    removal: Some("/accounts".to_owned()),
    words: BTreeMap::new(),
  })
}

/// States the attachment of a service listening at `listening` to the account service `accounts` names, asking
/// again after `pause` while it does not answer.
pub async fn announce(
  accounts: &settings::Accounts,
  key: &str,
  listening: SocketAddr,
  pause: Duration,
) -> Result<(), String> {
  Account::new(accounts.address.trim(), &accounts.token, key)
    .announce_when_answered(&format!("http://{}", loopback(listening)), &offer()?, pause)
    .await
    .map_err(|why| why.to_string())
}
