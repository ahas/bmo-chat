//! The two base libraries agree on the wire. Every piece both crates define crosses from one crate's
//! encoder into the other's decoder, both ways. No test waits on the real clock, and every listener a test
//! starts is taken down before it ends.

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::Router;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

mod fixtures;
mod routes;

use fixtures::{on_client, on_provider};

/// The room and number each handed-over message fixture is handed over under, in the fixtures' order.
const KEYS: [(i64, i64); 5] = [(-100, 1), (7, 2), (-100, 3), (7, 4), (-100, 5)];

/// The place among the handed-over message fixtures of the one still gathering its files.
const GATHERING: usize = 3;

/// Each fixture of a family, built by each crate, is written by both encoders as the same body, and each
/// crate's body is read by the other crate as the other crate's own fixture.
fn crosses<P, C>(family: &str, provider: Vec<P>, client: Vec<C>)
where
  P: Serialize + DeserializeOwned + PartialEq + Debug,
  C: Serialize + DeserializeOwned + PartialEq + Debug,
{
  assert_eq!(provider.len(), client.len(), "{family}: both crates build as many fixtures");
  assert!(!provider.is_empty(), "{family}: there is something to cross");
  for (index, (built_by_provider, built_by_client)) in provider.iter().zip(&client).enumerate() {
    let provider_wire = serde_json::to_vec(built_by_provider).expect("a fixture encodes");
    let client_wire = serde_json::to_vec(built_by_client).expect("a fixture encodes");
    let as_json = |wire: &[u8]| serde_json::from_slice::<Value>(wire).expect("an encoder writes JSON");
    assert_eq!(
      as_json(&provider_wire),
      as_json(&client_wire),
      "{family} {index}: the two encoders write different bodies"
    );
    let read_by_client: C = serde_json::from_slice(&provider_wire).unwrap_or_else(|error| {
      panic!("{family} {index}: the client cannot read the provider's body: {error}")
    });
    assert_eq!(&read_by_client, built_by_client, "{family} {index}: provider to client");
    let read_by_provider: P = serde_json::from_slice(&client_wire).unwrap_or_else(|error| {
      panic!("{family} {index}: the provider cannot read the client's body: {error}")
    });
    assert_eq!(&read_by_provider, built_by_provider, "{family} {index}: client to provider");
  }
}

#[test]
fn every_send_and_what_it_came_to_crosses_both_ways() {
  crosses("send", on_provider::sends(), on_client::sends());
  crosses("sent", on_provider::sents(), on_client::sents());
  crosses("files query", on_provider::files_queries(), on_client::files_queries());
  crosses("files page", on_provider::file_pages(), on_client::file_pages());
}

#[test]
fn both_crates_answer_every_code_with_the_same_status() {
  use strum::VariantArray;
  let provider = bmo_chat::ErrorCode::VARIANTS;
  let client = bmo_chat_client::ErrorCode::VARIANTS;
  assert_eq!(provider.len(), client.len(), "both crates have every code");
  for code in provider {
    let read: bmo_chat_client::ErrorCode =
      serde_json::from_value(serde_json::to_value(code).unwrap()).unwrap();
    assert_eq!(code.status(), read.status(), "{code:?}");
  }
  assert_eq!(bmo_chat::RETRY_AFTER_SECONDS, bmo_chat_client::RETRY_AFTER_SECONDS);
  assert_eq!(bmo_chat::TYPING_MARK_LASTS_MS, bmo_chat_client::TYPING_MARK_LASTS_MS);
}

#[test]
fn every_declaration_health_and_picture_page_crosses_both_ways() {
  crosses("declaration", on_provider::declarations(), on_client::declarations());
  crosses("health", on_provider::healths(), on_client::healths());
  crosses("avatar page", on_provider::avatar_pages(), on_client::avatar_pages());
  crosses("avatar query", on_provider::avatar_queries(), on_client::avatar_queries());
}

