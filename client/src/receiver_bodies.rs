//! The bodies of the receiving-side routes that carry no piece of their own: a room as the receiving side
//! holds it, the queries a provider asks with, a message as held after a hand-over, and word of changed
//! profile pictures.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::contacts::{ChatAccountWay, ChatMessengerAccount};
use crate::message::HandedMessage;

/// One room as the receiving side holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverRoom {
  pub id: i64,
  /// Whether the receiving side listens to the room.
  pub listened: bool,
  /// Whether the receiving side asked for the room to be read through the account the question named, the
  /// asking provider's own where it named none; false where it does not say.
  #[serde(default)]
  pub read: bool,
  /// Null where the receiving side holds no message of the room.
  pub oldest_message_id: Option<i64>,
  /// In epoch milliseconds; null where the receiving side holds no message of the room.
  pub oldest_sent_at: Option<i64>,
}

/// The query of `GET /rooms/{roomId}`: the provider asking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoomQuery {
  pub via: String,
}

/// The query of `GET /rooms`: the provider asking, and only the rooms after the room `after`, at most
/// `limit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RoomsQuery {
  pub via: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
}

/// The query of `GET /accounts`: the provider asking, and only the accounts after the account `after`, at most
/// `limit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountsQuery {
  pub via: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
}

/// The query of `GET /accounts/{accountId}`: the provider asking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountQuery {
  pub via: String,
}

/// The query of `PUT /rooms/{roomId}/messages/{messageId}`: the person's account the line was read through,
/// where it is not the provider's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HandoverQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<i64>,
}

/// A person messenger account the receiving side asks a provider to read: the account's number, as the
/// receiving side knows it, and the way the person set it there (`contract.md`, "The account a call is for"),
/// which is how the provider reaches it, with the rooms of that account it asks to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverAccount {
  pub account_id: i64,
  pub mode: ChatAccountWay,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub handle: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node: Option<String>,
  /// The rooms of this account the receiving side asks to be read, each as `GET /rooms/{roomId}` answers it,
  /// in ascending order of room number. A room of the account it holds nothing of stands here no room does;
  /// the account itself is the asking for those (`protocol.md`, "`GET /accounts/{accountId}`").
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub rooms: Vec<ReceiverRoom>,
}

/// The node a person's own PC stands as, for a provider to place a look on for that person's own sign-in alone,
/// reading nothing of their chats (`protocol.md`, "`GET /accounts/{accountId}/own-node`").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnNode {
  pub account_id: i64,
  pub node: String,
}

impl ReceiverAccount {
  /// The account as a call is handed it.
  pub fn messenger(&self) -> ChatMessengerAccount {
    ChatMessengerAccount {
      mode: self.mode,
      handle: self.handle.clone(),
      node: self.node.clone(),
    }
  }
}

/// A message as the receiving side holds it after a hand-over, and whether it held it before.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldMessage {
  /// True where the receiving side did not hold the message before, so the hand-over is answered 201.
  pub created: bool,
  pub message: HandedMessage,
}

/// The body of `POST /avatar-changes`: the rooms and people whose kept profile picture changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AvatarChange {
  pub via: String,
  pub room_ids: Vec<i64>,
  pub person_ids: Vec<i64>,
}

/// The body of `POST /reaction-changes`: one message's reactions as the platform shows them now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReactionChange {
  pub via: String,
  pub room_id: i64,
  pub message_id: i64,
  /// The message by who sent it and when, where the account knows it by no number the receiving side holds.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stamp: Option<MessageStamp>,
  /// Each person listed with every emoji they have on the message now.
  pub reactions: Vec<PersonReactions>,
  /// Whether the list is every reaction the message carries, so a person not listed has none.
  #[serde(default)]
  pub whole: bool,
}

/// One person's reactions on a message: their number, or none for the account itself, and their emoji, empty
/// where they took theirs off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonReactions {
  pub person_id: Option<i64>,
  pub emojis: Vec<String>,
}

/// The body of `POST /read-changes`: how many people have read messages of one room, as the platform shows it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadChange {
  pub via: String,
  pub room_id: i64,
  /// Each message counted, with its count now.
  pub reads: Vec<MessageReads>,
}

/// One message's read count: how many people other than its sender have read it now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageReads {
  pub message_id: i64,
  /// The message by who sent it and when, where the account knows it by no number the receiving side holds.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stamp: Option<MessageStamp>,
  pub readers: u32,
}

/// The body of `POST /deletions`: messages of one room deleted on the platform.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Deletion {
  pub via: String,
  pub room_id: i64,
  pub message_ids: Vec<i64>,
  /// The messages by who sent them and when, where the account knows them by no number the receiving side holds.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stamps: Vec<MessageStamp>,
}

/// A message named by who sent it and the moment it was sent, as the hand-over carried them, where the account
/// that names it knows it by no number the receiving side holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageStamp {
  pub sender_id: i64,
  /// Epoch milliseconds.
  pub sent_at: i64,
}

/// The body of `POST /room-moves`: a chat the receiving side holds under a number the provider gives it no longer,
/// and the number it gives the same chat now (`contract.md`, "A room given another number").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomMove {
  pub via: String,
  pub from_room_id: i64,
  pub to_room_id: i64,
  /// How the provider's message numbers of the old room read in the new one; a number in no span is the same
  /// in both.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub numbers: Vec<NumberSpan>,
}

impl RoomMove {
  /// The number the message the provider knew as `number` in the old room carries in the new one.
  pub fn renumbered(&self, number: i64) -> i64 {
    let span = self.numbers.iter().find(|span| (span.first..=span.last).contains(&number));

    span.map_or(number, |span| number.saturating_add(span.add))
  }
}

/// The message numbers from `first` to `last`, each moved by `add`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NumberSpan {
  pub first: i64,
  pub last: i64,
  pub add: i64,
}
