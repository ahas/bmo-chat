//! The contacts of a provider's account, and a conversation started with them.

use serde::{Deserialize, Serialize};

use crate::bodies::{Page, ProviderRoom};
use crate::capability::ChatCapability;
use crate::refusal::ChatRefusal;

/// What kind of account a contact is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatContactKind {
  /// A person's account.
  Person,
  /// A platform's bot account.
  Bot,
}

/// One contact of the provider's account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatContact {
  /// The contact, as a number of the provider's `people` space.
  pub id: i64,
  /// What the account calls the contact.
  pub name: String,
  pub kind: ChatContactKind,
  /// The one-to-one the account already has with the contact, or null where it has none.
  pub room_id: Option<i64>,
}

/// The query of `GET /contacts`: only the contacts numbered after `after`, and at most `limit` of them, of the
/// account `accountId` names, or of the provider's own where it names none.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactsQuery {
  /// A contact number.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub after: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
  /// The account the listing is for.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<i64>,
  /// The way of the person's messenger account the listing goes through, where the person set one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_mode: Option<ChatAccountWay>,
  /// The handle of that account, where it is the person's own sign-in and names one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_handle: Option<String>,
  /// The node that account is signed in on, where it is read through a node.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_node: Option<String>,
}

/// The query of `GET /people`: the people the platform offers under `name`, found for the account `accountId`
/// names, or for the provider's own where it names none, through the person's messenger account where the
/// person set one.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeopleQuery {
  /// The name searched for, as a person would type it; not blank.
  pub name: String,
  /// The account the search is for.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<i64>,
  /// The way of the person's messenger account the search goes through, where the person set one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_mode: Option<ChatAccountWay>,
  /// The handle of that account, where it is the person's own sign-in and names one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_handle: Option<String>,
  /// The node that account is signed in on, where it is read through a node.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_node: Option<String>,
}

impl PeopleQuery {
  /// A search for `name` for the provider's own account.
  pub fn named(name: impl Into<String>) -> Self {
    Self {
      name: name.into(),
      ..Self::default()
    }
  }

  /// The search's query carrying a person's messenger account, its members laid flat as a query takes them.
  pub fn through(mut self, account: Option<&ChatMessengerAccount>) -> Self {
    (self.messenger_mode, self.messenger_handle, self.messenger_node) = flattened(account);
    self
  }

  /// The person's messenger account the query carries; a handle or a node named with no way is no account, and
  /// answers why.
  pub fn messenger_account(&self) -> Result<Option<ChatMessengerAccount>, String> {
    laid_flat(self.messenger_mode, &self.messenger_handle, &self.messenger_node)
  }
}

/// A conversation to start, with one contact or with several under a title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum ChatStart {
  /// A one-to-one with one contact of the account.
  #[serde(rename_all = "camelCase")]
  OneToOne { contact_id: i64 },
  /// A room of several contacts, under a title.
  #[serde(rename_all = "camelCase")]
  Group { title: String, contact_ids: Vec<i64> },
}

/// The body of `POST /rooms`: a conversation to start, and the account it is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatStartRequest {
  #[serde(flatten)]
  pub start: ChatStart,
  /// The account the start is for; unnamed, the provider's own.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<i64>,
  /// The person's messenger account the start goes through, where the person set one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_account: Option<ChatMessengerAccount>,
}

impl ChatStartRequest {
  /// A start for the provider's own account.
  pub fn new(start: ChatStart) -> Self {
    Self {
      start,
      account_id: None,
      messenger_account: None,
    }
  }
}

impl ChatStart {
  /// The capability this shape of start needs.
  pub fn capability(&self) -> ChatCapability {
    match self {
      Self::OneToOne { .. } => ChatCapability::StartChat,
      Self::Group { .. } => ChatCapability::StartGroup,
    }
  }

  /// Why the start is no start of its shape, where it is not: a group naming no contact, naming one twice, or
  /// carrying a blank title.
  pub fn fault(&self) -> Option<String> {
    let Self::Group { title, contact_ids } = self else {
      return None;
    };
    if title.trim().is_empty() {
      return Some("A group's title is blank.".to_owned());
    }
    if contact_ids.is_empty() {
      return Some("A group names no contact.".to_owned());
    }
    let mut seen = contact_ids.clone();
    seen.sort_unstable();
    seen
      .windows(2)
      .find(|pair| pair[0] == pair[1])
      .map(|pair| format!("A group names contact {} twice.", pair[0]))
  }
}

