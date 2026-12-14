//! The two base libraries agree on the wire. Every piece both crates define crosses from one crate's
//! encoder into the other's decoder, both ways. Over the loopback, the real provider router serves a
//! stand-in provider to the real provider client, and the real link calls the real receiving-side router. No
//! test waits on the real clock, and every listener a test starts is taken down before it ends.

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

const TOKEN: &str = "the-shared-token";

/// The room and number each handed-over message fixture is handed over under, in the fixtures' order.
const KEYS: [(i64, i64); 5] = [(-100, 1), (7, 2), (-100, 3), (7, 4), (-100, 5)];

/// The person the first private room fixture is asked for; each next one is asked for the next person.
const FIRST_PERSON: i64 = 42;

/// The place among the handed-over message fixtures of the one still gathering its files.
const GATHERING: usize = 3;

/// The fixtures, written once and built in each crate's own types. A struct literal names every field its
/// type has, so a field one crate has and the other lacks fails to compile here.
macro_rules! fixtures {
  ($side:ident, $krate:ident) => {
    mod $side {
      use $krate::*;
      use serde_json::json;

      fn file(name: &str, mime: &str, bytes: &[u8]) -> FileItem {
        FileItem {
          name: name.into(),
          mime: mime.into(),
          bytes: bytes.to_vec().into(),
        }
      }

      fn message_file(id: &str, name: &str, mime: &str, bytes: &[u8]) -> MessageFile {
        MessageFile {
          id: id.into(),
          name: name.into(),
          mime: mime.into(),
          bytes: bytes.to_vec().into(),
          kind: None,
        }
      }

      fn handed(origin: MessageOrigin, text: &str) -> HandedMessage {
        HandedMessage {
          origin,
          sender_id: None,
          sender_name: "A person".into(),
          sent_at: 1_760_000_000_000,
          text: text.into(),
          line: None,
          reply_to_message_id: None,
          via: "stand-in".into(),
          album: None,
          mode: ChatVoice::BotAccount,
          context: InboundChatContext::default(),
          room: RoomFacts::default(),
          files: vec![],
          gathering: false,
          gather_failure: None,
        }
      }

      fn label() -> String {
        "Stand-in".into()
      }

      /// Every kind of send, each with every field it takes set and, where it has any, with none of its
      /// optional fields; every voice speaks one of them.
      pub fn sends() -> Vec<ChatSendRequest> {
        vec![
          ChatSendRequest {
            room_id: -100,
            send: ChatSend::Text {
              text: "Hello **there**".into(),
              silent: true,
              fold: true,
              mentions: vec![ChatMention {
                offset: 6,
                length: 7,
                person: 42,
              }],
            },
            mode: Some(ChatVoice::HumanAvatar),
            speaker: Some("helper".into()),
            tag: Some("send-1".into()),
            prefix: Some("[helper] ".into()),
            reply_to_message_id: Some(41),
            quoted_passage: Some("a part of it".into()),
            account_id: Some(77),
            messenger_account: Some(ChatMessengerAccount {
              mode: ChatAccountWay::Node,
              handle: None,
              node: Some("node-a".into()),
            }),
          },
          ChatSendRequest::new(
            7,
            ChatSend::Text {
              text: "Just words".into(),
              silent: false,
              fold: false,
              mentions: Vec::new(),
            },
          ),
          ChatSendRequest {
            mode: Some(ChatVoice::BotAccount),
            reply_to_message_id: Some(42),
            ..ChatSendRequest::new(
              -100,
              ChatSend::Photo {
                image_url: "https://example.com/picture.jpg".into(),
                caption: Some("A picture".into()),
              },
            )
          },
          ChatSendRequest::new(
            7,
            ChatSend::Photo {
              image_url: "/data/picture.png".into(),
              caption: None,
            },
          ),
          ChatSendRequest {
            mode: Some(ChatVoice::HumanReader),
            tag: Some("album-1".into()),
            reply_to_message_id: Some(43),
            account_id: Some(78),
            ..ChatSendRequest::new(
              -100,
              ChatSend::Album {
                items: vec![
                  AlbumItem::Address {
                    address: "https://example.com/one.jpg".into(),
                  },
                  AlbumItem::File(file("two.png", "image/png", &[0x89, b'P', b'N', b'G', 0, 255])),
                ],
                caption: Some("Two pictures".into()),
              },
            )
          },
          ChatSendRequest::new(
            7,
            ChatSend::Album {
              items: vec![AlbumItem::Address {
                address: "/data/one.jpg".into(),
              }],
              caption: None,
            },
          ),
          ChatSendRequest {
            reply_to_message_id: Some(44),
            ..ChatSendRequest::new(
              7,
              ChatSend::Document {
                bytes: b"%PDF-1.7 a document".to_vec().into(),
                file_name: "notes.pdf".into(),
              },
            )
          },
          ChatSendRequest::new(
            7,
            ChatSend::Audio {
              audio: vec![0xff, 0xfb, 0x90, 0x00].into(),
              file_name: "song.mp3".into(),
            },
          ),
          ChatSendRequest {
            mode: Some(ChatVoice::OwnAccount),
            reply_to_message_id: Some(45),
            ..ChatSendRequest::new(
              7,
              ChatSend::Voice {
                audio: vec![b'O', b'g', b'g', b'S', 0].into(),
                said: "Good morning".into(),
                caption: Some("A greeting".into()),
                transcript: Some("Good morning!".into()),
              },
            )
          },
          ChatSendRequest::new(
            7,
            ChatSend::Voice {
              audio: vec![1, 2, 3].into(),
              said: "Bye".into(),
              caption: None,
              transcript: None,
            },
          ),
          ChatSendRequest::new(
            7,
            ChatSend::Sticker(ChatSticker::Emoji {
              emoji: "\u{1f44d}".into(),
            }),
          ),
          ChatSendRequest::new(
            7,
            ChatSend::Sticker(ChatSticker::Item {
              item: StickerItem {
                id: "4412.emot_002.webp".into(),
                pack: Some("4412".into()),
                title: Some("Waving cat".into()),
                image_url: Some("https://example.com/4412/emot_002.webp".into()),
                thumbnail_url: Some("https://example.com/4412/emot_002_thumb.webp".into()),
              },
            }),
          ),
          ChatSendRequest::new(
            7,
            ChatSend::Reaction {
              message_id: 46,
              emoji: "\u{2764}".into(),
            },
          ),
          ChatSendRequest::new(
            7,
            ChatSend::Reaction {
              message_id: 46,
              emoji: String::new(),
            },
          ),
          ChatSendRequest::new(
            -100,
            ChatSend::Pin {
              message_id: 47,
              on: true,
              silent: true,
            },
          ),
          ChatSendRequest::new(
            -100,
            ChatSend::Pin {
              message_id: 47,
              on: false,
              silent: false,
            },
          ),
          ChatSendRequest {
            mode: Some(ChatVoice::Direct),
            ..ChatSendRequest::new(0, ChatSend::Typing { on: true })
          },
          ChatSendRequest::new(
            7,
            ChatSend::Edit {
              message_id: 48,
              text: "Said again".into(),
            },
          ),
          ChatSendRequest::new(7, ChatSend::Delete { message_id: 49 }),
        ]
      }

      fn missed() -> Vec<MissedPicture> {
        [
          MissedPictureReason::NotAnAddress,
          MissedPictureReason::OutsideDataRoot,
          MissedPictureReason::MissingFile,
          MissedPictureReason::Unfetched,
          MissedPictureReason::Platform {
            detail: "The platform took no picture that large.".into(),
          },
        ]
        .into_iter()
        .enumerate()
        .map(|(index, reason)| MissedPicture {
          address: format!("/data/picture-{index}.jpg"),
          reason,
        })
        .collect()
      }

      /// Every way a performed send comes out: with and without a number, and with missed pictures.
      pub fn sents() -> Vec<ChatSent> {
        vec![
          ChatSent {
            message_id: Some(501),
            missed: vec![],
          },
          ChatSent {
            message_id: None,
            missed: vec![],
          },
          ChatSent {
            message_id: Some(502),
            missed: missed(),
          },
        ]
      }

      /// The messages whose files are fetched again, by the path and query of the route.
      pub fn media_requests() -> Vec<ChatMediaRequest> {
        vec![
          ChatMediaRequest {
            room_id: -100,
            message_id: 60,
            sent_at: Some(1_760_000_100_000),
          },
          ChatMediaRequest {
            room_id: 7,
            message_id: 61,
            sent_at: None,
          },
        ]
      }

      pub fn files_queries() -> Vec<FilesQuery> {
        media_requests().into_iter().map(|request| FilesQuery { sent_at: request.sent_at }).collect()
      }

      pub fn fetched() -> Vec<MessageFile> {
        vec![
          message_file("photo-5", "picture.jpg", "image/jpeg", &[0xff, 0xd8, 0xff, 0xe0]),
          message_file("photo-6", "picture.png", "image/png", &[0x89, b'P']),
        ]
      }

      pub fn file_pages() -> Vec<Page<MessageFile>> {
        vec![
          Page {
            items: fetched(),
            more: false,
          },
          Page {
            items: kinded_files(),
            more: false,
          },
        ]
      }

      /// A provider that can do everything, in every mode, and one that is not configured and declares
      /// next to nothing. The stand-in provider over the loopback is the first.
      pub fn declarations() -> Vec<ChatDeclaration> {
        vec![
          ChatDeclaration {
            key: "stand-in".into(),
            label: label(),
            configured: None,
            modes: vec![
              ChatReadMode {
                voice: ChatVoice::BotAccount,
                reach: ChatReach::MentionsOnly,
                standing: ChatModeStanding::Active,
                reason: None,
                can_reply_to: true,
              },
              ChatReadMode {
                voice: ChatVoice::HumanReader,
                reach: ChatReach::AllMessages,
                standing: ChatModeStanding::Active,
                reason: None,
                can_reply_to: false,
              },
              ChatReadMode {
                voice: ChatVoice::HumanAvatar,
                reach: ChatReach::AllMessages,
                standing: ChatModeStanding::Inactive,
                reason: Some("No account is signed in.".into()),
                can_reply_to: true,
              },
              ChatReadMode {
                voice: ChatVoice::OwnAccount,
                reach: ChatReach::AllMessages,
                standing: ChatModeStanding::Unsupported,
                reason: Some("The platform's terms forbid it.".into()),
                can_reply_to: false,
              },
              ChatReadMode {
                voice: ChatVoice::Direct,
                reach: ChatReach::AllMessages,
                standing: ChatModeStanding::Active,
                reason: None,
                can_reply_to: true,
              },
            ],
            can: ChatCapability::ALL.iter().copied().collect(),
            dialect: ChatDialectDeclaration {
              name: "stand-in-markup".into(),
              limits: ChatDialectLimits {
                text: Some(4096),
                caption: Some(1024),
                album_photos: Some(10),
                file_bytes: Some(50_000_000),
              },
              writing: "Bold and links show; everything else is stripped.".into(),
              foldable: true,
            },
            shows: Some("Readers also see who is typing.".into()),
            numbering: ChatNumbering {
              rooms: ChatNumberSpace::Native,
              people: ChatNumberSpace::Assigned,
              messages: ChatNumberSpace::None,
              ranges: ChatNumberRanges {
                rooms: None,
                people: Some(ChatNumberRange { first: 1_000_001, last: 2_000_000 }),
              },
            },
            speakers: true,
            registration: None,
            node_probe: None,
            sign_in: None,
            account_ways: Vec::new(),
          },
          ChatDeclaration {
            key: "unset".into(),
            label: "Unset".into(),
            configured: Some("No token is set.".into()),
            modes: vec![],
            can: [ChatCapability::Text].into_iter().collect(),
            dialect: ChatDialectDeclaration {
              name: "plain".into(),
              limits: ChatDialectLimits::default(),
              writing: "This room shows no formatting.".into(),
              foldable: false,
            },
            shows: None,
            numbering: ChatNumbering {
              rooms: ChatNumberSpace::Native,
              people: ChatNumberSpace::Native,
              messages: ChatNumberSpace::Native,
              ranges: ChatNumberRanges::default(),
            },
            speakers: false,
            registration: None,
            node_probe: None,
            sign_in: None,
            account_ways: Vec::new(),
          },
        ]
      }

      pub fn healths() -> Vec<ChatHealth> {
        vec![
          ChatHealth {
            ready: true,
            reason: None,
            version: "1.0.0".into(),
          },
          ChatHealth::not_ready("1.0.0", "The platform connection is not open yet."),
        ]
      }

      /// The rooms the stand-in provider knows, one of each kind.
      pub fn provider_rooms() -> Vec<ProviderRoom> {
        vec![
          ProviderRoom {
            id: -100,
            owns: true,
            identity: Some(7001),
            private_to: None,
            title: Some("The garden".into()),
            modes: None,
          },
          ProviderRoom {
            id: 7,
            owns: false,
            identity: None,
            private_to: Some(42),
            title: None,
            modes: Some(vec![ChatVoice::HumanReader]),
          },
        ]
      }

      /// The queries for the rooms of the account, and below, the page answering each in the same order.
      pub fn account_room_queries() -> Vec<AccountRoomsQuery> {
        vec![
          AccountRoomsQuery::default(),
          AccountRoomsQuery {
            after: Some(-100),
            ..AccountRoomsQuery::default()
          },
          AccountRoomsQuery {
            limit: Some(1),
            ..AccountRoomsQuery::default()
          },
          AccountRoomsQuery {
            account_id: Some(77),
            messenger_mode: Some(ChatAccountWay::Node),
            messenger_node: Some("node-a".into()),
            ..AccountRoomsQuery::default()
          },
        ]
      }

      pub fn account_room_pages() -> Vec<Page<ProviderRoom>> {
        vec![
          Page {
            items: provider_rooms(),
            more: false,
          },
          Page {
            items: provider_rooms().split_off(1),
            more: false,
          },
          Page {
            items: provider_rooms()[..1].to_vec(),
            more: true,
          },
          Page {
            items: provider_rooms(),
            more: false,
          },
        ]
      }

      /// The contacts of the stand-in provider's account, one of each kind, one with a room and one without.
      pub fn contacts() -> Vec<ChatContact> {
        vec![
          ChatContact {
            id: 42,
            name: "A person".into(),
            kind: ChatContactKind::Person,
            room_id: Some(7),
          },
          ChatContact {
            id: 77,
            name: "A helper".into(),
            kind: ChatContactKind::Bot,
            room_id: None,
          },
        ]
      }

      /// The queries for the contacts of the account, the last naming the account it is for, and below, the
      /// page answering each in the same order.
      pub fn contact_queries() -> Vec<ContactsQuery> {
        vec![
          ContactsQuery::default(),
          ContactsQuery {
            after: Some(42),
            limit: None,
            account_id: None,
            ..ContactsQuery::default()
          },
          ContactsQuery {
            after: None,
            limit: Some(1),
            account_id: None,
            ..ContactsQuery::default()
          },
          ContactsQuery {
            after: None,
            limit: None,
            account_id: Some(77),
            messenger_mode: Some(ChatAccountWay::Own),
            messenger_handle: Some("someone".into()),
            messenger_node: None,
          },
        ]
      }

      /// The searches for people by name, the last for an account through a person's messenger account.
      pub fn people_queries() -> Vec<PeopleQuery> {
        vec![
          PeopleQuery::named("Someone"),
          PeopleQuery {
            name: "Someone Else".into(),
            account_id: Some(77),
            messenger_mode: Some(ChatAccountWay::Node),
            messenger_handle: None,
            messenger_node: Some("node-a".into()),
          },
        ]
      }

      /// The queries asking whose account a person's messenger account attaches as, and below, the answer to
      /// each in the same order: a node's account the provider tells, and a sign-in it cannot.
      pub fn attached_queries() -> Vec<AttachedQuery> {
        vec![
          AttachedQuery {
            account_id: Some(77),
            messenger_mode: ChatAccountWay::Node,
            messenger_handle: None,
            messenger_node: Some("node-a".into()),
          },
          AttachedQuery {
            account_id: None,
            messenger_mode: ChatAccountWay::Own,
            messenger_handle: Some("someone".into()),
            messenger_node: None,
          },
        ]
      }

      pub fn attached() -> Vec<ChatAttached> {
        vec![ChatAttached { person_id: Some(42) }, ChatAttached { person_id: None }]
      }

      pub fn contact_pages() -> Vec<Page<ChatContact>> {
        vec![
          Page {
            items: contacts(),
            more: false,
          },
          Page {
            items: contacts().split_off(1),
            more: false,
          },
          Page {
            items: contacts()[..1].to_vec(),
            more: true,
          },
          Page {
            items: contacts(),
            more: false,
          },
        ]
      }

      /// One start of each shape; each comes to the provider room at the same place.
      /// One start of each shape, the group's naming the account it is for.
      pub fn starts() -> Vec<ChatStartRequest> {
        vec![
          ChatStartRequest::new(ChatStart::OneToOne { contact_id: 42 }),
          ChatStartRequest {
            start: ChatStart::Group {
              title: "The garden".into(),
              contact_ids: vec![42, 77],
            },
            account_id: Some(77),
            messenger_account: Some(ChatMessengerAccount {
              mode: ChatAccountWay::Own,
              handle: Some("someone".into()),
              node: None,
            }),
          },
        ]
      }

      pub fn provider_private_rooms() -> Vec<ProviderPrivateRoom> {
        vec![ProviderPrivateRoom { room_id: Some(7) }, ProviderPrivateRoom { room_id: None }]
      }

      /// The texts read, and below, the reading of each in the same order.
      pub fn dialect_reads() -> Vec<DialectRead> {
        vec![
          DialectRead {
            text: "Some **bold** words".into(),
          },
          DialectRead {
            text: "A long answer\n\nin two parts".into(),
          },
        ]
      }

      pub fn dialect_readings() -> Vec<DialectReading> {
        vec![
          DialectReading {
            markup: ChatMarkup {
              markup: "Some <b>bold</b> words".into(),
              plain: "Some bold words".into(),
              formatted: true,
            },
            parts: vec!["Some **bold** words".into()],
            fold: None,
          },
          DialectReading {
            markup: ChatMarkup {
              markup: "A long answer\n\nin two parts".into(),
              plain: "A long answer\n\nin two parts".into(),
              formatted: false,
            },
            parts: vec!["A long answer".into(), "in two parts".into()],
            fold: Some("<details>A long answer\n\nin two parts</details>".into()),
          },
        ]
      }

      /// The markup checked, and below, the check of each in the same order.
      pub fn dialect_checks() -> Vec<DialectCheck> {
        vec![
          DialectCheck {
            markup: "Some <b>bold</b> words".into(),
          },
          DialectCheck {
            markup: "<b>open".into(),
          },
        ]
      }

      pub fn dialect_checkeds() -> Vec<DialectChecked> {
        vec![
          DialectChecked {
            fault: None,
            visible: "Some bold words".into(),
          },
          DialectChecked {
            fault: Some("A <b> is never closed.".into()),
            visible: "open".into(),
          },
        ]
      }

      /// The messages handed over, one of each origin, one with every field set, one carrying its files, one
      /// still gathering them and one whose gathering failed; each goes under its place in `KEYS`.
      pub fn handed_messages() -> Vec<HandedMessage> {
        vec![
          handed(MessageOrigin::Live, "Hello"),
          HandedMessage {
            sender_id: Some(42),
            sender_name: "Another person".into(),
            sent_at: 1_760_000_200_000,
            reply_to_message_id: Some(1),
            album: Some(2),
            mode: ChatVoice::HumanReader,
            context: InboundChatContext {
              room_title: Some("The garden".into()),
              sender_username: Some("another".into()),
              reply_to_sender_id: Some(7001),
              quoted_passage: Some("the chosen part".into()),
              spoken_text: Some("Look at this".into()),
              metadata: Some(json!({ "platform": { "kind": "photo", "sizes": [320, 1280] } })),
              carries_file: true,
              tag: Some("send-1".into()),
              place: Some(MessagePlace {
                latitude: 37.5,
                longitude: 127.25,
                live: true,
                title: Some("The garden gate".into()),
                address: Some("1 Garden Road".into()),
              }),
            },
            room: RoomFacts {
              identity: Some(7001),
              private_to: Some(42),
            },
            line: Some(MessageLine {
              code: "people-joined".into(),
              fields: json!({ "people": [{ "senderId": 43, "name": "A newcomer" }], "by": { "senderId": 42, "name": "Another person" } })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            }),
            ..handed(MessageOrigin::Edit, "[picture]")
          },
          HandedMessage {
            context: InboundChatContext {
              carries_file: true,
              ..InboundChatContext::default()
            },
            room: RoomFacts {
              identity: None,
              private_to: None,
            },
            files: vec![
              message_file("0", "notes.txt", "text/plain", b"some notes"),
              message_file("1", "tiny.png", "image/png", &[0x89, b'P', b'N', b'G']),
            ],
            ..handed(MessageOrigin::History, "Said long ago")
          },
          HandedMessage {
            gathering: true,
            ..handed(MessageOrigin::Live, "[file]")
          },
          HandedMessage {
            gather_failure: Some("The file is larger than the platform hands out.".into()),
            ..handed(MessageOrigin::Live, "[file]")
          },
        ]
      }

      pub fn gathered_patches() -> Vec<GatheredPatch> {
        vec![
          GatheredPatch::kept(vec![message_file("photo-2", "picture.jpg", "image/jpeg", &[0xff, 0xd8, 0xff])]),
          GatheredPatch::kept(kinded_files()),
          GatheredPatch::not_kept("The file is larger than the platform hands out."),
        ]
      }

      /// Every kind of file, each on one message file.
      pub fn kinded_files() -> Vec<MessageFile> {
        use ChatFileKind::*;
        [Photo, Video, RoundVideo, Animation, Audio, VoiceNote, Sticker, Document]
          .into_iter()
          .enumerate()
          .map(|(at, kind)| MessageFile {
            kind: Some(kind),
            ..message_file(&at.to_string(), "file.bin", "application/octet-stream", &[at as u8])
          })
          .collect()
      }

      /// The pictures the stand-in provider keeps, in the order a page answers them.
      pub fn avatars() -> Vec<ChatAvatar> {
        vec![
          ChatAvatar {
            kind: ChatAvatarKind::Room,
            id: -100,
            taken_at: 1_760_000_000_000,
          },
          ChatAvatar {
            kind: ChatAvatarKind::Person,
            id: 42,
            taken_at: 1_760_000_100_000,
          },
        ]
      }

      /// The queries for pictures, and below, the page answering each in the same order.
      pub fn avatar_queries() -> Vec<AvatarsQuery> {
        vec![
          AvatarsQuery::default(),
          AvatarsQuery {
            after: Some(1_760_000_000_000),
            limit: Some(1),
          },
          AvatarsQuery {
            after: None,
            limit: Some(1),
          },
        ]
      }

      pub fn avatar_pages() -> Vec<Page<ChatAvatar>> {
        vec![
          Page {
            items: avatars(),
            more: false,
          },
          Page {
            items: avatars().split_off(1),
            more: false,
          },
          Page {
            items: avatars()[..1].to_vec(),
            more: true,
          },
        ]
      }

      pub fn avatar_changes() -> Vec<AvatarChange> {
        vec![AvatarChange {
          via: "stand-in".into(),
          room_ids: vec![-100],
          person_ids: vec![42, 43],
        }]
      }

      pub fn reaction_changes() -> Vec<ReactionChange> {
        vec![ReactionChange {
          via: "stand-in".into(),
          room_id: -100,
          message_id: 7,
          stamp: None,
          reactions: vec![
            PersonReactions {
              person_id: Some(42),
              emojis: vec!["\u{1F44D}".into()],
            },
            PersonReactions {
              person_id: None,
              emojis: vec![],
            },
          ],
          whole: true,
        }]
      }

      pub fn room_moves() -> Vec<RoomMove> {
        vec![
          RoomMove {
            via: "stand-in".into(),
            from_room_id: 42,
            to_room_id: -8_000,
            numbers: vec![NumberSpan {
              first: -1_000_000_000,
              last: -1,
              add: 1_000_000_000,
            }],
          },
          RoomMove {
            via: "stand-in".into(),
            from_room_id: 43,
            to_room_id: -8_001,
            numbers: vec![],
          },
        ]
      }

      pub fn deletions() -> Vec<Deletion> {
        vec![Deletion {
          via: "stand-in".into(),
          room_id: -100,
          message_ids: vec![7, 8],
          stamps: vec![MessageStamp {
            sender_id: 42,
            sent_at: 1_700_000_000_000,
          }],
        }]
      }

      /// A mark told on with its own life, and one told off that names none.
      pub fn typing_marks() -> Vec<TypingMark> {
        vec![
          TypingMark {
            via: "stand-in".into(),
            room_id: -100,
            person_id: 42,
            on: true,
            lasts_ms: Some(5_000),
          },
          TypingMark {
            via: "stand-in".into(),
            room_id: -100,
            person_id: 42,
            on: false,
            lasts_ms: None,
          },
        ]
      }

      /// A count named by its number, one by its stamp, and one nobody else has read yet.
      pub fn read_changes() -> Vec<ReadChange> {
        vec![ReadChange {
          via: "stand-in".into(),
          room_id: -100,
          reads: vec![
            MessageReads {
              message_id: 7,
              stamp: None,
              readers: 3,
            },
            MessageReads {
              message_id: 0,
              stamp: Some(MessageStamp {
                sender_id: 42,
                sent_at: 1_700_000_000_000,
              }),
              readers: 1,
            },
            MessageReads {
              message_id: 8,
              stamp: None,
              readers: 0,
            },
          ],
        }]
      }

      /// A whole list holding every presence state, one with a moment last seen and the rest with none,
      /// and a change of one person that is not whole.
      pub fn presence_changes() -> Vec<PresenceChange> {
        let person = |person_id, state, last_seen_at| PersonPresence {
          person_id,
          presence: ChatPresence { state, last_seen_at },
        };
        vec![
          PresenceChange {
            via: "stand-in".into(),
            people: vec![
              person(42, ChatPresenceState::Online, None),
              person(43, ChatPresenceState::Away, None),
              person(44, ChatPresenceState::Offline, Some(1_700_000_000_000)),
            ],
            whole: true,
          },
          PresenceChange {
            via: "stand-in".into(),
            people: vec![person(43, ChatPresenceState::Online, None)],
            whole: false,
          },
        ]
      }

      pub fn room_queries() -> Vec<RoomQuery> {
        vec![RoomQuery {
          via: "stand-in".into(),
        }]
      }

      /// The rooms the stand-in receiving side holds, in ascending order of number.
      pub fn receiver_rooms() -> Vec<ReceiverRoom> {
        vec![
          ReceiverRoom {
            id: -100,
            listened: true,
            read: true,
            oldest_message_id: Some(1),
            oldest_sent_at: Some(1_760_000_000_000),
          },
          ReceiverRoom {
            id: 7,
            listened: false,
            read: false,
            oldest_message_id: None,
            oldest_sent_at: None,
          },
        ]
      }

      /// The queries for rooms to read back, and below, the page answering each in the same order.
      pub fn rooms_queries() -> Vec<RoomsQuery> {
        vec![
          RoomsQuery {
            via: "stand-in".into(),
            after: None,
            limit: None,
          },
          RoomsQuery {
            via: "stand-in".into(),
            after: Some(-100),
            limit: Some(1),
          },
          RoomsQuery {
            via: "stand-in".into(),
            after: None,
            limit: Some(1),
          },
        ]
      }

      pub fn room_pages() -> Vec<Page<ReceiverRoom>> {
        vec![
          Page {
            items: receiver_rooms(),
            more: false,
          },
          Page {
            items: receiver_rooms().split_off(1),
            more: false,
          },
          Page {
            items: receiver_rooms()[..1].to_vec(),
            more: true,
          },
        ]
      }

      /// The query a provider asks one person's account with.
      pub fn account_queries() -> Vec<AccountQuery> {
        vec![AccountQuery {
          via: "stand-in".into(),
        }]
      }

      /// The queries for the accounts to read, and below, the page answering each in the same order.
      pub fn accounts_queries() -> Vec<AccountsQuery> {
        vec![
          AccountsQuery {
            via: "stand-in".into(),
            after: None,
            limit: None,
          },
          AccountsQuery {
            via: "stand-in".into(),
            after: Some(77),
            limit: Some(1),
          },
        ]
      }

      pub fn account_pages() -> Vec<Page<ReceiverAccount>> {
        vec![
          Page {
            items: receiver_accounts(),
            more: false,
          },
          Page {
            items: receiver_accounts()[1..].to_vec(),
            more: false,
          },
        ]
      }

      /// A person's own PC as the stand-in receiving side holds it, for a look on their own sign-in alone.
      pub fn own_nodes() -> Vec<OwnNode> {
        vec![OwnNode {
          account_id: 79,
          node: "desk-pc".into(),
        }]
      }

      /// The person accounts whose rooms the stand-in receiving side asks to be read.
      pub fn receiver_accounts() -> Vec<ReceiverAccount> {
        vec![
          ReceiverAccount {
            account_id: 77,
            mode: ChatAccountWay::Node,
            handle: None,
            node: Some("jake-pc".into()),
            rooms: receiver_rooms()[..1].to_vec(),
          },
          ReceiverAccount {
            account_id: 78,
            mode: ChatAccountWay::Own,
            handle: Some("someone".into()),
            node: None,
            rooms: vec![],
          },
        ]
      }

      /// The query of a hand-over read through a person's account, and the one of the provider's own.
      pub fn handover_queries() -> Vec<HandoverQuery> {
        vec![
          HandoverQuery {
            account_id: None,
          },
          HandoverQuery {
            account_id: Some(77),
          },
        ]
      }

      /// The error shape with every code, the refusals' among them.
      pub fn wire_errors() -> Vec<WireError> {
        vec![
          WireError::new(ErrorCode::BadRequest, "The body is not the shape this route takes."),
          WireError::new(ErrorCode::Unauthorized, "The bearer token is missing or wrong."),
          WireError::new(ErrorCode::Forbidden, "This token may not do that."),
          WireError::new(ErrorCode::NoRoute, "There is no route at GET /nowhere."),
          WireError::new(ErrorCode::NotFound, "No profile picture is kept for room 7."),
          WireError::new(ErrorCode::Conflict, "The message promised no files."),
          WireError::new(ErrorCode::Gone, "Stand-in: That message can no longer be edited."),
          WireError::new(ErrorCode::TooLarge, "The body is over the route's ceiling."),
          WireError::new(ErrorCode::Failed, "The archive could not be written."),
          WireError::new(ErrorCode::UpstreamFailed, "The store behind the receiving side failed."),
          WireError::new(ErrorCode::NotReady, "The receiving side is still starting."),
          WireError::new(ErrorCode::Unavailable, "The platform no longer keeps that file."),
          WireError::new(ErrorCode::UnsupportedCapability, "Stand-in cannot send a sticker."),
          WireError::new(ErrorCode::NoPictureSent, "Stand-in: no picture was sent."),
          WireError::new(ErrorCode::SpeakerNotAllowed, "Stand-in cannot send in the name of helper."),
          WireError::new(
            ErrorCode::SpeakerUnnumbered,
            "Stand-in has no number for helper, so it cannot send in that name.",
          ),
          WireError::new(ErrorCode::ReadOnly, "Stand-in: The room is only read."),
          WireError::new(ErrorCode::AccountRequired, "Stand-in: The send names no account."),
          WireError::new(ErrorCode::AccountUnavailable, "Stand-in: The account is signed out."),
          WireError::new(ErrorCode::Unchangeable, "Stand-in: The message is another person's."),
          WireError::new(ErrorCode::Platform, "Stand-in: That message cannot be pinned."),
        ]
      }
    }
  };
}

