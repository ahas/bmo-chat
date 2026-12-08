//! The provider contract: what a chat service implements to be a provider, and the receiving side as a
//! provider calls it.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;

use crate::avatar::{ChatAvatar, ChatAvatarKind, ChatPicture};
use crate::bodies::{ChatHealth, Page, ProviderRoom};
use crate::capability::ChatCapability;
use crate::contacts::{ChatContact, ChatMessengerAccount, ChatStartRequest, ChatStartResult};
use crate::declaration::ChatDeclaration;
use crate::dialect::ChatDialect;
use crate::media::{ChatMediaRequest, ChatMediaResult};
use crate::members::ChatMembersResult;
use crate::message::{GatheredPatch, HandedMessage};
use crate::modes::{ChatModeStanding, ChatReadMode, ChatVoice};
use crate::numbering::ChatNumbering;
use crate::presence::{PresenceChange, TypingMark};
use crate::receiver_bodies::{
  AccountQuery, AccountsQuery, AvatarChange, Deletion, HeldMessage, OwnNode, ReactionChange, ReadChange,
  ReceiverAccount, ReceiverRoom, RoomMove, RoomQuery, RoomsQuery,
};
use crate::refusal::ChatRefusal;
use crate::send::{ChatSendRequest, ChatSendResult};

/// A call that could not be answered at all. Its words are the English sentence the error shape carries.
pub type ChatFailure = Box<dyn std::error::Error + Send + Sync>;

/// The receiving side as a provider calls it. A provider asks nothing else of it, and hands nothing over as
/// already kept.
#[async_trait]
pub trait ChatReceiver: Send + Sync {
  /// A message of a room handed over, whatever its origin: the message as the receiving side now holds it,
  /// and whether it held it before.
  async fn hand_over(
    &self,
    room_id: i64,
    message_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure>;

  /// A message read through a person's own messenger account, handed over naming that account, so the
  /// receiving side keeps the line and its room as that person's (`contract.md`, "The account a call is
  /// for"). The default hands it over unnamed, as the provider's own account's, for a receiving side that
  /// reads no person's account; the link names it in the route's query.
  async fn hand_over_through(
    &self,
    room_id: i64,
    message_id: i64,
    account_id: i64,
    message: HandedMessage,
  ) -> Result<HeldMessage, ChatFailure> {
    let _ = account_id;
    self.hand_over(room_id, message_id, message).await
  }

  /// The files a message's gathering promised, or why they were not kept: the message as the receiving side
  /// now holds it.
  async fn gathered(
    &self,
    room_id: i64,
    message_id: i64,
    patch: GatheredPatch,
  ) -> Result<HandedMessage, ChatFailure>;

  /// Word that the kept profile pictures of these rooms and people changed.
  async fn avatars_changed(&self, change: AvatarChange) -> Result<(), ChatFailure>;

  /// One message's reactions as the platform shows them now.
  async fn reactions_changed(&self, change: ReactionChange) -> Result<(), ChatFailure>;

  /// Messages of one room deleted on the platform.
  async fn deleted(&self, deletion: Deletion) -> Result<(), ChatFailure>;

  /// A chat the provider gives another number than the one the receiving side may hold it under. A receiving
  /// side that moves no room passes it over, and the link reads one serving no such route the same.
  async fn room_moved(&self, _moved: RoomMove) -> Result<(), ChatFailure> {
    Ok(())
  }

  /// A person writing in a room now, or no longer. A receiving side that shows no typing passes it over.
  async fn typing_marked(&self, _mark: TypingMark) -> Result<(), ChatFailure> {
    Ok(())
  }

  /// Whether people are reachable now. A receiving side that shows no presence passes it over.
  async fn presence_changed(&self, _change: PresenceChange) -> Result<(), ChatFailure> {
    Ok(())
  }

  /// How many people have read messages of one room now. A receiving side that keeps no read counts passes it
  /// over.
  async fn reads_changed(&self, _change: ReadChange) -> Result<(), ChatFailure> {
    Ok(())
  }

  /// The room as the receiving side holds it, or null where it holds nothing of it, which reads as a room
  /// not listened to.
  async fn room(&self, room_id: i64, query: RoomQuery) -> Result<Option<ReceiverRoom>, ChatFailure>;

  /// A page of the provider's rooms whose past it may read back, in ascending order of room number.
  async fn rooms(&self, query: RoomsQuery) -> Result<Page<ReceiverRoom>, ChatFailure>;

  /// A page of the person messenger accounts the receiving side asks this provider to read, in ascending order of
  /// account number (`contract.md`, "The account a call is for"). The default asks for none, so a caller that
  /// reads no person's account reads its own alone; the link reads a receiving side serving no such route as
  /// asking for none.
  async fn accounts(&self, _query: AccountsQuery) -> Result<Page<ReceiverAccount>, ChatFailure> {
    Ok(Page {
      items: Vec::new(),
      more: false,
    })
  }

  /// Whether this provider is asked to read one person's messenger account, and what of it: null where the
  /// receiving side asks for nothing of it. The default asks for nothing, so a caller that reads no person's
  /// account reads its own alone; the link reads a receiving side answering `not-found`, or serving no such
  /// route, as asking for nothing.
  async fn account(
    &self,
    _account_id: i64,
    _query: AccountQuery,
  ) -> Result<Option<ReceiverAccount>, ChatFailure> {
    Ok(None)
  }

  /// The node a person's own PC stands as, for this provider to place a look on for that person's own sign-in
  /// alone, reading nothing of their chats: null where the receiving side holds none. The default holds none; the
  /// link reads a receiving side answering `not-found`, or serving no such route, as holding none.
  async fn own_node(&self, _account_id: i64, _query: AccountQuery) -> Result<Option<OwnNode>, ChatFailure> {
    Ok(None)
  }
}

/// A chat service's one platform, as the base serves it. Every difference between providers is what the
/// provider declares and answers here; the base never asks which provider it is.
#[async_trait]
pub trait ChatProvider: Send + Sync {
  /// Short, ASCII and stable; written onto every message the provider hands over.
  fn key(&self) -> &str;

