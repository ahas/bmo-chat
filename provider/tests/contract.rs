//! The provider contract, held against a stand-in provider written for these tests alone: everything the
//! contract asks for and nothing a platform would bring.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bmo_chat::{
  ChatCapability, ChatDialect, ChatDialectLimits, ChatFailure, ChatMarkup, ChatMediaRequest,
  ChatMediaResult, ChatModeStanding, ChatNumberRange, ChatNumberRanges, ChatNumberSpace, ChatNumbering,
  ChatProvider, ChatReach, ChatReadMode, ChatReceiver, ChatRefusal, ChatSend, ChatSendRequest,
  ChatSendResult, ChatSent, ChatVerb, ChatVoice, PlainDialect, ProviderRoom,
};

const ROOM: i64 = -100;
const PERSON: i64 = 42;

/// A dialect that folds by saying so, and converts by marking what it read.
struct Folding;

impl ChatDialect for Folding {
  fn name(&self) -> &str {
    "folding-markup"
  }
  fn limits(&self) -> ChatDialectLimits {
    ChatDialectLimits {
      text: Some(100),
      ..ChatDialectLimits::default()
    }
  }
  fn writing(&self) -> &str {
    "What a room of this stand-in dialect is told its marks become."
  }
  fn foldable(&self) -> bool {
    true
  }
  fn convert(&self, markdown: &str) -> ChatMarkup {
    ChatMarkup {
      markup: format!("<converted>{markdown}</converted>"),
      plain: markdown.to_owned(),
      formatted: true,
    }
  }
  fn parts(&self, markdown: &str) -> Vec<String> {
    vec![markdown.to_owned()]
  }
  fn fault(&self, _markup: &str) -> Option<String> {
    None
  }
  /// Nothing short is worth folding.
  fn fold(&self, markdown: &str) -> Option<String> {
    (markdown.len() > 10).then(|| format!("<folded>{markdown}</folded>"))
  }
  fn visible(&self, markup: &str) -> String {
    markup.to_owned()
  }
}

/// A dialect that cannot fold, and fails the test if it is ever asked to.
struct Flat;

impl ChatDialect for Flat {
  fn name(&self) -> &str {
    "flat-words"
  }
  fn limits(&self) -> ChatDialectLimits {
    ChatDialectLimits::default()
  }
  fn writing(&self) -> &str {
    "What a room of this stand-in dialect is told its marks become."
  }
  fn foldable(&self) -> bool {
    false
  }
  fn convert(&self, markdown: &str) -> ChatMarkup {
    ChatMarkup {
      markup: markdown.to_owned(),
      plain: markdown.to_owned(),
      formatted: false,
    }
  }
  fn parts(&self, markdown: &str) -> Vec<String> {
    vec![markdown.to_owned()]
  }
  fn fault(&self, _markup: &str) -> Option<String> {
    None
  }
  fn fold(&self, _markdown: &str) -> Option<String> {
    panic!("a dialect that cannot fold was asked for a fold")
  }
  fn visible(&self, markup: &str) -> String {
    markup.to_owned()
  }
}

fn mode(voice: ChatVoice, standing: ChatModeStanding) -> ChatReadMode {
  ChatReadMode {
    voice,
    reach: ChatReach::AllMessages,
    standing,
    reason: (standing != ChatModeStanding::Active).then(|| "Nothing is configured for it.".to_owned()),
    can_reply_to: voice == ChatVoice::BotAccount,
  }
}

/// The stand-in provider. It keeps what it was asked to do so a test can read it back.
struct StandIn {
  key: &'static str,
  label: &'static str,
  can: BTreeSet<ChatCapability>,
  dialect: Box<dyn ChatDialect>,
  sent: Mutex<Vec<String>>,
}

impl StandIn {
  fn new(can: &[ChatCapability], dialect: Box<dyn ChatDialect>) -> Self {
    Self {
      key: "stand-in",
      label: "Platform",
      can: can.iter().copied().collect(),
      dialect,
      sent: Mutex::new(Vec::new()),
    }
  }

  fn sent(&self) -> Vec<String> {
    self.sent.lock().unwrap().clone()
  }
}

#[async_trait]
impl ChatProvider for StandIn {
  fn key(&self) -> &str {
    self.key
  }
  fn label(&self) -> &str {
    self.label
  }
  fn version(&self) -> &str {
    "0.1.0"
  }
  fn configured(&self) -> Option<String> {
    None
  }
  async fn start(&self, _receiver: Arc<dyn ChatReceiver>) -> Result<(), ChatFailure> {
    Ok(())
  }
  async fn stop(&self) {}
  fn modes(&self) -> Vec<ChatReadMode> {
    vec![
      mode(ChatVoice::BotAccount, ChatModeStanding::Active),
      mode(ChatVoice::HumanReader, ChatModeStanding::Inactive),
      mode(ChatVoice::HumanAvatar, ChatModeStanding::Unsupported),
    ]
  }
  fn can(&self) -> BTreeSet<ChatCapability> {
    self.can.clone()
  }
  fn dialect(&self) -> &dyn ChatDialect {
    self.dialect.as_ref()
  }
  fn numbering(&self) -> ChatNumbering {
    ChatNumbering {
      rooms: ChatNumberSpace::Assigned,
      people: ChatNumberSpace::Assigned,
      messages: ChatNumberSpace::Assigned,
      ranges: ChatNumberRanges {
        rooms: Some(ChatNumberRange {
          first: -2_000_000,
          last: -1_000_001,
        }),
        people: Some(ChatNumberRange {
          first: 1_000_001,
          last: 2_000_000,
        }),
      },
    }
  }
  async fn room(&self, room_id: i64) -> Result<Option<ProviderRoom>, ChatFailure> {
    let private = room_id == PERSON;
    Ok((room_id == ROOM || private).then(|| ProviderRoom {
      id: room_id,
      owns: true,
      identity: Some(7),
      private_to: private.then_some(PERSON),
      title: (!private).then(|| "A Room".to_owned()),
      modes: None,
    }))
  }
  async fn private_room(&self, person: i64) -> Result<Option<i64>, ChatFailure> {
    Ok((person == PERSON).then_some(PERSON))
  }
  async fn send(&self, request: ChatSendRequest) -> Result<ChatSendResult, ChatFailure> {
    if let Some(refusal) = self.undeclared(request.send.kind().into()) {
      return Ok(ChatSendResult::Refused(refusal));
    }
    if let ChatSend::Text { text, fold, .. } = &request.send {
      self.sent.lock().unwrap().push(self.dialect.outgoing(text, *fold));
    }
    Ok(ChatSendResult::Sent(ChatSent {
      message_id: Some(1),
      missed: vec![],
    }))
  }
}