fixtures!(on_provider, bmo_chat);
fixtures!(on_client, bmo_chat_client);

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

/// What the stand-in provider's sends come to, in turn: every performed send, then every refusal.
fn send_outcomes() -> Vec<bmo_chat::ChatSendResult> {
  use bmo_chat::ChatSendResult;
  let sent = on_provider::sents().into_iter().map(ChatSendResult::Sent);
  sent.chain(refusals().into_iter().map(ChatSendResult::Refused)).collect()
}

/// What the stand-in provider's fetches come to, in turn: the files, the files withheld, and two refusals.
fn media_outcomes() -> Vec<bmo_chat::ChatMediaResult> {
  use bmo_chat::ChatMediaResult;
  let mut refusals = refusals();
  vec![
    ChatMediaResult::Fetched(on_provider::fetched()),
    ChatMediaResult::Unavailable {
      reason: "The platform no longer keeps that file.".into(),
    },
    ChatMediaResult::Refused(refusals.remove(0)),
    ChatMediaResult::Refused(refusals.pop().expect("a refusal that the message is gone")),
  ]
}

/// The provider's error shape as the client reads it, with the status the client expects for its code.
fn as_the_client_reads(error: bmo_chat::WireError) -> (u16, bmo_chat_client::WireError) {
  let read: bmo_chat_client::WireError =
    serde_json::from_value(serde_json::to_value(error).unwrap()).expect("the client reads the error shape");
  (read.code.status(), read)
}