  /// What the platform is called where a person reads it.
  fn label(&self) -> &str;

  /// The provider service's own version, in semver, as its health answers it.
  fn version(&self) -> &str;

  /// Null when the provider can run, else the reason it cannot.
  fn configured(&self) -> Option<String>;

  /// Opens the platform connection for each active mode and for no other. The link to the receiving side is
  /// all the provider is given; it reads its own configuration from its own environment.
  async fn start(&self, receiver: Arc<dyn ChatReceiver>) -> Result<(), ChatFailure>;

  async fn stop(&self);

  /// Whether the provider is ready to answer about rooms and to send. One that says nothing of its own is
  /// ready exactly when it is configured.
  fn health(&self) -> ChatHealth {
    match self.configured() {
      None => ChatHealth::ready(self.version()),
      Some(reason) => ChatHealth::not_ready(self.version(), reason),
    }
  }

  /// Every mode the provider supports, each with where it stands now.
  fn modes(&self) -> Vec<ChatReadMode>;

  fn can(&self) -> BTreeSet<ChatCapability>;

  fn dialect(&self) -> &dyn ChatDialect;

  /// What a person reading this provider's rooms sees beyond what the provider sends; null where it shows
  /// only what it carries.
  fn shows(&self) -> Option<String> {
    None
  }

  fn numbering(&self) -> ChatNumbering;

  /// Whether a send may name a speaker other than the one the room is answered by.
  fn speakers(&self) -> bool {
    false
  }

  /// The directory each file a multipart send carries is written into as it arrives (`contract.md`, "A
  /// file's bytes"): the system's temporary directory unless the provider names its own.
  fn spool(&self) -> PathBuf {
    std::env::temp_dir()
  }

  /// What the provider knows of the room, or null where it knows nothing of it.
  async fn room(&self, room_id: i64) -> Result<Option<ProviderRoom>, ChatFailure>;

  /// The room to speak into to reach the person, a number of the provider's `people` space, unprompted: their
  /// one-to-one with the account, or null where the provider has or can open none.
  async fn private_room(&self, person: i64) -> Result<Option<i64>, ChatFailure>;

  /// Every room the provider's account is in, each as the provider answers it on its own. The base pages the
  /// list and asks only a provider that declares `roomList`; one that supplies no list of its own lists none.
  async fn account_rooms(&self) -> Result<Vec<ProviderRoom>, ChatFailure> {
    Ok(Vec::new())
  }

