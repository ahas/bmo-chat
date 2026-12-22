//! The send verbs, and the capabilities a provider declares.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use strum::VariantArray;

/// The twelve send verbs.
#[derive(
  Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, VariantArray,
)]
#[serde(rename_all = "camelCase")]
pub enum ChatVerb {
  Text,
  Photo,
  Album,
  Document,
  Audio,
  Voice,
  Sticker,
  Reaction,
  Pin,
  Typing,
  Edit,
  Delete,
}

/// What a provider can do: the twelve verbs, and fourteen answers that are not verbs.
#[derive(
  Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, VariantArray,
)]
#[serde(rename_all = "camelCase")]
pub enum ChatCapability {
  Text,
  Photo,
  Album,
  Document,
  Audio,
  Voice,
  Sticker,
  Reaction,
  Pin,
  Typing,
  Edit,
  Delete,
  /// An answer can be aimed at a particular message.
  ReplyTo,
  /// An answer can quote a part of the message it answers.
  Quote,
  /// A picture or a file can still be fetched after its message arrived.
  FetchMedia,
  /// The provider supplies profile pictures.
  Avatars,
  /// The provider can read a room's past messages back.
  History,
  /// The provider can list the rooms its account is in.
  RoomList,
  /// The provider can list the contacts of its account.
  ContactList,
  /// The provider can list the members of a room.
  MemberList,
  /// The provider can start a one-to-one with a contact of its account.
  StartChat,
  /// The provider can start a room of several contacts of its account, under a title.
  StartGroup,
  /// The provider can find people on its platform by name, beyond the contacts of its account.
  FindPeople,
  /// The provider tells when a person is writing in a room.
  PeopleTyping,
  /// The provider tells whether a person is reachable.
  Presence,
  /// The provider tells how many people have read a message.
  ReadCounts,
}

impl ChatVerb {
  /// Every verb, in declaration order, taken from the type itself.
  pub const ALL: &'static [Self] = <Self as VariantArray>::VARIANTS;
}

impl ChatCapability {
  /// The full capability set, in declaration order, taken from the type itself.
  pub const ALL: &'static [Self] = <Self as VariantArray>::VARIANTS;
}

impl From<ChatVerb> for ChatCapability {
  fn from(verb: ChatVerb) -> Self {
    match verb {
      ChatVerb::Text => Self::Text,
      ChatVerb::Photo => Self::Photo,
      ChatVerb::Album => Self::Album,
      ChatVerb::Document => Self::Document,
      ChatVerb::Audio => Self::Audio,
      ChatVerb::Voice => Self::Voice,
      ChatVerb::Sticker => Self::Sticker,
      ChatVerb::Reaction => Self::Reaction,
      ChatVerb::Pin => Self::Pin,
      ChatVerb::Typing => Self::Typing,
      ChatVerb::Edit => Self::Edit,
      ChatVerb::Delete => Self::Delete,
    }
  }
}
