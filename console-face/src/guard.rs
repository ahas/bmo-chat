//! Who a call to the face, or to a screen's route, comes from: the console's credential, and the role and owner
//! key the console relays with it (bmo-ui's `docs/console-bundles.md`, 「Roles and the owner key」).

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use axum::http::{HeaderMap, Method};
use headers::authorization::Bearer;
use headers::{Authorization, HeaderMapExt};
use percent_encoding::percent_decode_str;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::Refusal;

/// The header the console relays the reader's owner key in.
pub const OWNER_KEY_HEADER: &str = "Owner-Key";
/// The header the console relays the reader's role in.
pub const OWNER_ROLE_HEADER: &str = "Owner-Role";

/// What a call to the face, or to a screen's route, asks, as the account service is asked about it.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
  pub method: &'a Method,
  pub path: &'a str,
}

/// The console as a unit calling under a key of its own. The serving service asks the account service whether the
/// unit the key belongs to is the console, and may make the call.
#[async_trait]
pub trait Console: Send + Sync {
  /// Whether the key's unit is the console and may make the call. A key the account service does not know, or does
  /// not answer for, is not.
  async fn admits(&self, key: &str, call: &Call<'_>) -> bool;
}

/// The console's credential, kept as its digest: whether a call carries it, as the face's own routes read it, for
/// a route the console alone calls (`docs/console-face.md`, 「The credential check」). The console may also stand
/// as a unit calling under a key of its own, which `with_console` has the account service answer for.
#[derive(Clone)]
pub struct ConsoleCredential {
  digest: [u8; 32],
  console: Option<Arc<dyn Console>>,
}

impl ConsoleCredential {
  /// The credential the console calls with.
  pub fn new(credential: &str) -> Self {
    Self {
      digest: digest(credential),
      console: None,
    }
  }

  /// The same, also taking the console under the key `console` answers for.
  #[must_use]
  pub fn with_console(mut self, console: Arc<dyn Console>) -> Self {
    self.console = Some(console);
    self
  }

  /// How a call stands: carrying the credential, a key the console is admitted by, a key it is not, or no bearer.
  pub(crate) async fn stand(&self, headers: &HeaderMap, call: &Call<'_>) -> Standing {
    if self.carried_by(headers) {
      return Standing::Credential;
    }
    let (Some(console), Some(Authorization(sent))) =
      (&self.console, headers.typed_get::<Authorization<Bearer>>())
    else {
      return Standing::Missing;
    };
    if console.admits(sent.token(), call).await {
      Standing::Keyed
    } else {
      Standing::Refused
    }
  }

  /// Whether a call carries the credential, as `Authorization: Bearer` with the scheme in any letter case.
  pub fn carried_by(&self, headers: &HeaderMap) -> bool {
    // Compared by digest, so the time taken says nothing of how much of the token was right.
    headers
      .typed_get::<Authorization<Bearer>>()
      .is_some_and(|sent| digest(sent.token()) == self.digest)
  }
}

/// How a call stands against the console's credential.
pub(crate) enum Standing {
  Credential,
  Keyed,
  Refused,
  Missing,
}

impl Standing {
  pub(crate) fn is_console(&self) -> bool {
    matches!(self, Self::Credential | Self::Keyed)
  }
}

impl From<&str> for ConsoleCredential {
  fn from(credential: &str) -> Self {
    Self::new(credential)
  }
}

impl From<String> for ConsoleCredential {
  fn from(credential: String) -> Self {
    Self::new(&credential)
  }
}

impl fmt::Debug for ConsoleCredential {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str("ConsoleCredential(..)")
  }
}

/// The contract's roles, from the one holding the most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
  Member,
  Administrator,
}

impl Role {
  fn read(word: &str) -> Option<Self> {
    match word {
      "administrator" => Some(Self::Administrator),
      "member" => Some(Self::Member),
      _ => None,
    }
  }
}

/// What the manifest asks of a reader, and the console's credential.
#[derive(Clone, Debug)]
pub(crate) struct Guard {
  credential: ConsoleCredential,
  role: Role,
  owner_key: bool,
  /// Whether the manifest names a share read, so a reader with no sign-in loads the bundle's files.
  share_page: bool,
  /// The patterns of the share reads and of the share head, each as its segments.
  shared: Vec<Vec<String>>,
}

