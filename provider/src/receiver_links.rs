//! The receiving side reached over one link and, where it refuses that link's credential, over a second: the
//! same call once more, whose answer stands.

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;

use crate::{
  AccountQuery, AccountsQuery, AvatarChange, ChatFailure, ChatReceiver, ChatReceiverLink, Deletion,
  ErrorCode, GatheredPatch, HandedMessage, HeldMessage, LinkFailure, OwnNode, Page, PresenceChange,
  ReactionChange, ReadChange, ReceiverAccount, ReceiverRoom, RoomMove, RoomQuery, RoomsQuery, TypingMark,
};

type Asked<'a, T> = Pin<Box<dyn Future<Output = Result<T, ChatFailure>> + Send + 'a>>;

/// The receiving side as one link and, where the unit holds a key, a second behind it under the token.
pub struct ReceiverLinks {
  first: ChatReceiverLink,
  old: Option<ChatReceiverLink>,
  on_retry: Box<dyn Fn() + Send + Sync>,
  retried: AtomicBool,
  say: Box<dyn Fn(&str) + Send + Sync>,
  said: Mutex<BTreeSet<String>>,
}

impl ReceiverLinks {
  /// `first`, the link every call is made over, and `old`, the link a call whose credential is refused, 401 or a
  /// 403 saying no more than `forbidden`, is made over once more; none where `first` is already the token's. `on_retry` says the first such retry in the unit's words.
  pub fn new(
    first: ChatReceiverLink,
    old: Option<ChatReceiverLink>,
    on_retry: impl Fn() + Send + Sync + 'static,
  ) -> Self {
    Self {
      first,
      old,
      on_retry: Box::new(on_retry),
      retried: AtomicBool::new(false),
      say: Box::new(|line| eprintln!("bmo-chat: {line}")),
      said: Mutex::default(),
    }
  }

  /// The same, each line naming a call made again handed to `say` in place of standard error.
  #[must_use]
  pub fn told_by(mut self, say: impl Fn(&str) + Send + Sync + 'static) -> Self {
    self.say = Box::new(say);
    self
  }

  // One line for each call shape refused: the receiving side, the method, the shape and the status.
  fn line(&self, shape: &str, status: u16) {
    let line = format!(
      "{} refused the key with {status} for {shape}, retried under the old token",
      self.first.base()
    );

    if self.said.lock().unwrap_or_else(PoisonError::into_inner).insert(line.clone()) {
      (self.say)(&line);
    }
  }

  async fn asked<T>(
    &self,
    shape: &str,
    call: impl for<'a> Fn(&'a ChatReceiverLink) -> Asked<'a, T>,
  ) -> Result<T, ChatFailure> {
    let first = call(&self.first).await;

    match (&self.old, &first) {
      (Some(old), Err(failure)) if let Some(status) = refused_credential(failure) => {
        self.line(shape, status);

        if !self.retried.swap(true, Ordering::Relaxed) {
          (self.on_retry)();
        }

        call(old).await
      }
      _ => first,
    }
  }
}

// The status a failure refused the credential with. A 403 under any other code refuses what was asked, not who asks.
fn refused_credential(failure: &ChatFailure) -> Option<u16> {
  match failure.downcast_ref::<LinkFailure>()? {
    LinkFailure::Answered { status: 401, .. } => Some(401),
    LinkFailure::Answered {
      status: 403,
      answer,
      ..
    } => answer.as_ref().is_none_or(|answer| answer.code == ErrorCode::Forbidden).then_some(403),
    _ => None,
  }
}

#[async_trait]
impl ChatReceiver for ReceiverLinks {
  async fn hand_over(
    &self,
    room_id: i64,
    message_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure> {
    self
      .asked("PUT /rooms/*/messages/*", |link| link.hand_over(room_id, message_id, message.clone()))
      .await
  }

  async fn hand_over_through(
    &self,
    room_id: i64,
    message_id: i64,
    account_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure> {
    self
      .asked("PUT /rooms/*/messages/*", |link| {
        link.hand_over_through(room_id, message_id, account_id, message.clone())
      })
      .await
  }

  async fn gathered(
    &self,
    room_id: i64,
    message_id: i64,
    patch: GatheredPatch,
  ) -> Result<HandedMessage, ChatFailure> {
    self
      .asked("PATCH /rooms/*/messages/*", |link| link.gathered(room_id, message_id, patch.clone()))
      .await
  }

  async fn avatars_changed(&self, change: AvatarChange) -> Result<(), ChatFailure> {
    self.asked("POST /avatar-changes", |link| link.avatars_changed(change.clone())).await
  }

  async fn reactions_changed(&self, change: ReactionChange) -> Result<(), ChatFailure> {
    self
      .asked("POST /reaction-changes", |link| link.reactions_changed(change.clone()))
      .await
  }

  async fn deleted(&self, deletion: Deletion) -> Result<(), ChatFailure> {
    self.asked("POST /deletions", |link| link.deleted(deletion.clone())).await
  }

  async fn room_moved(&self, moved: RoomMove) -> Result<(), ChatFailure> {
    self.asked("POST /room-moves", |link| link.room_moved(moved.clone())).await
  }

  async fn typing_marked(&self, mark: TypingMark) -> Result<(), ChatFailure> {
    self.asked("POST /typing-marks", |link| link.typing_marked(mark.clone())).await
  }

  async fn presence_changed(&self, change: PresenceChange) -> Result<(), ChatFailure> {
    self.asked("POST /presence-changes", |link| link.presence_changed(change.clone())).await
  }

  async fn reads_changed(&self, change: ReadChange) -> Result<(), ChatFailure> {
    self.asked("POST /read-changes", |link| link.reads_changed(change.clone())).await
  }

  async fn room(&self, room_id: i64, query: RoomQuery) -> Result<Option<ReceiverRoom>, ChatFailure> {
    self.asked("GET /rooms/*", |link| link.room(room_id, query.clone())).await
  }

  async fn rooms(&self, query: RoomsQuery) -> Result<Page<ReceiverRoom>, ChatFailure> {
    self.asked("GET /rooms", |link| link.rooms(query.clone())).await
  }

  async fn accounts(&self, query: AccountsQuery) -> Result<Page<ReceiverAccount>, ChatFailure> {
    self.asked("GET /accounts", |link| link.accounts(query.clone())).await
  }

  async fn account(
    &self,
    account_id: i64,
    query: AccountQuery,
  ) -> Result<Option<ReceiverAccount>, ChatFailure> {
    self.asked("GET /accounts/*", |link| link.account(account_id, query.clone())).await
  }

  async fn own_node(&self, account_id: i64, query: AccountQuery) -> Result<Option<OwnNode>, ChatFailure> {
    self
      .asked("GET /accounts/*/own-node", |link| link.own_node(account_id, query.clone()))
      .await
  }
}
