//! What a unit's own design allows, as relations: the unit's `relations.toml`, the key it calls under, and the
//! account service's answers to who a key belongs to (`docs/chain.md`, 「The relations a unit designs」).

use std::fmt;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Chain, unreached, with_causes};

/// The header a call names the key of the unit making it in.
pub const CALLER_KEY: &str = "Caller-Key";

/// The header `Key-Taken`, which a unit's answer carries once it has taken the caller's key.
pub const KEY_TAKEN: &str = "key-taken";

/// One relation a unit's design holds, and why.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Designed {
  pub subject: String,
  pub relation: String,
  pub object: String,
  pub why: String,
}

/// What `POST /callers/check` answered: the unit the key belongs to, none for a key the service does not know, and
/// whether it holds what was asked.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Verdict {
  pub caller: Option<String>,
  pub holds: bool,
}

/// Why a declaration was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
  /// The account service was not reached.
  Unreached(String),
  /// The account service answered with this status and what it said.
  Answered { status: u16, said: String },
}

impl fmt::Display for Refused {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Unreached(why) => formatter.write_str(why),
      Self::Answered { status, said } => {
        write!(formatter, "the account service refused the relations with {status}: {said}")
      }
    }
  }
}

impl std::error::Error for Refused {}

impl Refused {
  /// Whether asking again may be answered otherwise: the service not reached, or failing.
  pub fn may_pass(&self) -> bool {
    matches!(self, Self::Unreached(_) | Self::Answered { status: 500.., .. })
  }
}

/// Why a caller check that waits for the account service came to no verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unchecked {
  /// The service was not reached, or kept failing, for as long as the check waits.
  Unanswered(String),
  /// The service answered, and not with a verdict.
  Refused(String),
}

impl fmt::Display for Unchecked {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Unanswered(why) | Self::Refused(why) => formatter.write_str(why),
    }
  }
}

impl std::error::Error for Unchecked {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
  #[serde(default)]
  relation: Vec<Designed>,
}

/// The relations of a `relations.toml`, each `[[relation]]` with its `subject`, `relation`, `object` and `why`. A
/// line missing one of them, or naming a field this reading does not know, is refused.
pub fn read_designed(text: &str) -> Result<Vec<Designed>, String> {
  toml::from_str::<File>(text)
    .map(|file| file.relation)
    .map_err(|why| format!("the relations do not read: {why}"))
}

/// The key the unit `namespace` calls under, read from the data root's `env/identity/<namespace>.token`.
pub fn identity_key(data_root: &Path, namespace: &str) -> Result<String, String> {
  key_file(&data_root.join("env/identity").join(format!("{namespace}.token")))
}

/// A unit's key as the file at `path` holds it, for a unit whose settings name the file.
pub fn key_file(path: &Path) -> Result<String, String> {
  let key = std::fs::read_to_string(path)
    .map_err(|why| format!("the key {} is not read: {why}", path.display()))?;
  let key = key.trim();

  if key.is_empty() {
    return Err(format!("the key {} is empty", path.display()));
  }

  Ok(key.to_owned())
}

/// Whether the declared lines hand `relation` on `object` to everyone, so a unit opens it with no one asked. A
/// relation given is also every relation it implies (`owner` and `admin` edit, `editor` views), and an object
/// given for its whole kind covers every object of it.
pub fn opens_to_anyone(declared: &[Designed], relation: &str, object: &str) -> bool {
  declared.iter().any(|line| {
    line.subject == "public:anyone"
      && implies(&line.relation, relation)
      && (line.object == object || kind_of(object).is_some_and(|kind| line.object == kind))
  })
}

fn kind_of(object: &str) -> Option<String> {
  object.rsplit_once(':').map(|(kind, _)| format!("{kind}:*"))
}

fn implies(given: &str, asked: &str) -> bool {
  let rank = |relation: &str| match relation {
    "owner" | "admin" => Some(3),
    "editor" => Some(2),
    "viewer" => Some(1),
    _ => None,
  };

  given == asked || matches!((rank(given), rank(asked)), (Some(given), Some(asked)) if given >= asked)
}

