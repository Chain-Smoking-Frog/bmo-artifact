//! Bytes written as lowercase hex, and a value written as one segment of an address.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

// Everything but the unreserved characters is written percent-encoded.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

pub fn hex(bytes: &[u8]) -> String {
  bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `value` with all but the unreserved characters percent-encoded.
pub fn segment(value: &str) -> String {
  utf8_percent_encode(value, SEGMENT).to_string()
}