/// The client's failure as the status and the error shape it was answered with.
fn answered_with(failure: bmo_chat_client::ClientFailure) -> (u16, bmo_chat_client::WireError) {
  match failure {
    bmo_chat_client::ClientFailure::Answered {
      status,
      answer: Some(answer),
      ..
    } => (status, answer),
    other => panic!("the router answered in the error shape, so the client says so: {other:?}"),
  }
}

/// The link's failure as the status and the error shape it was answered with.
fn link_answered_with(failure: bmo_chat::ChatFailure) -> (u16, Option<bmo_chat::WireError>) {
  match failure.downcast_ref::<bmo_chat::LinkFailure>() {
    Some(bmo_chat::LinkFailure::Answered { status, answer, .. }) => (*status, answer.clone()),
    other => panic!("the receiving side answered, so the link says so: {other:?}"),
  }
}

/// A waiter for both crates' patience that fails the test if it is ever asked to wait. The patience every
/// test gives offers a request once, so nothing waits on the real clock.
struct NeverWaits;

#[async_trait]
impl bmo_chat::ChatWait for NeverWaits {
  async fn wait(&self, interval: Duration) {
    panic!("a request was offered again after {interval:?}");
  }
}

#[async_trait]
impl bmo_chat_client::ChatWait for NeverWaits {
  async fn wait(&self, interval: Duration) {
    panic!("a request was offered again after {interval:?}");
  }
}