  /// Every room of the account named, read through the person's messenger account the call hands, where it hands
  /// one, or of the provider's own where it names none (`contract.md`, "The rooms of the account"). The base asks
  /// it only of a provider that attaches people's accounts where one is handed; by default the listing is the
  /// provider's own account's.
  async fn account_rooms_through(
    &self,
    _account_id: Option<i64>,
    _messenger: Option<&ChatMessengerAccount>,
  ) -> Result<Vec<ProviderRoom>, ChatFailure> {
    self.account_rooms().await
  }

  /// Every contact of the account named, or of the provider's own where none is (`contract.md`, "The account a
  /// call is for"). The base pages the list and asks only a provider that declares `contactList`; one that
  /// supplies no list of its own lists none.
  async fn contacts(&self, _account_id: Option<i64>) -> Result<Vec<ChatContact>, ChatFailure> {
    Ok(Vec::new())
  }

  /// Every contact of the account named, read through the person's messenger account the call hands, where it
  /// hands one (`contract.md`, "The account a call is for"). The base asks it only of a provider that attaches
  /// people's accounts where one is handed; by default the listing is the account's alone.
  async fn contacts_through(
    &self,
    account_id: Option<i64>,
    _messenger: Option<&ChatMessengerAccount>,
  ) -> Result<Vec<ChatContact>, ChatFailure> {
    self.contacts(account_id).await
  }

  /// The people the platform offers under `name`, found for the account named, or for the provider's own where
  /// none is, through the person's messenger account the call hands, where it hands one (`contract.md`, "Finding
  /// people by name"). Each is a contact a one-to-one start takes. The base asks only a provider that declares
  /// `findPeople`, with a name that is not blank; one that supplies no search of its own finds nobody.
  async fn people(
    &self,
    _account_id: Option<i64>,
    _messenger: Option<&ChatMessengerAccount>,
    _name: &str,
  ) -> Result<Vec<ChatContact>, ChatFailure> {
    Ok(Vec::new())
  }

  /// The person number the account `messenger` attaches as stands under in the provider's `people` space, read from
  /// what that account says of itself, for the account `account_id` names (`contract.md`, "The account a call is
  /// for"). The base asks it only of a provider that attaches people's accounts; one that supplies no answer of its
  /// own cannot tell, and answers null.
  async fn attached_person(
    &self,
    _account_id: Option<i64>,
    _messenger: &ChatMessengerAccount,
  ) -> Result<Option<i64>, ChatFailure> {
    Ok(None)
  }

  /// The members of a room (`contract.md`, "The members of a room"). The base asks only a provider that declares
  /// `memberList`; one that supplies no list of its own refuses with `unsupported-capability`.
  async fn members(&self, _room_id: i64) -> Result<ChatMembersResult, ChatFailure> {
    Ok(ChatMembersResult::Refused(self.unsupported(ChatCapability::MemberList)))
  }

  /// A conversation started on the platform, in the account the request names or in the provider's own. The
  /// base asks only a provider that declares the start's capability, with a start of a sound shape; one that
  /// supplies no start of its own refuses with `unsupported-capability`.
  async fn start_chat(&self, request: ChatStartRequest) -> Result<ChatStartResult, ChatFailure> {
    Ok(ChatStartResult::Refused(self.unsupported(request.start.capability())))
  }

  /// One send. A send the provider does not perform is answered as refused; a failure while performing it
  /// is the error.
  async fn send(&self, request: ChatSendRequest) -> Result<ChatSendResult, ChatFailure>;

  /// Word that the people's messenger accounts changed: a person set or removed one, or moved the node it is
  /// read through. The receiving side tells a provider at the moment the change is saved, so the provider
  /// re-reads the accounts list and applies it at once, with no periodic read and no wait for a miss. The
  /// default does nothing, for a provider that reads no person's account.
  async fn accounts_changed(&self) -> Result<(), ChatFailure> {
    Ok(())
  }

  /// The pictures and files a message carried, fetched from the platform again. A provider that supplies no
  /// fetch of its own refuses with `unsupported-capability`.
  async fn fetch_media(&self, _request: ChatMediaRequest) -> Result<ChatMediaResult, ChatFailure> {
    Ok(ChatMediaResult::Refused(self.unsupported(ChatCapability::FetchMedia)))
  }

