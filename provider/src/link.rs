//! The link to the receiving side: how a provider hands what a room said to the receiving side, and asks it
//! what it needs to know, over the receiving-side routes of `docs/protocol.md`.

use std::fmt;
use std::io;
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use async_trait::async_trait;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, ClientBuilder, Method};
use serde::Serialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::Value;

use crate::bodies::Page;
use crate::capability::ChatCapability;
use crate::error::{ErrorCode, WireError};
use crate::message::{GatheredPatch, HandedMessage};
use crate::parts::Outgoing;
use crate::patience::ChatPatience;
use crate::presence::{PresenceChange, TypingMark};
use crate::provider::{ChatFailure, ChatProvider, ChatReceiver};
use crate::receiver_bodies::{
  AccountQuery, AccountsQuery, AvatarChange, Deletion, HandoverQuery, HeldMessage, OwnNode, ReactionChange,
  ReadChange, ReceiverAccount, ReceiverRoom, RoomMove, RoomQuery, RoomsQuery,
};

/// Why a call did not reach the receiving side, or was not taken or answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkFailure {
  /// Nothing listened at the address for the whole patience window.
  Unreachable {
    url: String,
    waited: Duration,
    why: String,
  },
  /// The receiving side answered, and not with success. Such a request is never offered again.
  Answered {
    url: String,
    status: u16,
    /// The error shape, where the answer carried one.
    answer: Option<WireError>,
  },
  /// The receiving side answered with success, in a body that is not the route's answer.
  Undecodable { url: String, why: String },
  /// The request failed after it may have reached a listener, so it is not offered again.
  Transport { url: String, why: String },
}

impl fmt::Display for LinkFailure {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Unreachable { url, waited, why } => {
        write!(f, "Nothing was listening at {url} after waiting {waited:?}: {why}")
      }
      Self::Answered {
        url,
        status,
        answer: Some(answer),
      } => write!(f, "{url} answered {status}: {}", answer.error),
      Self::Answered {
        url,
        status,
        answer: None,
      } => write!(f, "{url} answered {status}."),
      Self::Undecodable { url, why } => {
        write!(f, "{url} answered in a shape the route does not have: {why}")
      }
      Self::Transport { url, why } => write!(f, "The request to {url} failed: {why}"),
    }
  }
}

impl std::error::Error for LinkFailure {}

impl LinkFailure {
  /// The code of the error shape the receiving side answered with, where it answered with one.
  pub fn code(&self) -> Option<ErrorCode> {
    match self {
      Self::Answered {
        answer: Some(answer),
        ..
      } => Some(answer.code),
      _ => None,
    }
  }
}

/// The receiving side as a provider reaches it: the receiving-side routes at a base address, behind its
/// token. The provider's own configuration gives both.
#[derive(Debug, Clone)]
pub struct ChatReceiverLink {
  base: String,
  token: String,
  patience: ChatPatience,
  // Built at the first call where no road was handed, since building one reads the machine's certificates.
  client: Arc<OnceLock<Client>>,
  declarer: Declarer,
}

/// The provider whose declaration the link reads before telling what a capability hears. It is held weakly,
/// since the provider holds the link once started.
#[derive(Clone, Default)]
struct Declarer(Option<Weak<dyn ChatProvider>>);

impl Declarer {
  /// Whether the provider declares the capability now; a link told of no provider, or of one no longer
  /// running, reads it as declaring nothing.
  fn declares(&self, capability: ChatCapability) -> bool {
    let provider = self.0.as_ref().and_then(Weak::upgrade);
    provider.is_some_and(|provider| provider.can().contains(&capability))
  }
}

impl fmt::Debug for Declarer {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let told = self.0.as_ref().map(|provider| provider.strong_count() > 0);
    f.debug_tuple("Declarer").field(&told).finish()
  }
}