fn client_to(base: String, token: &str) -> bmo_chat_client::ChatProviderClient {
  bmo_chat_client::ChatProviderClient::new(base, token).with_patience(bmo_chat_client::ChatPatience {
    window: Duration::ZERO,
    every: Duration::ZERO,
    waiter: Arc::new(NeverWaits),
  })
}

fn link_to(base: String, token: &str) -> bmo_chat::ChatReceiverLink {
  bmo_chat::ChatReceiverLink::new(base, token).with_patience(bmo_chat::ChatPatience {
    window: Duration::ZERO,
    every: Duration::ZERO,
    waiter: Arc::new(NeverWaits),
  })
}

/// A server on the loopback, until it is closed.
struct Listening {
  address: SocketAddr,
  stop: oneshot::Sender<()>,
  served: JoinHandle<()>,
}

impl Listening {
  async fn start(router: Router) -> Self {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("the loopback takes a listener");
    let address = listener.local_addr().expect("a bound listener has an address");
    let (stop, stopped) = oneshot::channel::<()>();
    let served = tokio::spawn(async move {
      axum::serve(listener, router)
        .with_graceful_shutdown(async {
          stopped.await.ok();
        })
        .await
        .expect("the server runs");
    });
    Self {
      address,
      stop,
      served,
    }
  }