#[test]
fn every_room_private_room_and_dialect_body_crosses_both_ways() {
  crosses("provider room", on_provider::provider_rooms(), on_client::provider_rooms());
  crosses(
    "account rooms query",
    on_provider::account_room_queries(),
    on_client::account_room_queries(),
  );
  crosses("account rooms page", on_provider::account_room_pages(), on_client::account_room_pages());
  crosses("contact", on_provider::contacts(), on_client::contacts());
  crosses("contacts query", on_provider::contact_queries(), on_client::contact_queries());
  crosses("people query", on_provider::people_queries(), on_client::people_queries());
  crosses("contacts page", on_provider::contact_pages(), on_client::contact_pages());
  crosses("attached query", on_provider::attached_queries(), on_client::attached_queries());
  crosses("attached", on_provider::attached(), on_client::attached());
  crosses("start", on_provider::starts(), on_client::starts());
  crosses(
    "private room",
    on_provider::provider_private_rooms(),
    on_client::provider_private_rooms(),
  );
  crosses("dialect reading asked", on_provider::dialect_reads(), on_client::dialect_reads());
  crosses("dialect reading", on_provider::dialect_readings(), on_client::dialect_readings());
  crosses("dialect check asked", on_provider::dialect_checks(), on_client::dialect_checks());
  crosses("dialect check", on_provider::dialect_checkeds(), on_client::dialect_checkeds());
}

#[test]
fn every_receiving_side_body_and_the_error_shape_cross_both_ways() {
  crosses("handed message", on_provider::handed_messages(), on_client::handed_messages());
  crosses("gathered patch", on_provider::gathered_patches(), on_client::gathered_patches());
  crosses("avatar change", on_provider::avatar_changes(), on_client::avatar_changes());
  crosses("typing mark", on_provider::typing_marks(), on_client::typing_marks());
  crosses("presence change", on_provider::presence_changes(), on_client::presence_changes());
  crosses("read change", on_provider::read_changes(), on_client::read_changes());
  crosses("room query", on_provider::room_queries(), on_client::room_queries());
  crosses("receiving-side room", on_provider::receiver_rooms(), on_client::receiver_rooms());
  crosses("rooms query", on_provider::rooms_queries(), on_client::rooms_queries());
  crosses("rooms page", on_provider::room_pages(), on_client::room_pages());
  crosses("account query", on_provider::account_queries(), on_client::account_queries());
  crosses("accounts query", on_provider::accounts_queries(), on_client::accounts_queries());
  crosses("accounts page", on_provider::account_pages(), on_client::account_pages());
  crosses(
    "receiving-side account",
    on_provider::receiver_accounts(),
    on_client::receiver_accounts(),
  );
  crosses("own node", on_provider::own_nodes(), on_client::own_nodes());
  crosses("handover query", on_provider::handover_queries(), on_client::handover_queries());
  crosses("error", on_provider::wire_errors(), on_client::wire_errors());
}

