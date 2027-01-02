//! A call made again under a unit's old token: when an answer asks for it, and the line that says which call did.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

/// Whether an answer refuses the key itself, so the call is made again under the old token: 401, or a 403 whose
/// answer does not carry `Key-Taken`.
#[must_use]
pub fn refuses_key(status: u16, key_taken: bool) -> bool {
  status == 401 || status == 403 && !key_taken
}

/// A call as a log names it: its method and its path's shape, with no query, and every segment that is no short
/// lowercase word written `*`.
#[must_use]
pub fn call_shape(method: &str, path: &str) -> String {
  let path = path.split(['?', '#']).next().unwrap_or_default();
  let shape: Vec<&str> = path
    .split('/')
    .filter(|segment| !segment.is_empty())
    .map(|segment| if is_word(segment) { segment } else { "*" })
    .collect();

  format!("{method} /{}", shape.join("/"))
}

fn is_word(segment: &str) -> bool {
  segment.len() <= 24
    && segment.starts_with(|first: char| first.is_ascii_lowercase())
    && segment.chars().all(|each| each.is_ascii_lowercase() || each == '-')
}

/// The lines saying which calls were made again under the old token, each given once.
#[derive(Debug, Default)]
pub struct OldTokenLines(Mutex<BTreeSet<String>>);

impl OldTokenLines {
  #[must_use]
  pub const fn new() -> Self {
    Self(Mutex::new(BTreeSet::new()))
  }

  /// The line for `call` of the unit at `peer`, refused `status`; none where it was given before. `call` is a
  /// shape or a name, never anything a request carried.
  pub fn line(&self, peer: &str, call: &str, status: u16) -> Option<String> {
    let line = format!("{peer} refused the key with {status} for {call}, retried under the old token");
    let mut told = self.0.lock().unwrap_or_else(PoisonError::into_inner);

    told.insert(line.clone()).then_some(line)
  }
}