  /// The base address of what is mounted under `prefix`, written with a closing slash as a configuration
  /// might give it.
  fn base(&self, prefix: &str) -> String {
    format!("http://{}/{prefix}/", self.address)
  }

  async fn close(self) {
    self.stop.send(()).ok();
    self.served.await.expect("the server stops cleanly");
  }
}

/// A stand-in dialect: its declaration is the stand-in provider's fixture, and it reads and checks the
/// fixtures' texts as the fixtures say.
struct StandDialect {
  declared: bmo_chat::ChatDialectDeclaration,
}

impl StandDialect {
  fn reading(markdown: &str) -> bmo_chat::DialectReading {
    let index = on_provider::dialect_reads()
      .iter()
      .position(|read| read.text == markdown)
      .unwrap_or_else(|| panic!("the dialect was asked to read a text no fixture has: {markdown:?}"));
    on_provider::dialect_readings().swap_remove(index)
  }

  fn checked(markup: &str) -> bmo_chat::DialectChecked {
    let index = on_provider::dialect_checks()
      .iter()
      .position(|check| check.markup == markup)
      .unwrap_or_else(|| panic!("the dialect was asked to check markup no fixture has: {markup:?}"));
    on_provider::dialect_checkeds().swap_remove(index)
  }
}

impl bmo_chat::ChatDialect for StandDialect {
  fn name(&self) -> &str {
    &self.declared.name
  }

  fn limits(&self) -> bmo_chat::ChatDialectLimits {
    self.declared.limits
  }

  fn writing(&self) -> &str {
    &self.declared.writing
  }

  fn foldable(&self) -> bool {
    self.declared.foldable
  }

  fn convert(&self, markdown: &str) -> bmo_chat::ChatMarkup {
    Self::reading(markdown).markup
  }

  fn parts(&self, markdown: &str) -> Vec<String> {
    Self::reading(markdown).parts
  }

  fn fault(&self, markup: &str) -> Option<String> {
    Self::checked(markup).fault
  }

  fn fold(&self, markdown: &str) -> Option<String> {
    Self::reading(markdown).fold
  }

  fn visible(&self, markup: &str) -> String {
    Self::checked(markup).visible
  }
}

/// A stand-in provider that declares itself as the first declaration fixture. It answers each send and
/// fetch with the next result fixture, a room with the room fixture of its number, and keeps everything it
/// was asked.
struct Stand {
  declared: bmo_chat::ChatDeclaration,
  dialect: StandDialect,
  configured: Mutex<Option<String>>,
  failing: AtomicBool,
  sends: Mutex<Vec<bmo_chat::ChatSendRequest>>,
  fetches: Mutex<Vec<bmo_chat::ChatMediaRequest>>,
  rooms: Mutex<Vec<i64>>,
  contacts_for: Mutex<Vec<(Option<i64>, Option<bmo_chat::ChatMessengerAccount>)>>,
  attached_for: Mutex<Vec<(Option<i64>, bmo_chat::ChatMessengerAccount)>>,
  people: Mutex<Vec<i64>>,
}

impl Stand {
  fn new() -> Self {
    let declared = on_provider::declarations().swap_remove(0);
    Self {
      dialect: StandDialect {
        declared: declared.dialect.clone(),
      },
      configured: Mutex::new(declared.configured.clone()),
      declared,
      failing: AtomicBool::new(false),
      sends: Mutex::default(),
      fetches: Mutex::default(),
      rooms: Mutex::default(),
      contacts_for: Mutex::default(),
      attached_for: Mutex::default(),
      people: Mutex::default(),
    }
  }
}

#[async_trait]
impl bmo_chat::ChatProvider for Stand {
  fn key(&self) -> &str {
    &self.declared.key
  }

  fn label(&self) -> &str {
    &self.declared.label
  }

  fn version(&self) -> &str {
    "1.0.0"
  }

  fn configured(&self) -> Option<String> {
    self.configured.lock().unwrap().clone()
  }

  async fn start(&self, _receiver: Arc<dyn bmo_chat::ChatReceiver>) -> Result<(), bmo_chat::ChatFailure> {
    Ok(())
  }

  async fn stop(&self) {}

  fn modes(&self) -> Vec<bmo_chat::ChatReadMode> {
    self.declared.modes.clone()
  }

  fn can(&self) -> BTreeSet<bmo_chat::ChatCapability> {
    self.declared.can.clone()
  }

  fn dialect(&self) -> &dyn bmo_chat::ChatDialect {
    &self.dialect
  }

  fn shows(&self) -> Option<String> {
    self.declared.shows.clone()
  }

  fn numbering(&self) -> bmo_chat::ChatNumbering {
    self.declared.numbering
  }

  fn speakers(&self) -> bool {
    self.declared.speakers
  }

  async fn room(&self, room_id: i64) -> Result<Option<bmo_chat::ProviderRoom>, bmo_chat::ChatFailure> {
    self.rooms.lock().unwrap().push(room_id);
    Ok(on_provider::provider_rooms().into_iter().find(|room| room.id == room_id))
  }

  async fn account_rooms(&self) -> Result<Vec<bmo_chat::ProviderRoom>, bmo_chat::ChatFailure> {
    let mut listed = on_provider::provider_rooms();
    listed.reverse();
    Ok(listed)
  }

  fn attaches_people(&self) -> bool {
    true
  }

  async fn contacts_through(
    &self,
    account_id: Option<i64>,
    messenger: Option<&bmo_chat::ChatMessengerAccount>,
  ) -> Result<Vec<bmo_chat::ChatContact>, bmo_chat::ChatFailure> {
    self.contacts_for.lock().unwrap().push((account_id, messenger.cloned()));
    let mut listed = on_provider::contacts();
    listed.reverse();
    Ok(listed)
  }

  async fn attached_person(
    &self,
    account_id: Option<i64>,
    messenger: &bmo_chat::ChatMessengerAccount,
  ) -> Result<Option<i64>, bmo_chat::ChatFailure> {
    self.attached_for.lock().unwrap().push((account_id, messenger.clone()));
    let position = on_provider::attached_queries()
      .iter()
      .position(|query| query.messenger_account() == *messenger)
      .expect("a fixture's messenger account");
    Ok(on_provider::attached()[position].person_id)
  }

  async fn start_chat(
    &self,
    start: bmo_chat::ChatStartRequest,
  ) -> Result<bmo_chat::ChatStartResult, bmo_chat::ChatFailure> {
    let at = on_provider::starts()
      .iter()
      .position(|one| *one == start)
      .expect("a start of the fixtures");
    Ok(bmo_chat::ChatStartResult::Started(on_provider::provider_rooms().swap_remove(at)))
  }