impl ChatReceiverLink {
  /// A link to the receiving side at `base`, with the default patience. It reads no environment of its own,
  /// so no proxy is taken from it.
  pub fn new(base: impl Into<String>, token: impl Into<String>) -> Self {
    Self {
      base: base.into().trim_end_matches('/').to_owned(),
      token: token.into(),
      patience: ChatPatience::default(),
      client: Arc::default(),
      declarer: Declarer::default(),
    }
  }

  pub(crate) fn base(&self) -> &str {
    &self.base
  }

  /// The client's builder as this library holds it: no proxy, and the address carrying the call.
  fn own_builder() -> ClientBuilder {
    Client::builder().no_proxy()
  }

  /// Sets the road the calls to `base` travel (`docs/contract.md`: the road is the caller's). The road is
  /// handed this library's builder and the base address and returns the builder to answer with, so the
  /// library's own options stand under it. A provider that stands on the same machine as the receiving
  /// side hands the road of its transport and the calls travel the receiving side's socket beside its
  /// port; with no road handed, the address carries them, and no route, header or body changes with the
  /// road.
  #[must_use]
  pub fn with_road(mut self, road: impl FnOnce(ClientBuilder, &str) -> ClientBuilder) -> Self {
    let client = Self::built(road(Self::own_builder(), &self.base));
    self.client = Arc::new(OnceLock::from(client));
    self
  }

  fn built(builder: ClientBuilder) -> Client {
    builder.build().expect("a client with no TLS and no proxy always builds")
  }

  fn client(&self) -> &Client {
    self.client.get_or_init(|| Self::built(Self::own_builder()))
  }

  pub fn with_patience(mut self, patience: ChatPatience) -> Self {
    self.patience = patience;
    self
  }

  /// The link for `provider`, whose declaration as it stands at each call decides whether a typing mark, a
  /// presence change or a read change is sent or dropped. A link never told its provider drops each.
  pub fn declared_by<P: ChatProvider + 'static>(mut self, provider: &Arc<P>) -> Self {
    let provider: Weak<P> = Arc::downgrade(provider);
    self.declarer = Declarer(Some(provider));
    self
  }

  /// Posts what `capability` hears to its route where the provider declares it, and drops it unsent where
  /// it does not.
  async fn tell(
    &self,
    capability: ChatCapability,
    route: &str,
    body: &impl Serialize,
  ) -> Result<(), ChatFailure> {
    if !self.declarer.declares(capability) {
      return Ok(());
    }
    let (_, IgnoredAny) = self.call(Method::POST, route, Call::body(body)).await?;
    Ok(())
  }

  /// Makes the call behind the receiving side's token, offering it again only while the connection is
  /// refused and the patience window lasts, and gives a successful answer's status and bytes.
  async fn exchange(&self, method: Method, route: &str, call: Call) -> Result<Exchanged, LinkFailure> {
    let url = format!("{}/{route}", self.base);
    let ChatPatience {
      window,
      every,
      waiter,
    } = &self.patience;
    let mut waited = Duration::ZERO;
    loop {
      let mut request = self.client().request(method.clone(), &url).bearer_auth(&self.token);
      if let Some(query) = &call.query {
        request = request.query(query);
      }
      if let Some(body) = &call.body {
        let bytes = body.body().await.map_err(|error| LinkFailure::Transport {
          url: url.clone(),
          why: format!("a file the body carries could not be read: {error}"),
        })?;
        request = request.header(CONTENT_TYPE, body.content_type()).body(bytes);
      }
      let error = match request.send().await {
        Ok(answer) => {
          let status = answer.status();
          let bytes = answer.bytes().await.map_err(|error| LinkFailure::Transport {
            url: url.clone(),
            why: chain(&error),
          })?;
          if !status.is_success() {
            return Err(LinkFailure::Answered {
              url,
              status: status.as_u16(),
              answer: serde_json::from_slice(&bytes).ok(),
            });
          }
          return Ok(Exchanged {
            url,
            status: status.as_u16(),
            bytes: bytes.to_vec(),
          });
        }
        Err(error) => error,
      };
      if !refused(&error) {
        return Err(LinkFailure::Transport {
          url,
          why: chain(&error),
        });
      }
      if every.is_zero() || waited + *every > *window {
        return Err(LinkFailure::Unreachable {
          url,
          waited,
          why: chain(&error),
        });
      }
      waiter.wait(*every).await;
      waited += *every;
    }
  }

  /// Hands a message over at its own address, a 201 answer saying it was not held before.
  async fn put_message(
    &self,
    room_id: i64,
    message_id: i64,
    call: Call,
  ) -> Result<HeldMessage, ChatFailure> {
    let route = format!("rooms/{room_id}/messages/{message_id}");
    let (status, message) = self.call(Method::PUT, &route, call).await?;
    Ok(HeldMessage {
      created: status == 201,
      message,
    })
  }

  /// Makes the call and decodes a successful answer as the route's.
  async fn call<T: DeserializeOwned>(
    &self,
    method: Method,
    route: &str,
    call: Call,
  ) -> Result<(u16, T), LinkFailure> {
    let Exchanged { url, status, bytes } = self.exchange(method, route, call).await?;
    let answer = serde_json::from_slice(&bytes).map_err(|error| LinkFailure::Undecodable {
      url,
      why: error.to_string(),
    })?;
    Ok((status, answer))
  }
}

