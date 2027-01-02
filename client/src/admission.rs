//! Who a call to the receiving-side routes may come from: the token the serving service supplies, and the units that
//! call under a key of their own, which the account service answers for (`docs/protocol.md`, 「Auth」).

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::{HeaderMap, Method};
use headers::authorization::Bearer;
use headers::{Authorization, HeaderMapExt};

/// The header a call names the person it acts for in.
pub const ACTING_ACCOUNT: &str = "Acting-Account";

/// The header `Key-Taken`, which every answer to a call let in under a unit's key carries.
pub(crate) const KEY_TAKEN: &str = "key-taken";

/// What a call asks, as the account service is asked about it.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
  pub method: &'a Method,
  pub path: &'a str,
  /// The person the call says it acts for, as the header carries it.
  pub acting: Option<&'a str>,
}

/// The units that call under a key of their own. The serving service asks the account service whether the unit the
/// key belongs to holds what the call needs, and says which relation on which object that is.
#[async_trait]
pub trait Callers: Send + Sync {
  /// Whether the key's unit may make the call. A key the account service does not know, or does not answer for, is
  /// not admitted.
  async fn admits(&self, key: &str, call: &Call<'_>) -> bool;

  /// `admits` telling a key that is refused from one that could not be judged. The default reads every key not
  /// admitted as refused.
  async fn judged(&self, key: &str, call: &Call<'_>) -> Judgement {
    if self.admits(key, call).await { Judgement::Admitted } else { Judgement::Refused }
  }
}

/// What came of asking about a unit's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judgement {
  Admitted,
  Refused,
  /// The account service did not answer, so nothing is known of the key.
  Unanswered,
}

/// What a request must carry to be answered: the serving service's token, and the callers it also admits.
#[derive(Clone)]
pub struct Admission {
  token: Arc<str>,
  callers: Option<Arc<dyn Callers>>,
}

/// How a request stands against the admission.
pub(crate) enum Standing {
  /// Let in under the token.
  Admitted,
  /// Let in under a unit's key.
  Keyed,
  Missing,
  Refused,
  Unanswered,
}

impl Admission {
  /// The token alone.
  pub fn token(token: impl Into<String>) -> Self {
    Self {
      token: token.into().into(),
      callers: None,
    }
  }

  /// The same, admitting the units `callers` answers for besides.
  #[must_use]
  pub fn with_callers(mut self, callers: Arc<dyn Callers>) -> Self {
    self.callers = Some(callers);
    self
  }

  pub(crate) async fn stand(&self, headers: &HeaderMap, method: &Method, path: &str) -> Standing {
    let Some(Authorization(bearer)) = headers.typed_get::<Authorization<Bearer>>() else {
      return Standing::Missing;
    };
    if bearer.token() == &*self.token {
      return Standing::Admitted;
    }
    let Some(callers) = &self.callers else {
      return Standing::Missing;
    };
    let acting = headers.get(ACTING_ACCOUNT).and_then(|value| value.to_str().ok());
    let call = Call {
      method,
      path,
      acting,
    };
    match callers.judged(bearer.token(), &call).await {
      Judgement::Admitted => Standing::Keyed,
      Judgement::Refused => Standing::Refused,
      Judgement::Unanswered => Standing::Unanswered,
    }
  }
}

impl From<String> for Admission {
  fn from(token: String) -> Self {
    Self::token(token)
  }
}

impl From<&str> for Admission {
  fn from(token: &str) -> Self {
    Self::token(token)
  }
}