  async fn private_room(&self, person: i64) -> Result<Option<i64>, bmo_chat::ChatFailure> {
    self.people.lock().unwrap().push(person);
    let rooms = on_provider::provider_private_rooms();
    Ok(rooms[usize::try_from(person - FIRST_PERSON).expect("a person of the fixtures")].room_id)
  }

  async fn send(
    &self,
    request: bmo_chat::ChatSendRequest,
  ) -> Result<bmo_chat::ChatSendResult, bmo_chat::ChatFailure> {
    if self.failing.load(Ordering::SeqCst) {
      return Err("The platform dropped the connection.".into());
    }
    let mut sends = self.sends.lock().unwrap();
    let mut results = send_outcomes();
    let answer = results.swap_remove(sends.len() % results.len());
    sends.push(request);
    Ok(answer)
  }

  async fn avatars(&self) -> Result<Vec<bmo_chat::ChatAvatar>, bmo_chat::ChatFailure> {
    let mut kept = on_provider::avatars();
    kept.reverse();
    Ok(kept)
  }

  async fn avatar(
    &self,
    kind: bmo_chat::ChatAvatarKind,
    id: i64,
  ) -> Result<Option<bmo_chat::ChatPicture>, bmo_chat::ChatFailure> {
    Ok((kind == bmo_chat::ChatAvatarKind::Room && id == -100).then(kept_picture))
  }

  async fn fetch_media(
    &self,
    request: bmo_chat::ChatMediaRequest,
  ) -> Result<bmo_chat::ChatMediaResult, bmo_chat::ChatFailure> {
    let mut fetches = self.fetches.lock().unwrap();
    let mut results = media_outcomes();
    let answer = results.swap_remove(fetches.len() % results.len());
    fetches.push(request);
    Ok(answer)
  }
}

/// The stand-in provider behind the real provider router, mounted under a prefix on the loopback.
async fn serve_stand() -> (Arc<Stand>, Listening) {
  let stand = Arc::new(Stand::new());
  let router = Router::new().nest("/provider", bmo_chat::provider_router(stand.clone(), TOKEN));
  (stand, Listening::start(router).await)
}

#[tokio::test]
async fn every_provider_route_is_served_by_the_real_router_and_answered_to_the_real_client() {
  let (stand, listening) = serve_stand().await;
  let client = client_to(listening.base("provider"), TOKEN);

  assert_eq!(client.declaration().await.unwrap(), on_client::declarations().swap_remove(0));
  assert_eq!(client.health().await.unwrap(), on_client::healths().swap_remove(0));

  let outcomes = send_outcomes();
  assert!(on_client::sends().len() >= outcomes.len(), "every outcome is answered at least once");
  for (index, request) in on_client::sends().iter().enumerate() {
    let result = client.send(request).await;
    match &outcomes[index % outcomes.len()] {
      bmo_chat::ChatSendResult::Sent(_) => {
        let sent = on_client::sents().swap_remove(index % outcomes.len());
        assert_eq!(result.unwrap(), sent, "send {index}");
      }
      bmo_chat::ChatSendResult::Refused(refusal) => assert_eq!(
        answered_with(result.unwrap_err()),
        as_the_client_reads(refusal.clone().into()),
        "send {index}"
      ),
    }
  }
  assert_eq!(*stand.sends.lock().unwrap(), on_provider::sends());

  let requests = on_client::media_requests();
  let outcomes = media_outcomes();
  let fetched = requests.len().max(outcomes.len());
  for index in 0..fetched {
    let result = client.message_files(&requests[index % requests.len()]).await;
    let refused = match &outcomes[index % outcomes.len()] {
      bmo_chat::ChatMediaResult::Fetched(_) => {
        assert_eq!(result.unwrap(), on_client::file_pages().swap_remove(0), "files {index}");
        continue;
      }
      bmo_chat::ChatMediaResult::Unavailable { reason } => {
        bmo_chat::WireError::new(bmo_chat::ErrorCode::Unavailable, reason.clone())
      }
      bmo_chat::ChatMediaResult::Refused(refusal) => refusal.clone().into(),
    };
    assert_eq!(answered_with(result.unwrap_err()), as_the_client_reads(refused), "files {index}");
  }
  let provider_requests = on_provider::media_requests();
  let heard: Vec<_> =
    (0..fetched).map(|index| provider_requests[index % provider_requests.len()]).collect();
  assert_eq!(*stand.fetches.lock().unwrap(), heard);

  for room in on_client::provider_rooms() {
    assert_eq!(client.room(room.id).await.unwrap(), room);
  }
  let unknown = answered_with(client.room(13).await.unwrap_err());
  assert_eq!(
    unknown,
    (
      404,
      bmo_chat_client::WireError::new(bmo_chat_client::ErrorCode::NotFound, "Nothing is known of room 13.")
    )
  );
  let asked: Vec<i64> = on_provider::provider_rooms().iter().map(|room| room.id).chain([13]).collect();
  assert_eq!(*stand.rooms.lock().unwrap(), asked);
  let rooms = on_client::provider_private_rooms();
  let people: Vec<i64> = (FIRST_PERSON..).take(rooms.len()).collect();
  for (person, room) in people.iter().zip(rooms) {
    assert_eq!(client.private_room(*person).await.unwrap(), room);
  }
  assert_eq!(*stand.people.lock().unwrap(), people);
  for (query, page) in on_client::account_room_queries().iter().zip(on_client::account_room_pages()) {
    assert_eq!(client.account_rooms(query).await.unwrap(), page, "{query:?}");
  }
  for (query, page) in on_client::contact_queries().iter().zip(on_client::contact_pages()) {
    assert_eq!(client.contacts(query).await.unwrap(), page, "{query:?}");
  }
  let accounts: Vec<(Option<i64>, Option<bmo_chat::ChatMessengerAccount>)> = on_provider::contact_queries()
    .iter()
    .map(|query| (query.account_id, query.messenger_account().unwrap()))
    .collect();
  assert_eq!(*stand.contacts_for.lock().unwrap(), accounts);
  for (query, attached) in on_client::attached_queries().iter().zip(on_client::attached()) {
    assert_eq!(client.attached_person(query).await.unwrap(), attached, "{query:?}");
  }
  let attaching: Vec<(Option<i64>, bmo_chat::ChatMessengerAccount)> = on_provider::attached_queries()
    .iter()
    .map(|query| (query.account_id, query.messenger_account()))
    .collect();
  assert_eq!(*stand.attached_for.lock().unwrap(), attaching);
  for (start, room) in on_client::starts().iter().zip(on_client::provider_rooms()) {
    assert_eq!(client.start_chat(start).await.unwrap(), room, "{start:?}");
  }

  for (read, reading) in on_client::dialect_reads().into_iter().zip(on_client::dialect_readings()) {
    assert_eq!(client.dialect_reading(read.text).await.unwrap(), reading);
  }
  for (check, checked) in on_client::dialect_checks().into_iter().zip(on_client::dialect_checkeds()) {
    assert_eq!(client.dialect_check(check.markup).await.unwrap(), checked);
  }

  drop(client);
  listening.close().await;
}

#[tokio::test]
async fn the_real_routers_errors_reach_the_real_client_in_the_error_shape() {
  use bmo_chat_client::{ClientFailure, ErrorCode, WireError};

  let (stand, listening) = serve_stand().await;
  let client = client_to(listening.base("provider"), TOKEN);
  let answered = |failure: ClientFailure| match failure {
    ClientFailure::Answered { status, answer, .. } => (status, answer),
    other => panic!("the router answered, so the client says so: {other:?}"),
  };
  let send = on_client::sends().swap_remove(0);

  let stranger = client_to(listening.base("provider"), "a-wrong-token");
  let (status, answer) = answered(stranger.send(&send).await.unwrap_err());
  assert_eq!(status, 401);
  assert_eq!(
    answer,
    Some(WireError::new(ErrorCode::Unauthorized, "The bearer token is missing or wrong."))
  );

  *stand.configured.lock().unwrap() = Some("The platform connection is not open yet.".into());
  assert_eq!(client.health().await.unwrap(), on_client::healths().swap_remove(1));
  let (status, answer) = answered(client.send(&send).await.unwrap_err());
  assert_eq!(status, 503);
  let not_ready = "Stand-in is not ready yet: The platform connection is not open yet.";
  assert_eq!(answer, Some(WireError::new(ErrorCode::NotReady, not_ready)));
  let (status, _) = answered(client.room(7).await.unwrap_err());
  assert_eq!(status, 503);

  *stand.configured.lock().unwrap() = None;
  assert_eq!(client.health().await.unwrap(), on_client::healths().swap_remove(0));
  stand.failing.store(true, Ordering::SeqCst);
  let (status, answer) = answered(client.send(&send).await.unwrap_err());
  assert_eq!(status, 500);
  assert_eq!(answer, Some(WireError::new(ErrorCode::Failed, "The platform dropped the connection.")));
  assert!(stand.sends.lock().unwrap().is_empty(), "no send reached the provider's own sending");
  assert!(
    stand.rooms.lock().unwrap().is_empty(),
    "no room question reached a provider that was not ready"
  );

  drop((client, stranger));
  listening.close().await;
}