/// What a start came to. Only the room is an answer: no contact and a refusal cross the wire in the error shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatStartResult {
  /// The room started, or the one-to-one the account already had with the contact.
  Started(ProviderRoom),
  /// A contact the start names is none the provider knows.
  NoContact {
    contact_id: i64,
  },
  Refused(ChatRefusal),
}

/// The way a person's messenger account on a provider is read (`contract.md`, "The account a call is for").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatAccountWay {
  /// The person's own sign-in on the platform.
  Own,
  /// The account already signed in on one of the person's nodes.
  Node,
}

/// A person's messenger account on a provider, as the person set it: their own sign-in, under `handle` where the
/// platform shows one, or the account signed in on `node`, one of their nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessengerAccount {
  pub mode: ChatAccountWay,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub handle: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node: Option<String>,
}

impl ContactsQuery {
  /// The page of `listed` this query asks for: in ascending order of contact number, each contact once, only
  /// those after the cursor, and at most `limit`. `more` says whether contacts stand past the page's last.
  pub fn page(&self, listed: Vec<ChatContact>) -> Page<ChatContact> {
    Page::numbered(listed, |contact| contact.id, self.after, self.limit)
  }

  /// The listing's query carrying a person's messenger account, its members laid flat as a query takes them.
  pub fn through(mut self, account: Option<&ChatMessengerAccount>) -> Self {
    (self.messenger_mode, self.messenger_handle, self.messenger_node) = flattened(account);
    self
  }

  /// The person's messenger account the query carries; a handle or a node named with no way is no account, and
  /// answers why.
  pub fn messenger_account(&self) -> Result<Option<ChatMessengerAccount>, String> {
    laid_flat(self.messenger_mode, &self.messenger_handle, &self.messenger_node)
  }
}

/// The person's messenger account a query lays flat as its `messengerMode`, `messengerHandle` and
/// `messengerNode`; a handle or a node named with no way is no account, and answers why.
pub(crate) fn laid_flat(
  mode: Option<ChatAccountWay>,
  handle: &Option<String>,
  node: &Option<String>,
) -> Result<Option<ChatMessengerAccount>, String> {
  match mode {
    Some(mode) => Ok(Some(ChatMessengerAccount {
      mode,
      handle: handle.clone(),
      node: node.clone(),
    })),
    None if handle.is_some() || node.is_some() => {
      Err("a messenger account's handle or node is named with no messengerMode".to_owned())
    }
    None => Ok(None),
  }
}

/// A person's messenger account laid flat, as the `messengerMode`, `messengerHandle` and `messengerNode` of a
/// query.
pub(crate) fn flattened(
  account: Option<&ChatMessengerAccount>,
) -> (Option<ChatAccountWay>, Option<String>, Option<String>) {
  (
    account.map(|account| account.mode),
    account.and_then(|account| account.handle.clone()),
    account.and_then(|account| account.node.clone()),
  )
}

/// The query of `GET /attached-person`: the person's messenger account a call hands, its members laid flat as a query
/// takes them, and the account the call is for, where it names one (`contract.md`, "The account a call is for").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachedQuery {
  /// The account the call is for.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<i64>,
  /// The way of the person's messenger account.
  pub messenger_mode: ChatAccountWay,
  /// The handle of that account, where it is the person's own sign-in and names one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_handle: Option<String>,
  /// The node that account is signed in on, where it is read through a node.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub messenger_node: Option<String>,
}

impl AttachedQuery {
  /// The query asking whose account `account` attaches as, for the account `account_id` names.
  pub fn of(account_id: Option<i64>, account: &ChatMessengerAccount) -> Self {
    Self {
      account_id,
      messenger_mode: account.mode,
      messenger_handle: account.handle.clone(),
      messenger_node: account.node.clone(),
    }
  }

  /// The person's messenger account the query names.
  pub fn messenger_account(&self) -> ChatMessengerAccount {
    ChatMessengerAccount {
      mode: self.messenger_mode,
      handle: self.messenger_handle.clone(),
      node: self.messenger_node.clone(),
    }
  }
}

/// The answer of `GET /attached-person`: the person number the attached account stands under in the provider's
/// `people` space, the sender its own lines carry, or null where the provider cannot tell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAttached {
  pub person_id: Option<i64>,
}