  /// Every profile picture the provider keeps. The base pages the list and asks only a provider that declares
  /// `avatars`; one that supplies no list of its own keeps none.
  async fn avatars(&self) -> Result<Vec<ChatAvatar>, ChatFailure> {
    Ok(Vec::new())
  }

  /// The profile picture the provider keeps for a room or a person, or null where it keeps none. The base asks
  /// only a provider that declares `avatars`.
  async fn avatar(&self, _kind: ChatAvatarKind, _id: i64) -> Result<Option<ChatPicture>, ChatFailure> {
    Ok(None)
  }

  /// The provider's mode for a voice, or null where it has none.
  fn mode_of(&self, voice: ChatVoice) -> Option<ChatReadMode> {
    self.modes().into_iter().find(|mode| mode.voice == voice)
  }

  /// The modes that are started; a mode that is not active never is.
  fn active_modes(&self) -> Vec<ChatReadMode> {
    let mut modes = self.modes();
    modes.retain(|mode| mode.standing == ChatModeStanding::Active);
    modes
  }

  /// The refusal of something the provider is asked to do, naming the provider and what was asked.
  fn unsupported(&self, capability: ChatCapability) -> ChatRefusal {
    ChatRefusal::UnsupportedCapability {
      label: self.label().to_owned(),
      capability,
    }
  }

  /// That refusal where the provider does not declare the capability; null where it does.
  fn undeclared(&self, capability: ChatCapability) -> Option<ChatRefusal> {
    (!self.can().contains(&capability)).then(|| self.unsupported(capability))
  }

  /// Whether the provider attaches a person's own account through the messenger account a call hands it
  /// (`contract.md`, "The account a call is for"); none by default, so a call that hands one is refused rather
  /// than made in the provider's own account.
  fn attaches_people(&self) -> bool {
    false
  }

  /// The refusal of a send in a person's voice that names no account of theirs, neither `accountId` nor a
  /// messenger account, so that no person's account stands in for it; null for every other send.
  fn unnamed(&self, request: &ChatSendRequest) -> Option<ChatRefusal> {
    let persons = matches!(request.mode, Some(ChatVoice::HumanReader | ChatVoice::HumanAvatar));
    (persons && request.account_id.is_none() && request.messenger_account.is_none()).then(|| {
      ChatRefusal::AccountRequired {
        label: self.label().to_owned(),
        detail: "a send in a person's voice names no account of theirs.".to_owned(),
      }
    })
  }

  /// The refusal of a call that hands a person's messenger account to a provider that attaches none; null where
  /// the call hands none or the provider attaches people's accounts.
  fn unattached(&self, messenger: Option<&ChatMessengerAccount>) -> Option<ChatRefusal> {
    (messenger.is_some() && !self.attaches_people()).then(|| ChatRefusal::Platform {
      label: self.label().to_owned(),
      detail: format!(
        "{} acts in its own account alone and attaches no person's own messenger account.",
        self.label()
      ),
    })
  }

  /// How a person's node is asked whether it holds what this provider reads a person's account through there; none
  /// by default, for a provider that reads no account through a node.
  fn node_probe(&self) -> Option<crate::ChatNodeProbe> {
    None
  }

  /// The ways a person's messenger account on this provider is read; none by default, which offers both.
  fn account_ways(&self) -> Vec<String> {
    Vec::new()
  }

  /// What a person's own account signs in with on this provider; none by default, for a provider that signs no
  /// account in itself.
  fn sign_in(&self) -> Option<crate::ChatSignIn> {
    None
  }

  /// The app registration a person's own account needs before it reads on this provider; none by default.
  fn registration(&self) -> Option<crate::ChatRegistration> {
    None
  }

  /// The provider's self-declaration, gathered from its members as they stand now.
  fn declaration(&self) -> ChatDeclaration {
    ChatDeclaration {
      key: self.key().to_owned(),
      label: self.label().to_owned(),
      configured: self.configured(),
      modes: self.modes(),
      can: self.can(),
      dialect: self.dialect().declaration(),
      shows: self.shows(),
      numbering: self.numbering(),
      speakers: self.speakers(),
      registration: self.registration(),
      node_probe: self.node_probe(),
      sign_in: self.sign_in(),
      account_ways: self.account_ways(),
    }
  }
}