/// The picture the stand-in provider keeps for room -100.
fn kept_picture() -> bmo_chat::ChatPicture {
  bmo_chat::ChatPicture {
    mime: "image/jpeg".into(),
    bytes: vec![0xff, 0xd8, 0xff],
  }
}

#[tokio::test]
async fn the_avatar_routes_are_served_by_the_real_router_and_read_by_the_real_client() {
  use bmo_chat_client::{ChatAvatarKind, ChatPicture, ClientFailure, ErrorCode, WireError};

  let (_stand, listening) = serve_stand().await;
  let client = client_to(listening.base("provider"), TOKEN);
  for (query, page) in on_client::avatar_queries().iter().zip(on_client::avatar_pages()) {
    assert_eq!(client.avatars(query).await.unwrap(), page, "{query:?}");
  }
  assert_eq!(
    client.avatar(ChatAvatarKind::Room, -100).await.unwrap(),
    Some(ChatPicture {
      mime: "image/jpeg".into(),
      bytes: vec![0xff, 0xd8, 0xff],
    })
  );
  assert_eq!(client.avatar(ChatAvatarKind::Person, 42).await.unwrap(), None);

  let http = reqwest::Client::builder().no_proxy().build().expect("a plain client builds");
  let base = listening.base("provider");
  let answer = http
    .get(format!("{base}people/someone/avatar"))
    .bearer_auth(TOKEN)
    .send()
    .await
    .expect("the router answers");
  assert_eq!(answer.status().as_u16(), 404);
  let body = answer.bytes().await.expect("the answer has a body");
  let read: WireError = serde_json::from_slice(&body).expect("the body is the error shape");
  assert_eq!(
    read,
    WireError::new(ErrorCode::NoRoute, "There is no route at GET /people/someone/avatar.")
  );
  let stranger = client_to(listening.base("provider"), "a-wrong-token");
  let failure = stranger.avatar(ChatAvatarKind::Room, -100).await.unwrap_err();
  assert!(matches!(failure, ClientFailure::Answered { status: 401, .. }), "{failure:?}");

  drop((client, stranger, http));
  listening.close().await;
}

/// What the stand-in receiving side took, by the call it came in on.
#[derive(Debug, Clone, PartialEq)]
enum Took {
  HandOver(i64, i64, Option<i64>, Box<bmo_chat_client::HandedMessage>),
  Gathered(i64, i64, bmo_chat_client::GatheredPatch),
  AvatarsChanged(bmo_chat_client::AvatarChange),
  ReactionsChanged(bmo_chat_client::ReactionChange),
  Deleted(bmo_chat_client::Deletion),
  RoomMoved(bmo_chat_client::RoomMove),
  TypingMarked(bmo_chat_client::TypingMark),
  PresenceChanged(bmo_chat_client::PresenceChange),
  ReadsChanged(bmo_chat_client::ReadChange),
  Room(i64, bmo_chat_client::RoomQuery),
  Rooms(bmo_chat_client::RoomsQuery),
  Accounts(bmo_chat_client::AccountsQuery),
  Account(i64, bmo_chat_client::AccountQuery),
}

/// A stand-in receiving side that keeps every call and the messages it is handed, or answers each call with
/// the error it is set to give.
#[derive(Default)]
struct Taker {
  took: Mutex<Vec<Took>>,
  held: Mutex<Vec<((i64, i64), bmo_chat_client::HandedMessage)>>,
  refusing: Mutex<Option<bmo_chat_client::WireError>>,
}

impl Taker {
  fn take(&self, took: Took) -> Result<(), bmo_chat_client::WireError> {
    if let Some(error) = self.refusing.lock().unwrap().clone() {
      return Err(error);
    }
    self.took.lock().unwrap().push(took);
    Ok(())
  }
}

#[async_trait]
impl bmo_chat_client::ChatReceiver for Taker {
  /// A message held already is answered as held, and nothing else changes.
  async fn hand_over(
    &self,
    room_id: i64,
    message_id: i64,
    account_id: Option<i64>,
    message: bmo_chat_client::HandedMessage,
  ) -> Result<bmo_chat_client::HeldMessage, bmo_chat_client::WireError> {
    self.take(Took::HandOver(room_id, message_id, account_id, Box::new(message.clone())))?;
    let mut held = self.held.lock().unwrap();
    if let Some((_, kept)) = held.iter().find(|(key, _)| *key == (room_id, message_id)) {
      return Ok(bmo_chat_client::HeldMessage {
        created: false,
        message: kept.clone(),
      });
    }
    held.push(((room_id, message_id), message.clone()));
    Ok(bmo_chat_client::HeldMessage {
      created: true,
      message,
    })
  }

  async fn gathered(
    &self,
    room_id: i64,
    message_id: i64,
    patch: bmo_chat_client::GatheredPatch,
  ) -> Result<bmo_chat_client::HandedMessage, bmo_chat_client::WireError> {
    self.take(Took::Gathered(room_id, message_id, patch.clone()))?;
    let held = self.held.lock().unwrap();
    let (_, kept) = held.iter().find(|(key, _)| *key == (room_id, message_id)).ok_or_else(|| {
      bmo_chat_client::WireError::new(bmo_chat_client::ErrorCode::NotFound, "No such message is held.")
    })?;
    Ok(bmo_chat_client::HandedMessage {
      files: patch.files,
      gather_failure: patch.gather_failure,
      gathering: false,
      ..kept.clone()
    })
  }

  async fn avatars_changed(
    &self,
    change: bmo_chat_client::AvatarChange,
  ) -> Result<(), bmo_chat_client::WireError> {
    self.take(Took::AvatarsChanged(change))
  }

  async fn reactions_changed(
    &self,
    change: bmo_chat_client::ReactionChange,
  ) -> Result<(), bmo_chat_client::WireError> {
    self.take(Took::ReactionsChanged(change))
  }

  async fn deleted(&self, deletion: bmo_chat_client::Deletion) -> Result<(), bmo_chat_client::WireError> {
    self.take(Took::Deleted(deletion))
  }

  async fn room_moved(&self, moved: bmo_chat_client::RoomMove) -> Result<(), bmo_chat_client::WireError> {
    self.take(Took::RoomMoved(moved))
  }

  async fn typing_marked(
    &self,
    mark: bmo_chat_client::TypingMark,
  ) -> Result<(), bmo_chat_client::WireError> {
    self.take(Took::TypingMarked(mark))
  }

  async fn presence_changed(
    &self,
    change: bmo_chat_client::PresenceChange,
  ) -> Result<(), bmo_chat_client::WireError> {
    self.take(Took::PresenceChanged(change))
  }

  async fn reads_changed(
    &self,
    change: bmo_chat_client::ReadChange,
  ) -> Result<(), bmo_chat_client::WireError> {
    self.take(Took::ReadsChanged(change))
  }

  async fn room(
    &self,
    room_id: i64,
    query: bmo_chat_client::RoomQuery,
  ) -> Result<Option<bmo_chat_client::ReceiverRoom>, bmo_chat_client::WireError> {
    self.take(Took::Room(room_id, query))?;
    Ok(on_client::receiver_rooms().into_iter().find(|room| room.id == room_id))
  }

  async fn rooms(
    &self,
    query: bmo_chat_client::RoomsQuery,
  ) -> Result<Vec<bmo_chat_client::ReceiverRoom>, bmo_chat_client::WireError> {
    self.take(Took::Rooms(query.clone()))?;
    let mut rooms: Vec<_> = on_client::receiver_rooms()
      .into_iter()
      .filter(|room| query.after.is_none_or(|after| room.id > after))
      .collect();
    if let Some(limit) = query.limit {
      rooms.truncate(limit as usize);
    }
    Ok(rooms)
  }