/// What a call carries beside its method and route: its query as JSON, and its body as it is sent, JSON or
/// multipart where it names a file stored on disk.
#[derive(Default)]
struct Call {
  query: Option<Value>,
  body: Option<Outgoing>,
}

impl Call {
  fn query(query: &impl Serialize) -> Self {
    Self {
      query: Some(serde_json::to_value(query).expect("a wire query always renders as JSON")),
      body: None,
    }
  }

  fn body(body: &impl Serialize) -> Self {
    Self {
      query: None,
      body: Some(Outgoing::of(body).expect("a wire body always renders as JSON")),
    }
  }

  fn body_with(body: &impl Serialize, query: &impl Serialize) -> Self {
    Self {
      query: Some(serde_json::to_value(query).expect("a wire query always renders as JSON")),
      body: Some(Outgoing::of(body).expect("a wire body always renders as JSON")),
    }
  }
}

/// A successful answer: the address asked, its status and its bytes.
struct Exchanged {
  url: String,
  status: u16,
  bytes: Vec<u8>,
}

#[async_trait]
impl ChatReceiver for ChatReceiverLink {
  async fn hand_over(
    &self,
    room_id: i64,
    message_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure> {
    self.put_message(room_id, message_id, Call::body(&message)).await
  }

  async fn hand_over_through(
    &self,
    room_id: i64,
    message_id: i64,
    account_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure> {
    let asked = HandoverQuery {
      account_id: Some(account_id),
    };
    self.put_message(room_id, message_id, Call::body_with(&message, &asked)).await
  }

  async fn gathered(
    &self,
    room_id: i64,
    message_id: i64,
    patch: GatheredPatch,
  ) -> Result<HandedMessage, ChatFailure> {
    let route = format!("rooms/{room_id}/messages/{message_id}");
    let call = Call::body(&patch);
    let (_, message) = self.call(Method::PATCH, &route, call).await?;
    Ok(message)
  }

  async fn avatars_changed(&self, change: AvatarChange) -> Result<(), ChatFailure> {
    let call = Call::body(&change);
    let (_, IgnoredAny) = self.call(Method::POST, "avatar-changes", call).await?;
    Ok(())
  }

  async fn reactions_changed(&self, change: ReactionChange) -> Result<(), ChatFailure> {
    let call = Call::body(&change);
    let (_, IgnoredAny) = self.call(Method::POST, "reaction-changes", call).await?;
    Ok(())
  }

  async fn deleted(&self, deletion: Deletion) -> Result<(), ChatFailure> {
    let call = Call::body(&deletion);
    let (_, IgnoredAny) = self.call(Method::POST, "deletions", call).await?;
    Ok(())
  }

  async fn room_moved(&self, moved: RoomMove) -> Result<(), ChatFailure> {
    match self.call(Method::POST, "room-moves", Call::body(&moved)).await {
      Ok((_, IgnoredAny)) => Ok(()),
      // A receiving side that serves no such route moves no room.
      Err(failure) if failure.code() == Some(ErrorCode::NoRoute) => Ok(()),
      Err(failure) => Err(failure.into()),
    }
  }

  async fn typing_marked(&self, mark: TypingMark) -> Result<(), ChatFailure> {
    self.tell(ChatCapability::PeopleTyping, "typing-marks", &mark).await
  }

  async fn presence_changed(&self, change: PresenceChange) -> Result<(), ChatFailure> {
    self.tell(ChatCapability::Presence, "presence-changes", &change).await
  }

  async fn reads_changed(&self, change: ReadChange) -> Result<(), ChatFailure> {
    self.tell(ChatCapability::ReadCounts, "read-changes", &change).await
  }

  async fn room(&self, room_id: i64, query: RoomQuery) -> Result<Option<ReceiverRoom>, ChatFailure> {
    let call = Call::query(&query);
    match self.call(Method::GET, &format!("rooms/{room_id}"), call).await {
      Ok((_, room)) => Ok(Some(room)),
      Err(failure) if failure.code() == Some(ErrorCode::NotFound) => Ok(None),
      Err(failure) => Err(failure.into()),
    }
  }

  async fn rooms(&self, query: RoomsQuery) -> Result<Page<ReceiverRoom>, ChatFailure> {
    let call = Call::query(&query);
    let (_, page) = self.call(Method::GET, "rooms", call).await?;
    Ok(page)
  }

  async fn accounts(&self, query: AccountsQuery) -> Result<Page<ReceiverAccount>, ChatFailure> {
    let call = Call::query(&query);
    match self.call(Method::GET, "accounts", call).await {
      Ok((_, page)) => Ok(page),
      // A receiving side that serves no such route asks no account to be read.
      Err(failure) if failure.code() == Some(ErrorCode::NoRoute) => Ok(Page {
        items: Vec::new(),
        more: false,
      }),
      Err(failure) => Err(failure.into()),
    }
  }

  async fn account(
    &self,
    account_id: i64,
    query: AccountQuery,
  ) -> Result<Option<ReceiverAccount>, ChatFailure> {
    let call = Call::query(&query);
    let route = format!("accounts/{account_id}");
    match self.call(Method::GET, &route, call).await {
      Ok((_, account)) => Ok(Some(account)),
      // A receiving side answering `not-found`, or serving no such route, asks nothing of the account.
      Err(failure) if matches!(failure.code(), Some(ErrorCode::NoRoute | ErrorCode::NotFound)) => Ok(None),
      Err(failure) => Err(failure.into()),
    }
  }

  async fn own_node(&self, account_id: i64, query: AccountQuery) -> Result<Option<OwnNode>, ChatFailure> {
    let call = Call::query(&query);
    let route = format!("accounts/{account_id}/own-node");
    match self.call(Method::GET, &route, call).await {
      Ok((_, own)) => Ok(Some(own)),
      // A receiving side answering `not-found`, or serving no such route, holds no own PC for the person.
      Err(failure) if matches!(failure.code(), Some(ErrorCode::NoRoute | ErrorCode::NotFound)) => Ok(None),
      Err(failure) => Err(failure.into()),
    }
  }
}

/// Whether the connection was refused, so nothing listened and the request cannot have been received.
fn refused(error: &reqwest::Error) -> bool {
  let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(error);
  while let Some(error) = cause {
    if error
      .downcast_ref::<io::Error>()
      .is_some_and(|error| error.kind() == io::ErrorKind::ConnectionRefused)
    {
      return true;
    }
    cause = error.source();
  }
  false
}

/// The error and every cause beneath it, in one line.
fn chain(error: &reqwest::Error) -> String {
  let mut words = error.to_string();
  let mut cause = std::error::Error::source(error);
  while let Some(error) = cause {
    words.push_str(": ");
    words.push_str(&error.to_string());
    cause = error.source();
  }
  words
}