#[test]
fn the_fixtures_hold_every_member_of_every_set() {
  use bmo_chat::{
    ChatAvatarKind, ChatCapability, ChatFileKind, ChatModeStanding, ChatNumberSpace, ChatReach, ChatVerb,
    ChatVoice, ErrorCode, MessageOrigin,
  };

  let kinds: BTreeSet<ChatVerb> = on_provider::sends().iter().map(|request| request.send.kind()).collect();
  assert_eq!(kinds, ChatVerb::ALL.iter().copied().collect());

  let missed: Vec<_> = on_provider::sents().into_iter().flat_map(|sent| sent.missed).collect();
  let reasons: BTreeSet<_> = missed.iter().map(|picture| picture.reason.code()).collect();
  assert_eq!(
    reasons,
    BTreeSet::from(["not-an-address", "outside-data-root", "missing-file", "unfetched", "platform"])
  );
  let refused: Vec<ErrorCode> = refusals().iter().map(bmo_chat::ChatRefusal::code).collect();
  for code in [
    ErrorCode::UnsupportedCapability,
    ErrorCode::NoPictureSent,
    ErrorCode::SpeakerNotAllowed,
    ErrorCode::SpeakerUnnumbered,
    ErrorCode::NotReady,
    ErrorCode::ReadOnly,
    ErrorCode::AccountRequired,
    ErrorCode::AccountUnavailable,
    ErrorCode::Unchangeable,
    ErrorCode::TooLarge,
    ErrorCode::Platform,
    ErrorCode::Gone,
  ] {
    assert!(refused.contains(&code), "the stand-in refuses with {code:?}");
  }

  let declarations = on_provider::declarations();
  let modes: Vec<_> = declarations.iter().flat_map(|declaration| declaration.modes.clone()).collect();
  for voice in [
    ChatVoice::BotAccount,
    ChatVoice::HumanReader,
    ChatVoice::HumanAvatar,
    ChatVoice::OwnAccount,
    ChatVoice::Direct,
  ] {
    assert!(modes.iter().any(|mode| mode.voice == voice), "a mode speaks with {voice:?}");
    assert!(
      on_provider::sends().iter().any(|request| request.mode == Some(voice)),
      "a send speaks as {voice:?}"
    );
  }
  for reach in [ChatReach::AllMessages, ChatReach::MentionsOnly] {
    assert!(modes.iter().any(|mode| mode.reach == reach), "a mode reaches {reach:?}");
  }
  for standing in [ChatModeStanding::Active, ChatModeStanding::Inactive, ChatModeStanding::Unsupported] {
    assert!(modes.iter().any(|mode| mode.standing == standing), "a mode stands {standing:?}");
  }
  for space in [ChatNumberSpace::Native, ChatNumberSpace::Assigned, ChatNumberSpace::None] {
    assert!(
      declarations.iter().any(|declaration| {
        let numbering = declaration.numbering;
        [numbering.rooms, numbering.people, numbering.messages].contains(&space)
      }),
      "a declaration numbers with {space:?}"
    );
  }
  assert_eq!(declarations[0].can, ChatCapability::ALL.iter().copied().collect());
  let states: BTreeSet<_> = on_provider::presence_changes()
    .iter()
    .flat_map(|change| change.people.iter().map(|person| person.presence.state))
    .collect();
  assert_eq!(
    states,
    BTreeSet::from([
      bmo_chat::ChatPresenceState::Online,
      bmo_chat::ChatPresenceState::Away,
      bmo_chat::ChatPresenceState::Offline,
    ])
  );
  for kind in [bmo_chat::ChatContactKind::Person, bmo_chat::ChatContactKind::Bot] {
    assert!(
      on_provider::contacts().iter().any(|contact| contact.kind == kind),
      "a contact is {kind:?}"
    );
  }
  let shapes: BTreeSet<_> =
    on_provider::starts().iter().map(|request| request.start.capability()).collect();
  assert_eq!(shapes, BTreeSet::from([ChatCapability::StartChat, ChatCapability::StartGroup]));

  let handed = on_provider::handed_messages();
  assert_eq!(handed.len(), KEYS.len(), "every handed-over message has its key");
  assert!(handed[GATHERING].gathering, "the message at GATHERING is still gathering its files");
  for private in [true, false] {
    assert!(on_provider::provider_rooms().iter().any(|room| room.private_to.is_some() == private));
    assert!(handed.iter().any(|message| message.room.private_to.is_some() == private));
  }
  for origin in [MessageOrigin::Live, MessageOrigin::Edit, MessageOrigin::History] {
    assert!(handed.iter().any(|message| message.origin == origin), "a message comes {origin:?}");
  }
  assert!(handed.iter().any(|message| !message.files.is_empty()));
  assert!(handed.iter().any(|message| message.gather_failure.is_some()));
  assert!(handed.iter().any(|message| message.line.is_some()));
  let kinds: Vec<Option<ChatFileKind>> = on_provider::kinded_files().iter().map(|file| file.kind).collect();
  let every_kind = [
    ChatFileKind::Photo,
    ChatFileKind::Video,
    ChatFileKind::RoundVideo,
    ChatFileKind::Animation,
    ChatFileKind::Audio,
    ChatFileKind::VoiceNote,
    ChatFileKind::Sticker,
    ChatFileKind::Document,
  ];
  assert_eq!(kinds, every_kind.map(Some));
  for kind in [ChatAvatarKind::Room, ChatAvatarKind::Person] {
    assert!(on_provider::avatars().iter().any(|avatar| avatar.kind == kind));
  }
  assert!(on_provider::sends().iter().any(|request| request.prefix.is_some()));
  assert!(on_provider::sends().iter().any(|request| request.speaker.is_some()));
  for named in [true, false] {
    assert!(on_provider::sends().iter().any(|request| request.account_id.is_some() == named));
    assert!(on_provider::starts().iter().any(|request| request.account_id.is_some() == named));
    assert!(on_provider::contact_queries().iter().any(|query| query.account_id.is_some() == named));
    assert!(on_provider::sends().iter().any(|request| request.messenger_account.is_some() == named));
    assert!(on_provider::starts().iter().any(|request| request.messenger_account.is_some() == named));
    assert!(
      on_provider::contact_queries()
        .iter()
        .any(|query| query.messenger_mode.is_some() == named)
    );
  }
  let patches = on_provider::gathered_patches();
  assert!(patches.iter().any(|patch| !patch.files.is_empty() && patch.gather_failure.is_none()));
  assert!(patches.iter().any(|patch| patch.files.is_empty() && patch.gather_failure.is_some()));
  for pages in [
    on_provider::avatar_pages().iter().map(|page| page.more).collect::<BTreeSet<_>>(),
    on_provider::room_pages().iter().map(|page| page.more).collect(),
    on_provider::account_room_pages().iter().map(|page| page.more).collect(),
    on_provider::contact_pages().iter().map(|page| page.more).collect(),
  ] {
    assert_eq!(pages, BTreeSet::from([false, true]), "a page with more and one without");
  }
  let codes: Vec<ErrorCode> = on_provider::wire_errors().iter().map(|error| error.code).collect();
  assert_eq!(codes, <ErrorCode as strum::VariantArray>::VARIANTS);
}

