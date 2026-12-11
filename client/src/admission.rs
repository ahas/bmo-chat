//! Who a call to the receiving-side routes may come from: the token the serving service supplies, and the units that
//! call under a key of their own, which the account service answers for (`docs/protocol.md`, 「Auth」).

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::{HeaderMap, Method};
use headers::authorization::Bearer;
use headers::{Authorization, HeaderMapExt};

/// The header a call names the person it acts for in.
pub const ACTING_ACCOUNT: &str = "Acting-Account";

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
}

/// What a request must carry to be answered: the serving service's token, and the callers it also admits.
#[derive(Clone)]
pub struct Admission {
  token: Arc<str>,
  callers: Option<Arc<dyn Callers>>,
}

/// How a request stands against the admission.
pub(crate) enum Standing {
  Admitted,
  Missing,
  Refused,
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
    if callers.admits(bearer.token(), &call).await {
      Standing::Admitted
    } else {
      Standing::Refused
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