impl Guard {
  /// The guard of a manifest that already keeps the contract's schema.
  pub fn new(credential: ConsoleCredential, manifest: &Value) -> Self {
    let role = manifest
      .get("role")
      .and_then(Value::as_str)
      .and_then(Role::read)
      .unwrap_or(Role::Administrator);
    let owner_key = manifest.get("ownerKey").and_then(Value::as_bool).unwrap_or(false);
    let reads: Vec<&Value> =
      manifest.get("shareReads").and_then(Value::as_array).into_iter().flatten().collect();
    let head = manifest.get("shareHead");
    let share_page = !reads.is_empty();
    let shared = reads.into_iter().chain(head).filter_map(Value::as_str).map(segments).collect();
    Self {
      credential,
      role,
      owner_key,
      share_page,
      shared,
    }
  }

  /// Whether a call is a share read or the share head's read, which the contract holds to its token instead of
  /// the role and the owner key (bmo-ui's `docs/console-bundles.md`, 「Share pages」): a `GET` or a `HEAD`, in any
  /// letter case, whose path a pattern matches segment by segment, a placeholder matching any one segment that
  /// is not empty and does not read, plain or escaped, as a dot or two. The path is taken as the call writes it.
  pub fn shared(&self, method: &Method, path: &str) -> bool {
    let method = method.as_str();
    if !method.eq_ignore_ascii_case("GET") && !method.eq_ignore_ascii_case("HEAD") {
      return false;
    }
    let asked = segments(path);
    self.shared.iter().any(|pattern| {
      pattern.len() == asked.len()
        && pattern.iter().zip(&asked).all(|(written, segment)| {
          if written.starts_with('{') { placeholder_matches(segment) } else { written == segment }
        })
    })
  }

  /// How the call stands against the console's credential.
  pub(crate) async fn standing(&self, headers: &HeaderMap, call: &Call<'_>) -> Standing {
    self.credential.stand(headers, call).await
  }

  /// The console's credential or its key, refused 401 where the call lacks both and 403 where its key is not the
  /// console's.
  pub(crate) async fn console(&self, headers: &HeaderMap, call: &Call<'_>) -> Result<(), Refusal> {
    match self.standing(headers, call).await {
      Standing::Credential | Standing::Keyed => Ok(()),
      Standing::Refused => Err(Refusal::NotAdmitted),
      Standing::Missing => Err(Refusal::Unauthorized),
    }
  }

  /// The manifest's role and owner key, refused 403 where the call does not carry what they ask.
  pub fn reader(&self, headers: &HeaderMap) -> Result<(), Refusal> {
    let held = headers
      .get(OWNER_ROLE_HEADER)
      .and_then(|value| value.to_str().ok())
      .and_then(Role::read);
    let key = headers
      .get(OWNER_KEY_HEADER)
      .and_then(|value| value.to_str().ok())
      .filter(|key| !key.is_empty());
    let allowed = held.is_some_and(|held| held >= self.role);
    if allowed && (!self.owner_key || key.is_some()) {
      Ok(())
    } else {
      Err(Refusal::Forbidden)
    }
  }

  /// What a file of the bundle asks: the reader's role and owner key, but where the manifest names a share read,
  /// whose page a reader with no sign-in loads.
  pub fn file(&self, headers: &HeaderMap) -> Result<(), Refusal> {
    if self.share_page { Ok(()) } else { self.reader(headers) }
  }
}

// What a placeholder matches: one segment that is not empty and does not read, plain or escaped, as a dot or two.
// A segment whose escapes do not decode as text is read as written.
fn placeholder_matches(segment: &str) -> bool {
  let read = percent_decode_str(segment)
    .decode_utf8()
    .map(|read| read.into_owned())
    .unwrap_or_else(|_| segment.to_owned());
  !segment.is_empty() && read != "." && read != ".."
}

// A path's segments after its leading slash.
fn segments(path: &str) -> Vec<String> {
  path.strip_prefix('/').unwrap_or(path).split('/').map(str::to_owned).collect()
}

fn digest(text: &str) -> [u8; 32] {
  Sha256::digest(text.as_bytes()).into()
}