fn text(text: &str, fold: bool) -> ChatSendRequest {
  ChatSendRequest::new(
    ROOM,
    ChatSend::Text {
      text: text.into(),
      silent: false,
      fold,
      mentions: Vec::new(),
    },
  )
}

#[tokio::test]
async fn the_declaration_is_gathered_from_the_members_and_crosses_the_wire() {
  let provider = StandIn::new(&[ChatCapability::Text, ChatCapability::ReplyTo], Box::new(PlainDialect));
  let declaration = provider.declaration();

  assert_eq!(declaration.key, provider.key());
  assert_eq!(declaration.label, provider.label());
  assert_eq!(declaration.modes, provider.modes());
  assert_eq!(declaration.can, provider.can());
  assert_eq!(declaration.dialect, provider.dialect().declaration());
  assert_eq!(declaration.numbering, provider.numbering());
  let wire = serde_json::to_value(&declaration).unwrap();
  assert_eq!(wire["can"], serde_json::json!(["text", "replyTo"]));
  assert_eq!(wire["dialect"]["name"], "plain");
  assert_eq!(wire["dialect"]["foldable"], false);
  assert_eq!(serde_json::from_value::<bmo_chat::ChatDeclaration>(wire).unwrap(), declaration);
}

#[test]
fn the_mode_a_message_came_in_on_is_found_by_its_voice() {
  let provider = StandIn::new(&[ChatCapability::Text], Box::new(PlainDialect));

  assert_eq!(provider.mode_of(ChatVoice::BotAccount).map(|mode| mode.can_reply_to), Some(true));
  assert_eq!(
    provider.mode_of(ChatVoice::HumanReader).map(|mode| mode.standing),
    Some(ChatModeStanding::Inactive)
  );
  assert_eq!(provider.mode_of(ChatVoice::Direct), None);
}

#[tokio::test]
async fn a_provider_with_no_fetch_of_its_own_refuses_one() {
  let provider = StandIn::new(&[ChatCapability::Text], Box::new(PlainDialect));
  let request = ChatMediaRequest {
    room_id: ROOM,
    message_id: 5,
    sent_at: None,
  };

  assert_eq!(
    provider.fetch_media(request).await.unwrap(),
    ChatMediaResult::Refused(ChatRefusal::UnsupportedCapability {
      label: "Platform".into(),
      capability: ChatCapability::FetchMedia
    })
  );
}

#[tokio::test]
async fn a_foldable_dialect_folds_a_text_that_asks_for_it() {
  let provider = StandIn::new(&[ChatCapability::Text], Box::new(Folding));

  provider.send(text("a long answer", true)).await.unwrap();
  provider.send(text("a long answer", false)).await.unwrap();
  // Nothing worth folding goes out as the conversion.
  provider.send(text("short", true)).await.unwrap();

  assert_eq!(
    provider.sent(),
    [
      "<folded>a long answer</folded>",
      "<converted>a long answer</converted>",
      "<converted>short</converted>",
    ]
  );
  assert!(provider.declaration().dialect.foldable);
  assert_eq!(Folding.folded("a long answer").as_deref(), Some("<folded>a long answer</folded>"));
}

#[tokio::test]
async fn a_dialect_that_cannot_fold_is_never_asked_for_a_fold() {
  let provider = StandIn::new(&[ChatCapability::Text], Box::new(Flat));

  provider.send(text("a long answer", true)).await.unwrap();

  assert_eq!(provider.sent(), ["a long answer"]);
  assert!(!provider.declaration().dialect.foldable);
  assert_eq!(Flat.folded("a long answer"), None);
}

#[test]
fn the_full_capability_set_comes_from_the_type_itself() {
  let names: Vec<String> = ChatCapability::ALL
    .iter()
    .map(|capability| serde_json::to_value(capability).unwrap().as_str().unwrap().to_owned())
    .collect();
  assert_eq!(
    names,
    [
      "text",
      "photo",
      "album",
      "document",
      "audio",
      "voice",
      "sticker",
      "reaction",
      "pin",
      "typing",
      "edit",
      "delete",
      "replyTo",
      "quote",
      "fetchMedia",
      "avatars",
      "history",
      "roomList",
      "contactList",
      "memberList",
      "startChat",
      "startGroup",
      "findPeople",
      "peopleTyping",
      "presence",
      "readCounts",
    ]
  );
  for verb in ChatVerb::ALL {
    assert!(ChatCapability::ALL.contains(&ChatCapability::from(*verb)));
  }
}
