//! Each refusal is its fixed English sentence and its matchable code, and crosses the wire in the error shape
//! as both; each missed-picture reason crosses with its sentence and its code.

use bmo_chat::{ChatCapability, ChatRefusal, ErrorCode, MissedPicture, MissedPictureReason, WireError};
use serde_json::json;

const LABEL: &str = "Platform";

fn label() -> String {
  LABEL.to_owned()
}

/// The refusal as it crosses: its code and its sentence, and no other key.
fn crossed(refusal: &ChatRefusal) -> serde_json::Value {
  serde_json::to_value(WireError::from(refusal.clone())).unwrap()
}

#[test]
fn no_picture_sent() {
  let refusal = ChatRefusal::NoPictureSent {
    label: label(),
    missed: vec![
      MissedPicture {
        address: "nowhere".into(),
        reason: MissedPictureReason::NotAnAddress,
      },
      MissedPicture {
        address: "https://example.com/a.png".into(),
        reason: MissedPictureReason::Platform {
          detail: "The platform turned it down.".into(),
        },
      },
    ],
  };
  assert_eq!(refusal.code(), ErrorCode::NoPictureSent);
  let sentence = "Platform: no picture was sent.\n\
    nowhere: It is neither a web address nor a file path on this machine.\n\
    https://example.com/a.png: The platform turned it down.";
  assert_eq!(refusal.to_string(), sentence);
  assert_eq!(crossed(&refusal), json!({ "code": "no-picture-sent", "error": sentence }));
}

#[test]
fn every_refusal_crosses_as_its_code_and_sentence_and_keeps_its_label() {
  let refusals = [
    (
      ChatRefusal::UnsupportedCapability {
        label: label(),
        capability: ChatCapability::FetchMedia,
      },
      ErrorCode::UnsupportedCapability,
    ),
    (
      ChatRefusal::NoPictureSent {
        label: label(),
        missed: vec![MissedPicture {
          address: "a".into(),
          reason: MissedPictureReason::Unfetched,
        }],
      },
      ErrorCode::NoPictureSent,
    ),
    (
      ChatRefusal::SpeakerNotAllowed {
        label: label(),
        speaker: "helper-2".into(),
      },
      ErrorCode::SpeakerNotAllowed,
    ),
    (
      ChatRefusal::SpeakerUnnumbered {
        label: label(),
        speaker: "helper-3".into(),
      },
      ErrorCode::SpeakerUnnumbered,
    ),
    (ChatRefusal::NotReady { label: label() }, ErrorCode::NotReady),
    (
      ChatRefusal::ReadOnly {
        label: label(),
        detail: "Only read.".into(),
      },
      ErrorCode::ReadOnly,
    ),
    (
      ChatRefusal::AccountRequired {
        label: label(),
        detail: "No account is named.".into(),
      },
      ErrorCode::AccountRequired,
    ),
    (
      ChatRefusal::AccountUnavailable {
        label: label(),
        detail: "Signed out.".into(),
      },
      ErrorCode::AccountUnavailable,
    ),
    (
      ChatRefusal::Unchangeable {
        label: label(),
        detail: "Another's words.".into(),
      },
      ErrorCode::Unchangeable,
    ),
    (
      ChatRefusal::TooLarge {
        label: label(),
        detail: "Too large.".into(),
      },
      ErrorCode::TooLarge,
    ),
    (
      ChatRefusal::Platform {
        label: label(),
        detail: "No.".into(),
      },
      ErrorCode::Platform,
    ),
    (
      ChatRefusal::Gone {
        label: label(),
        detail: "No more.".into(),
      },
      ErrorCode::Gone,
    ),
  ];
  for (refusal, code) in refusals {
    assert_eq!(refusal.label(), LABEL);
    assert_eq!(refusal.code(), code);
    assert_eq!(WireError::from(refusal.clone()), WireError::new(code, refusal.to_string()));
  }
}

#[test]
fn every_missed_picture_reason() {
  let reasons = [
    (
      MissedPictureReason::NotAnAddress,
      "not-an-address",
      "It is neither a web address nor a file path on this machine.",
    ),
    (
      MissedPictureReason::OutsideDataRoot,
      "outside-data-root",
      "The file is outside the data folder, so it was not sent.",
    ),
    (
      MissedPictureReason::MissingFile,
      "missing-file",
      "There is no such file on this machine.",
    ),
    (MissedPictureReason::Unfetched, "unfetched", "The picture could not be fetched."),
    (
      MissedPictureReason::Platform {
        detail: "Too large.".into(),
      },
      "platform",
      "Too large.",
    ),
  ];
  for (reason, code, sentence) in reasons {
    assert_eq!(reason.code(), code);
    assert_eq!(reason.to_string(), sentence);
    let wire = serde_json::to_value(&reason).unwrap();
    assert_eq!(wire["code"], code);
    assert_eq!(wire["message"], sentence);
    assert_eq!(serde_json::from_value::<MissedPictureReason>(wire).unwrap(), reason);
  }
}

#[test]
fn a_missed_picture_reason_is_read_by_its_fields_not_its_message() {
  let wire = json!({ "code": "unfetched", "message": "anything at all" });
  let reason: MissedPictureReason = serde_json::from_value(wire).unwrap();
  assert_eq!(reason.to_string(), "The picture could not be fetched.");
}