  async fn accounts(
    &self,
    query: bmo_chat_client::AccountsQuery,
  ) -> Result<Vec<bmo_chat_client::ReceiverAccount>, bmo_chat_client::WireError> {
    self.take(Took::Accounts(query.clone()))?;
    let mut accounts: Vec<_> = on_client::receiver_accounts()
      .into_iter()
      .filter(|account| query.after.is_none_or(|after| account.account_id > after))
      .collect();
    if let Some(limit) = query.limit {
      accounts.truncate(limit as usize);
    }
    Ok(accounts)
  }

  async fn account(
    &self,
    account_id: i64,
    query: bmo_chat_client::AccountQuery,
  ) -> Result<Option<bmo_chat_client::ReceiverAccount>, bmo_chat_client::WireError> {
    self.take(Took::Account(account_id, query))?;
    Ok(
      on_client::receiver_accounts()
        .into_iter()
        .find(|account| account.account_id == account_id),
    )
  }
}

/// The message as an answer names it: each file without its bytes.
fn withheld(mut message: bmo_chat::HandedMessage) -> bmo_chat::HandedMessage {
  for file in &mut message.files {
    file.bytes = bmo_chat::FileBody::withheld();
  }
  message
}

#[tokio::test]
async fn every_receiving_side_route_is_called_by_the_real_link_into_the_real_router() {
  use bmo_chat::ChatReceiver;

  let taker = Arc::new(Taker::default());
  let router = Router::new().nest("/receiving", bmo_chat_client::receiver_router(taker.clone(), TOKEN));
  let listening = Listening::start(router).await;
  let stand = Arc::new(Stand::new());
  let link = link_to(listening.base("receiving"), TOKEN).declared_by(&stand);

  for ((room_id, message_id), message) in KEYS.into_iter().zip(on_provider::handed_messages()) {
    let held = link.hand_over(room_id, message_id, message.clone()).await.unwrap();
    assert_eq!(
      held,
      bmo_chat::HeldMessage {
        created: true,
        message: withheld(message)
      }
    );
  }
  let first = on_provider::handed_messages().swap_remove(0);
  let (room_id, message_id) = KEYS[0];
  let again = bmo_chat::HandedMessage {
    origin: bmo_chat::MessageOrigin::History,
    ..first.clone()
  };
  assert_eq!(
    link.hand_over(room_id, message_id, again.clone()).await.unwrap(),
    bmo_chat::HeldMessage {
      created: false,
      message: withheld(first)
    },
    "a message held before is answered 200 with the message as held"
  );
  let (room_id, message_id) = KEYS[GATHERING];
  for patch in on_provider::gathered_patches() {
    let gathered = link.gathered(room_id, message_id, patch.clone()).await.unwrap();
    let expected = bmo_chat::HandedMessage {
      files: patch.files,
      gather_failure: patch.gather_failure,
      gathering: false,
      ..on_provider::handed_messages().swap_remove(GATHERING)
    };
    assert_eq!(gathered, withheld(expected));
  }
  for change in on_provider::avatar_changes() {
    link.avatars_changed(change).await.unwrap();
  }
  for change in on_provider::reaction_changes() {
    link.reactions_changed(change).await.unwrap();
  }
  for deletion in on_provider::deletions() {
    link.deleted(deletion).await.unwrap();
  }
  for moved in on_provider::room_moves() {
    link.room_moved(moved).await.unwrap();
  }
  for mark in on_provider::typing_marks() {
    link.typing_marked(mark).await.unwrap();
  }
  for change in on_provider::presence_changes() {
    link.presence_changed(change).await.unwrap();
  }
  for change in on_provider::read_changes() {
    link.reads_changed(change).await.unwrap();
  }
  let asking = on_provider::room_queries().swap_remove(0);
  for room in on_provider::receiver_rooms() {
    assert_eq!(link.room(room.id, asking.clone()).await.unwrap(), Some(room));
  }
  assert_eq!(link.room(13, asking.clone()).await.unwrap(), None, "a room not held reads as none");
  for (query, page) in on_provider::rooms_queries().into_iter().zip(on_provider::room_pages()) {
    assert_eq!(link.rooms(query).await.unwrap(), page);
  }
  let through = on_provider::handed_messages().swap_remove(1);
  let held_through = link.hand_over_through(9_000, 90, 77, through.clone()).await.unwrap();
  assert_eq!(
    held_through,
    bmo_chat::HeldMessage {
      created: true,
      message: withheld(through.clone())
    },
    "a hand-over naming the account it was read through is answered as any other"
  );
  for (query, page) in on_provider::accounts_queries().into_iter().zip(on_provider::account_pages()) {
    assert_eq!(link.accounts(query).await.unwrap(), page);
  }
  for query in on_provider::account_queries() {
    let asked = link.account(77, query.clone()).await.unwrap();

    assert_eq!(asked, on_provider::receiver_accounts().swap_remove(0).into());
    assert_eq!(
      link.account(79, query).await.unwrap(),
      None,
      "an account the receiving side asks nothing of reads as none"
    );
  }

  let mut expected: Vec<Took> = KEYS
    .into_iter()
    .zip(on_client::handed_messages())
    .map(|((room_id, message_id), message)| Took::HandOver(room_id, message_id, None, Box::new(message)))
    .collect();
  let again = bmo_chat_client::HandedMessage {
    origin: bmo_chat_client::MessageOrigin::History,
    ..on_client::handed_messages().swap_remove(0)
  };
  expected.push(Took::HandOver(KEYS[0].0, KEYS[0].1, None, Box::new(again)));
  let (room_id, message_id) = KEYS[GATHERING];
  expected.extend(
    on_client::gathered_patches()
      .into_iter()
      .map(|patch| Took::Gathered(room_id, message_id, patch)),
  );
  expected.extend(on_client::avatar_changes().into_iter().map(Took::AvatarsChanged));
  expected.extend(on_client::reaction_changes().into_iter().map(Took::ReactionsChanged));
  expected.extend(on_client::deletions().into_iter().map(Took::Deleted));
  expected.extend(on_client::room_moves().into_iter().map(Took::RoomMoved));
  expected.extend(on_client::typing_marks().into_iter().map(Took::TypingMarked));
  expected.extend(on_client::presence_changes().into_iter().map(Took::PresenceChanged));
  expected.extend(on_client::read_changes().into_iter().map(Took::ReadsChanged));
  let asked = on_client::room_queries().swap_remove(0);
  expected.extend(on_client::receiver_rooms().iter().map(|room| Took::Room(room.id, asked.clone())));
  expected.push(Took::Room(13, asked));
  expected.extend(on_client::rooms_queries().into_iter().map(|query| {
    Took::Rooms(bmo_chat_client::RoomsQuery {
      limit: query.limit.map(|limit| limit + 1),
      ..query
    })
  }));
  expected.push(Took::HandOver(
    9_000,
    90,
    Some(77),
    Box::new(on_client::handed_messages().swap_remove(1)),
  ));
  expected.extend(
    on_client::accounts_queries()
      .into_iter()
      .map(|query| bmo_chat_client::AccountsQuery {
        limit: query.limit.map(|limit| limit + 1),
        ..query
      })
      .map(Took::Accounts),
  );
  expected.extend(
    on_client::account_queries()
      .into_iter()
      .flat_map(|query| [Took::Account(77, query.clone()), Took::Account(79, query)]),
  );
  assert_eq!(
    *taker.took.lock().unwrap(),
    expected,
    "the router asks for one room more than the limit"
  );

  let given = on_client::wire_errors();
  for (index, error) in on_provider::wire_errors().into_iter().enumerate() {
    if !matches!(error.code, bmo_chat::ErrorCode::NotReady | bmo_chat::ErrorCode::Failed) {
      continue;
    }
    *taker.refusing.lock().unwrap() = Some(given[index].clone());
    let (room_id, message_id) = KEYS[0];
    let failure = link.hand_over(room_id, message_id, on_provider::handed_messages().swap_remove(0)).await;
    assert_eq!(link_answered_with(failure.unwrap_err()), (error.code.status(), Some(error)));
  }
  assert_eq!(taker.took.lock().unwrap().len(), expected.len(), "a refused call is not taken");

  let stranger = link_to(listening.base("receiving"), "a-wrong-token");
  let failure = stranger
    .avatars_changed(on_provider::avatar_changes().swap_remove(0))
    .await
    .unwrap_err();
  let (status, answer) = link_answered_with(failure);
  assert_eq!(
    (status, answer.map(|answer| answer.code)),
    (401, Some(bmo_chat::ErrorCode::Unauthorized))
  );

  drop((link, stranger, stand));
  listening.close().await;
}