impl Chain {
  /// `POST /callers/check`: whether the unit the `key` belongs to holds `relation` on `object`, and for `acting_for`
  /// a person `user:<id>`, also whether the unit acts for them and they hold it. The service answers a key it does
  /// not know with no unit and no hold.
  pub async fn check_caller(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    acting_for: Option<&str>,
  ) -> Result<Verdict, String> {
    self.asked_caller(key, relation, object, acting_for).await.map_err(|(_, why)| why)
  }

  /// `check_caller`, asked again while the service is not reached or fails 5xx, as one restarting does, for at most
  /// the chain's patience, each request's own wait counted in it. Any other answer is taken at once.
  pub async fn check_caller_when_answered(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    acting_for: Option<&str>,
  ) -> Result<Verdict, Unchecked> {
    let (pause, limit) = self.timing.patience;
    let mut last = format!("the account service did not answer the caller check within {limit:?}");
    let asking = async {
      loop {
        match self.asked_caller(key, relation, object, acting_for).await {
          Ok(verdict) => return Ok(verdict),
          Err((status, why)) if status.is_none_or(|status| status >= 500) => last = why,
          Err((_, why)) => return Err(Unchecked::Refused(why)),
        }

        tokio::time::sleep(pause).await;
      }
    };
    let answered = tokio::time::timeout(limit, asking).await;

    answered.unwrap_or(Err(Unchecked::Unanswered(last)))
  }

  /// `check_caller` under the unit's own key and, where the account service refuses the call 401 or 403, once
  /// more without it, `retried` told first. Any other failure is the answer, and a chain holding no key asks once.
  pub async fn check_caller_retried(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    acting_for: Option<&str>,
    retried: impl FnOnce(),
  ) -> Result<Verdict, String> {
    match self.asked_caller(key, relation, object, acting_for).await {
      Err((Some(401 | 403), _)) if self.key.is_some() => {
        retried();

        self.clone().keyed(None).check_caller(key, relation, object, acting_for).await
      }
      answered => answered.map_err(|(_, why)| why),
    }
  }

  // The caller check, a failure with the status the service refused it with, where it answered one.
  async fn asked_caller(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    acting_for: Option<&str>,
  ) -> Result<Verdict, (Option<u16>, String)> {
    let mut body = json!({ "key": key, "relation": relation, "object": object });

    if let Some(person) = acting_for {
      body["for"] = json!(person);
    }

    let answer = self
      .presenting(self.client().post(format!("{}/callers/check", self.address)))
      .json(&body)
      .send()
      .await
      .map_err(|why| (None, unreached(why)))?;
    let status = answer.status().as_u16();

    if !answer.status().is_success() {
      return Err((Some(status), format!("the account service answered {status} to the caller check")));
    }

    answer.json().await.map_err(|why| {
      (
        Some(status),
        format!("the account service's answer does not read: {}", with_causes(&why)),
      )
    })
  }

  /// `PUT /relations/designed` under the unit's `key`: the whole list the unit's design holds, replacing what it
  /// declared before. The first refusal or failure is the error.
  pub async fn declare_relations(&self, key: &str, relations: &[Designed]) -> Result<(), Refused> {
    let lines: Vec<Value> = relations
      .iter()
      .map(|line| {
        json!({ "subject": line.subject, "relation": line.relation, "object": line.object, "why": line.why })
      })
      .collect();
    let answer = self
      .client()
      .put(format!("{}/relations/designed", self.address))
      .bearer_auth(&self.token)
      .header(CALLER_KEY, key)
      .json(&json!({ "relations": lines }))
      .send()
      .await
      .map_err(|why| Refused::Unreached(unreached(why)))?;
    let status = answer.status();

    if status.is_success() {
      return Ok(());
    }

    Err(Refused::Answered {
      status: status.as_u16(),
      said: answer.text().await.unwrap_or_default(),
    })
  }

  /// The relations declared as soon as the account service answers: a service not reached, or failing, is asked
  /// again after `pause`, and a refusal, which asking again does not change, is the error.
  pub async fn declare_when_answered(
    &self,
    key: &str,
    relations: &[Designed],
    pause: Duration,
  ) -> Result<(), Refused> {
    loop {
      match self.declare_relations(key, relations).await {
        Ok(()) => return Ok(()),
        Err(why) if why.may_pass() => tokio::time::sleep(pause).await,
        Err(why) => return Err(why),
      }
    }
  }
}