/// Every refusal the stand-in provider gives, as the provider builds it.
fn refusals() -> Vec<bmo_chat::ChatRefusal> {
  use bmo_chat::{ChatCapability, ChatRefusal};
  let label = || "Stand-in".to_owned();
  let missed = on_provider::sents().into_iter().flat_map(|sent| sent.missed).collect();
  vec![
    ChatRefusal::UnsupportedCapability {
      label: label(),
      capability: ChatCapability::Sticker,
    },
    ChatRefusal::NoPictureSent {
      label: label(),
      missed,
    },
    ChatRefusal::SpeakerNotAllowed {
      label: label(),
      speaker: "helper".into(),
    },
    ChatRefusal::SpeakerUnnumbered {
      label: label(),
      speaker: "helper".into(),
    },
    ChatRefusal::NotReady { label: label() },
    ChatRefusal::ReadOnly {
      label: label(),
      detail: "The room is only read.".into(),
    },
    ChatRefusal::AccountRequired {
      label: label(),
      detail: "The send names no account.".into(),
    },
    ChatRefusal::AccountUnavailable {
      label: label(),
      detail: "The account is signed out.".into(),
    },
    ChatRefusal::Unchangeable {
      label: label(),
      detail: "The message is another person's.".into(),
    },
    ChatRefusal::TooLarge {
      label: label(),
      detail: "The file is too large.".into(),
    },
    ChatRefusal::Platform {
      label: label(),
      detail: "That message cannot be pinned.".into(),
    },
    ChatRefusal::Gone {
      label: label(),
      detail: "That message can no longer be edited.".into(),
    },
  ]
}
