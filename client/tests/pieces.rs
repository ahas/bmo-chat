//! What the client reads of a peer: a shape it refuses, a shape from a side that says more or less than it
//! does, and the life of a typing mark.

use bmo_chat_client::{
  ChatSendRequest, MessageFile, ProviderRoom, ReceiverRoom, RoomFacts, TYPING_MARK_LASTS_MS, TypingMark,
};
use serde_json::json;

#[test]
fn a_message_file_without_an_id_is_not_read() {
  let file = json!({ "name": "a.txt", "mime": "text/plain", "bytes": "aGk=" });
  assert!(serde_json::from_value::<MessageFile>(file).is_err());
}

#[test]
fn a_room_kind_a_peer_still_sends_is_ignored_and_private_to_alone_marks_a_private_chat() {
  for kind in ["owner", "group"] {
    let room: ProviderRoom = serde_json::from_value(json!({
      "id": -100, "owns": true, "identity": 7, "kind": kind, "privateTo": 42, "title": null,
    }))
    .expect("a room carrying a kind decodes");
    assert_eq!((room.private_to, serde_json::to_value(&room).unwrap().get("kind")), (Some(42), None));
    let facts: RoomFacts = serde_json::from_value(json!({ "kind": kind, "identity": 7 }))
      .expect("room facts carrying a kind decode");
    assert_eq!(
      facts,
      RoomFacts {
        identity: Some(7),
        private_to: None
      }
    );
  }
}

#[test]
fn a_room_from_a_side_that_does_not_say_takes_every_mode_and_is_not_asked_to_be_read() {
  let room: ProviderRoom = serde_json::from_value(json!({
    "id": -100, "owns": true, "identity": 7, "privateTo": null, "title": null,
  }))
  .expect("a room without modes decodes");
  assert_eq!(room.modes, None);
  let held: ReceiverRoom = serde_json::from_value(json!({
    "id": -100, "listened": true, "oldestMessageId": null, "oldestSentAt": null,
  }))
  .expect("a held room without read decodes");
  assert!(!held.read);
}

#[test]
fn a_typing_mark_stands_for_its_own_life_or_six_seconds() {
  let mark = |lasts_ms| TypingMark {
    via: "stand-in".into(),
    room_id: -100,
    person_id: 42,
    on: true,
    lasts_ms,
  };
  assert_eq!(TYPING_MARK_LASTS_MS, 6_000);
  assert_eq!(mark(None).lasts(), std::time::Duration::from_secs(6));
  assert_eq!(mark(Some(10_000)).lasts(), std::time::Duration::from_secs(10));
}

#[test]
fn bytes_that_are_not_base64_are_refused() {
  let wire = json!({
    "kind": "document", "roomId": 7, "fields": { "bytes": "not base64!", "fileName": "a" },
  });
  let why = serde_json::from_value::<ChatSendRequest>(wire).unwrap_err().to_string();
  assert!(why.contains("not base64"), "{why}");
}
