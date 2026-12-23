//! The wire's fixtures, written once and built in the types of each base crate.

/// The fixtures, written once and built in each crate's own types. A struct literal names every field its
/// type has, so a field one crate has and the other lacks fails to compile here.
macro_rules! fixtures {
  ($side:ident, $krate:ident) => {
    pub mod $side {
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
