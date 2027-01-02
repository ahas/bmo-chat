//! The server for the provider routes, driven in process over a stand-in provider: every route, its token,
//! the error shape and the gate on readiness, as `docs/protocol.md` states them.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::http::header::AUTHORIZATION;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bmo_chat::{
  Admission, Call, Callers, ChatAvatar, ChatAvatarKind, ChatCapability, ChatContact, ChatContactKind,
  ChatDialect, ChatDialectLimits, ChatFailure, ChatMarkup, ChatMediaRequest, ChatMediaResult, ChatMember,
  ChatMembersResult, ChatMessengerAccount, ChatModeStanding, ChatNumberRanges, ChatNumberSpace,
  ChatNumbering, ChatPicture, ChatProvider, ChatReach, ChatReadMode, ChatReceiver, ChatRefusal, ChatSend,
  ChatSendRequest, ChatSendResult, ChatSent, ChatStart, ChatStartRequest, ChatStartResult, ChatVoice,
  Judgement, MessageFile, ProviderRoom, RETRY_AFTER_SECONDS, provider_router,
};
use serde_json::{Value, json};
use tower::ServiceExt;

const TOKEN: &str = "the-provider-token";
const ROOM: i64 = -100;
const OWNER: i64 = 42;
/// A room the stand-in knows but does not own.
const ELSEWHERE: i64 = 9;
/// A room the stand-in knows nothing of.
const UNKNOWN: i64 = 13;

/// A dialect whose every answer shows which of its members gave it.
struct Loud;

impl ChatDialect for Loud {
  fn name(&self) -> &str {
    "loud"
  }
  fn limits(&self) -> ChatDialectLimits {
    ChatDialectLimits::default()
  }
  fn writing(&self) -> &str {
    "Everything in this room is shouted."
  }
  fn foldable(&self) -> bool {
    true
  }
  fn convert(&self, markdown: &str) -> ChatMarkup {
    ChatMarkup {
      markup: markdown.to_uppercase(),
      plain: markdown.to_owned(),
      formatted: true,
    }
  }
  fn parts(&self, markdown: &str) -> Vec<String> {
    markdown.split("\n\n").map(str::to_owned).collect()
  }
  fn fault(&self, markup: &str) -> Option<String> {
    (markup.contains('<') && !markup.contains('>')).then(|| "A tag is left open.".to_owned())
  }
  /// Nothing short is worth folding.
  fn fold(&self, markdown: &str) -> Option<String> {
    (markdown.len() > 10).then(|| format!("[folded] {markdown}"))
  }
  fn visible(&self, markup: &str) -> String {
    markup.to_lowercase()
  }
}

/// The stand-in provider. It says it is not ready while it is not configured, fails every question while
/// told to, and keeps what it was asked so a test can read it back.
struct Desk {
  can: BTreeSet<ChatCapability>,
  configured: Mutex<Option<String>>,
  failing: AtomicBool,
  attaches: AtomicBool,
  asked: Mutex<Vec<String>>,
}

impl Desk {
  fn new(can: &[ChatCapability]) -> Arc<Self> {
    Arc::new(Self {
      can: can.iter().copied().collect(),
      configured: Mutex::new(None),
      failing: AtomicBool::new(false),
      attaches: AtomicBool::new(false),
      asked: Mutex::new(Vec::new()),
    })
  }

  fn attaching(&self) {
    self.attaches.store(true, Ordering::SeqCst);
  }

  fn unconfigured(&self, reason: &str) {
    *self.configured.lock().unwrap() = Some(reason.to_owned());
  }

  fn fails(&self) {
    self.failing.store(true, Ordering::SeqCst);
  }

  fn asked(&self) -> Vec<String> {
    self.asked.lock().unwrap().clone()
  }

  fn ask(&self, what: String) -> Result<(), ChatFailure> {
    self.asked.lock().unwrap().push(what);
    if self.failing.load(Ordering::SeqCst) {
      return Err("The platform connection dropped.".into());
    }
    Ok(())
  }
}

#[async_trait]
impl ChatProvider for Desk {
  fn key(&self) -> &str {
    "stand-in"
  }
  fn label(&self) -> &str {
    "Platform"
  }
  fn version(&self) -> &str {
    "2.3.4"
  }
  fn configured(&self) -> Option<String> {
    self.configured.lock().unwrap().clone()
  }
  async fn start(&self, _receiver: Arc<dyn ChatReceiver>) -> Result<(), ChatFailure> {
    Ok(())
  }
  async fn stop(&self) {}
  fn modes(&self) -> Vec<ChatReadMode> {
    vec![ChatReadMode {
      voice: ChatVoice::BotAccount,
      reach: ChatReach::AllMessages,
      standing: ChatModeStanding::Active,
      reason: None,
      can_reply_to: true,
    }]
  }
  fn can(&self) -> BTreeSet<ChatCapability> {
    self.can.clone()
  }
  fn dialect(&self) -> &dyn ChatDialect {
    &Loud
  }
  fn numbering(&self) -> ChatNumbering {
    ChatNumbering {
      rooms: ChatNumberSpace::Native,
      people: ChatNumberSpace::Native,
      messages: ChatNumberSpace::Native,
      ranges: ChatNumberRanges::default(),
    }
  }
  async fn room(&self, room_id: i64) -> Result<Option<ProviderRoom>, ChatFailure> {
    self.ask(format!("room {room_id}"))?;
    Ok(match room_id {
      ROOM => Some(ProviderRoom {
        id: ROOM,
        owns: true,
        identity: Some(7),
        private_to: Some(OWNER),
        title: Some("A Room".into()),
        modes: None,
      }),
      ELSEWHERE => Some(ProviderRoom {
        id: ELSEWHERE,
        owns: false,
        identity: None,
        private_to: None,
        title: None,
        modes: Some(vec![ChatVoice::HumanReader]),
      }),
      _ => None,
    })
  }
  async fn private_room(&self, person: i64) -> Result<Option<i64>, ChatFailure> {
    self.ask(format!("private room of {person}"))?;
    Ok((person == OWNER).then_some(ROOM))
  }
  async fn account_rooms(&self) -> Result<Vec<ProviderRoom>, ChatFailure> {
    self.ask("rooms".to_owned())?;
    let room = |id, title: &str| ProviderRoom {
      id,
      owns: true,
      identity: Some(7),
      private_to: None,
      title: Some(title.into()),
      modes: None,
    };
    Ok(vec![room(5, "Five"), room(ROOM, "A Room"), room(-7, "Seven"), room(ROOM, "A Room")])
  }
  async fn members(&self, room_id: i64) -> Result<ChatMembersResult, ChatFailure> {
    self.ask(format!("members of {room_id}"))?;
    Ok(match room_id {
      ROOM => ChatMembersResult::Listed(vec![
        ChatMember {
          person: Some(OWNER),
          name: "The owner".into(),
          status_message: Some("Away".into()),
        },
        ChatMember {
          person: None,
          name: "A guest".into(),
          status_message: None,
        },
      ]),
      _ => ChatMembersResult::Unheld {
        reason: format!("no members of room {room_id} are read yet"),
      },
    })
  }
  fn attaches_people(&self) -> bool {
    self.attaches.load(Ordering::SeqCst)
  }
  async fn account_rooms_through(
    &self,
    account_id: Option<i64>,
    messenger: Option<&ChatMessengerAccount>,
  ) -> Result<Vec<ProviderRoom>, ChatFailure> {
    if let Some(messenger) = messenger {
      self.ask(format!("rooms of {account_id:?} through {messenger:?}"))?;
    }
    self.account_rooms().await
  }
  async fn contacts_through(
    &self,
    account_id: Option<i64>,
    messenger: Option<&ChatMessengerAccount>,
  ) -> Result<Vec<ChatContact>, ChatFailure> {
    if let Some(messenger) = messenger {
      self.ask(format!("through {messenger:?}"))?;
    }
    self.contacts(account_id).await
  }
  async fn contacts(&self, account_id: Option<i64>) -> Result<Vec<ChatContact>, ChatFailure> {
    self.ask(format!("contacts for {account_id:?}"))?;
    let contact = |id, name: &str, kind, room_id| ChatContact {
      id,
      name: name.into(),
      kind,
      room_id,
    };
    Ok(vec![
      contact(30, "Thirty", ChatContactKind::Bot, None),
      contact(OWNER, "The owner", ChatContactKind::Person, Some(ROOM)),
      contact(5, "Five", ChatContactKind::Person, None),
      contact(30, "Thirty", ChatContactKind::Bot, None),
    ])
  }
  /// The people whose name holds the one searched for, among one person and one bot.
  async fn people(
    &self,
    account_id: Option<i64>,
    _messenger: Option<&ChatMessengerAccount>,
    name: &str,
  ) -> Result<Vec<ChatContact>, ChatFailure> {
    self.ask(format!("people named {name} for {account_id:?}"))?;
    let contact = |id, name: &str, kind, room_id| ChatContact {
      id,
      name: name.into(),
      kind,
      room_id,
    };
    Ok(
      [
        contact(7, "Seven Person", ChatContactKind::Person, None),
        contact(8, "Seven Bot", ChatContactKind::Bot, Some(80)),
      ]
      .into_iter()
      .filter(|found| found.name.contains(name))
      .collect(),
    )
  }
  /// A one-to-one with contact 5 is started as room 5; one with the owner comes to the room it already has;
  /// contact 66 is one the platform will not start with, and any other is unknown. A group is room -300.
  async fn start_chat(&self, request: ChatStartRequest) -> Result<ChatStartResult, ChatFailure> {
    self.ask(format!("start {:?} for {:?}", request.start, request.account_id))?;
    let room = |id, title: &str, private_to| ProviderRoom {
      id,
      owns: true,
      identity: None,
      private_to,
      title: Some(title.into()),
      modes: Some(vec![ChatVoice::HumanReader]),
    };
    Ok(match request.start {
      ChatStart::OneToOne { contact_id: 5 } => ChatStartResult::Started(room(5, "Five", Some(5))),
      ChatStart::OneToOne { contact_id: OWNER } => {
        ChatStartResult::Started(room(ROOM, "A Room", Some(OWNER)))
      }
      ChatStart::OneToOne { contact_id: 66 } => ChatStartResult::Refused(ChatRefusal::Platform {
        label: self.label().to_owned(),
        detail: "That person takes no new conversations.".to_owned(),
      }),
      ChatStart::OneToOne { contact_id } => ChatStartResult::NoContact { contact_id },
      ChatStart::Group { title, .. } => ChatStartResult::Started(room(-300, &title, None)),
    })
  }
  async fn accounts_changed(&self) -> Result<(), ChatFailure> {
    self.ask("accounts changed".into())
  }
  async fn send(&self, request: ChatSendRequest) -> Result<ChatSendResult, ChatFailure> {
    let what = match &request.send {
      ChatSend::Document { bytes, .. } => format!("send a document of {} bytes", bytes.size().await?),
      send => format!("send {:?} to {}", send.kind(), request.room_id),
    };
    self.ask(what)?;
    if let ChatSend::Delete { message_id } = request.send {
      return Ok(ChatSendResult::Refused(ChatRefusal::Gone {
        label: self.label().to_owned(),
        detail: format!("Message {message_id} is no longer there."),
      }));
    }
    Ok(ChatSendResult::Sent(ChatSent {
      message_id: Some(40),
      missed: vec![],
    }))
  }
  async fn avatars(&self) -> Result<Vec<ChatAvatar>, ChatFailure> {
    self.ask("avatars".into())?;
    Ok(kept_avatars())
  }
  async fn avatar(&self, kind: ChatAvatarKind, id: i64) -> Result<Option<ChatPicture>, ChatFailure> {
    self.ask(format!("avatar {kind} {id}"))?;
    Ok((kind == ChatAvatarKind::Room && id == ROOM).then(|| ChatPicture {
      mime: "image/jpeg".into(),
      bytes: vec![0xff, 0xd8, 0xff],
    }))
  }
  async fn fetch_media(&self, request: ChatMediaRequest) -> Result<ChatMediaResult, ChatFailure> {
    let ChatMediaRequest {
      room_id,
      message_id,
      sent_at,
    } = request;
    self.ask(format!("files {room_id} {message_id} {sent_at:?}"))?;
    if message_id != 5 {
      return Ok(ChatMediaResult::Unavailable {
        reason: "The platform no longer has it.".into(),
      });
    }
    let file = |id: &str, name: &str| MessageFile {
      id: id.into(),
      name: name.into(),
      mime: "image/png".into(),
      bytes: vec![137, 80].into(),
      kind: None,
    };
    Ok(ChatMediaResult::Fetched(vec![file("file-1", "a.png"), file("file-2", "b.png")]))
  }
}

/// The pictures the stand-in keeps, out of order, two of them taken at the same moment.
fn kept_avatars() -> Vec<ChatAvatar> {
  let avatar = |kind, id, taken_at| ChatAvatar { kind, id, taken_at };
  vec![
    avatar(ChatAvatarKind::Person, OWNER, 3_000),
    avatar(ChatAvatarKind::Room, ROOM, 1_000),
    avatar(ChatAvatarKind::Person, 7, 2_000),
    avatar(ChatAvatarKind::Room, ELSEWHERE, 2_000),
  ]
}

fn router(desk: &Arc<Desk>) -> Router {
  provider_router(desk.clone(), TOKEN)
}

/// An answer: its status, its `Retry-After` where it gave one, and its JSON body.
struct Answer {
  status: u16,
  retry_after: Option<String>,
  body: Value,
}

/// One request with the given authorization header.
async fn answer_as(
  router: &Router,
  authorization: Option<&str>,
  method: &str,
  path: &str,
  body: Option<Value>,
) -> Answer {
  let mut request = Request::builder().method(method).uri(path);
  if let Some(authorization) = authorization {
    request = request.header("authorization", authorization);
  }
  let body = match body {
    Some(body) => {
      request = request.header("content-type", "application/json");
      Body::from(serde_json::to_vec(&body).unwrap())
    }
    None => Body::empty(),
  };
  let answer = router.clone().oneshot(request.body(body).unwrap()).await.expect("the router answers");
  let status = answer.status().as_u16();
  let retry_after = answer.headers().get("retry-after").map(|value| value.to_str().unwrap().to_owned());
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.expect("the answer has a body");
  let body = serde_json::from_slice(&bytes).expect("every answer is JSON");
  Answer {
    status,
    retry_after,
    body,
  }
}

/// One request with the token, answered with its status and its JSON body.
async fn call(router: &Router, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
  let Answer { status, body, .. } =
    answer_as(router, Some(&format!("Bearer {TOKEN}")), method, path, body).await;
  (status, body)
}

fn text() -> Option<Value> {
  Some(json!({ "kind": "text", "roomId": ROOM, "fields": { "text": "hello" } }))
}

/// The path of a message's files.
fn files(message_id: i64) -> String {
  format!("/rooms/{ROOM}/messages/{message_id}/files")
}

/// Every provider route but the avatar routes, with a body it takes.
fn routes() -> Vec<(&'static str, String, Option<Value>)> {
  vec![
    ("GET", "/declaration".into(), None),
    ("GET", "/health".into(), None),
    ("POST", "/sends".into(), text()),
    ("POST", "/accounts-changed".into(), None),
    ("GET", "/rooms".into(), None),
    ("POST", "/rooms".into(), Some(json!({ "contactId": 5 }))),
    ("GET", "/contacts".into(), None),
    ("GET", format!("/rooms/{ROOM}"), None),
    ("GET", format!("/rooms/{ROOM}/members"), None),
    ("GET", format!("/people/{OWNER}/private-room"), None),
    ("GET", files(5), None),
    ("POST", "/dialect/readings".into(), Some(json!({ "text": "hello" }))),
    ("POST", "/dialect/checks".into(), Some(json!({ "markup": "hello" }))),
  ]
}

/// Whether a route answers whatever state the provider is in.
fn ungated(path: &str) -> bool {
  matches!(path, "/declaration" | "/health" | "/dialect/readings" | "/dialect/checks")
}

#[tokio::test]
async fn every_route_and_every_unknown_path_needs_the_token() {
  let desk = Desk::new(&[ChatCapability::Text]);
  let router = router(&desk);
  let unauthorized = json!({ "code": "unauthorized", "error": "The bearer token is missing or wrong." });
  let mut routes = routes();
  routes.extend([
    ("GET", "/avatars".into(), None),
    ("GET", format!("/rooms/{ROOM}/avatar"), None),
    ("GET", "/people/7/avatar".into(), None),
    ("GET", "/nowhere".into(), None),
  ]);
  for (method, path, body) in routes {
    for authorization in [None, Some("Bearer another-token"), Some("Basic dGhlLXByb3ZpZGVyLXRva2Vu")] {
      let answer = answer_as(&router, authorization, method, &path, body.clone()).await;
      assert_eq!(
        (answer.status, answer.body),
        (401, unauthorized.clone()),
        "{method} {path} with {authorization:?}"
      );
    }
  }
  assert_eq!(desk.asked(), Vec::<String>::new());
}

/// Callers that admit one key and write down every call they were asked about.
struct Keys {
  admitted: &'static str,
  asked: Mutex<Vec<String>>,
}

#[async_trait]
impl Callers for Keys {
  async fn admits(&self, key: &str, call: &Call<'_>) -> bool {
    self
      .asked
      .lock()
      .unwrap()
      .push(format!("{key} {} {} {:?}", call.method, call.path, call.acting));
    key == self.admitted
  }
}

#[tokio::test]
async fn a_unit_calling_under_a_key_is_answered_where_its_callers_admit_it_and_refused_403_where_they_do_not()
 {
  let desk = Desk::new(&[ChatCapability::Text]);
  let keys = Arc::new(Keys {
    admitted: "sk-bmo-admitted",
    asked: Mutex::new(Vec::new()),
  });
  let router = provider_router(desk.clone(), Admission::token(TOKEN).with_callers(keys.clone()));

  let admitted = answer_as(&router, Some("Bearer sk-bmo-admitted"), "GET", "/health", None).await;
  assert_eq!(admitted.status, 200);
  let refused = answer_as(&router, Some("Bearer sk-bmo-refused"), "POST", "/sends", text()).await;
  assert_eq!(
    (refused.status, refused.body["code"].clone()),
    (403, json!("forbidden")),
    "a key the account service does not hold for the call is refused"
  );
  assert_eq!(desk.asked(), Vec::<String>::new(), "a refused call reaches no provider");

  let token = answer_as(&router, Some(&format!("Bearer {TOKEN}")), "GET", "/health", None).await;
  assert_eq!(token.status, 200, "the token is still taken");
  let none = answer_as(&router, None, "GET", "/health", None).await;
  assert_eq!((none.status, none.body["code"].clone()), (401, json!("unauthorized")));
  assert_eq!(
    *keys.asked.lock().unwrap(),
    ["sk-bmo-admitted GET /health None", "sk-bmo-refused POST /sends None"],
    "the callers are asked of the keys alone, never of the token or of no bearer"
  );
}

/// Callers that could not ask about any key.
struct Silent;

#[async_trait]
impl Callers for Silent {
  async fn admits(&self, _key: &str, _call: &Call<'_>) -> bool {
    false
  }

  async fn judged(&self, _key: &str, _call: &Call<'_>) -> Judgement {
    Judgement::Unanswered
  }
}

#[tokio::test]
async fn an_answer_to_a_key_let_in_says_the_key_was_taken_and_a_key_not_judged_is_answered_503() {
  let desk = Desk::new(&[ChatCapability::Text]);
  let taken = |router: Router, bearer: String, path: &'static str| async move {
    let request = Request::get(path).header(AUTHORIZATION, bearer).body(Body::empty()).unwrap();
    let answer = router.oneshot(request).await.unwrap();

    (answer.status().as_u16(), answer.headers().contains_key("Key-Taken"))
  };
  let keys = Arc::new(Keys {
    admitted: "sk-bmo-admitted",
    asked: Mutex::new(Vec::new()),
  });
  let router = provider_router(desk.clone(), Admission::token(TOKEN).with_callers(keys));
  let key = "Bearer sk-bmo-admitted".to_owned();

  assert_eq!(taken(router.clone(), key.clone(), "/health").await, (200, true));
  assert_eq!(taken(router.clone(), key, "/nowhere").await, (404, true), "a refusal after the key too");
  assert_eq!(taken(router.clone(), "Bearer sk-bmo-refused".to_owned(), "/health").await, (403, false));
  assert_eq!(taken(router, format!("Bearer {TOKEN}"), "/health").await, (200, false));

  let unjudged = provider_router(desk, Admission::token(TOKEN).with_callers(Arc::new(Silent)));

  assert_eq!(taken(unjudged, "Bearer sk-bmo-admitted".to_owned(), "/health").await, (503, false));
}

#[tokio::test]
async fn an_unknown_path_or_method_or_a_key_that_is_not_a_number_is_no_route() {
  let desk = Desk::new(&[ChatCapability::Avatars]);
  let router = router(&desk);
  for (method, path) in [
    ("GET", "/nowhere"),
    ("GET", "/sends"),
    ("POST", "/declaration"),
    ("GET", "/rooms/seven"),
    ("GET", "/rooms/-100/messages/five/files"),
    ("GET", "/people/someone/avatar"),
  ] {
    assert_eq!(
      call(&router, method, path, None).await,
      (
        404,
        json!({ "code": "no-route", "error": format!("There is no route at {method} {path}.") })
      ),
      "{method} {path}"
    );
  }
  assert_eq!(desk.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn declaration_and_health_while_ready() {
  let desk = Desk::new(&[ChatCapability::Text]);
  let router = router(&desk);
  let declared = serde_json::to_value(desk.declaration()).unwrap();
  assert_eq!(call(&router, "GET", "/declaration", None).await, (200, declared));
  assert_eq!(
    call(&router, "GET", "/health", None).await,
    (200, json!({ "ready": true, "reason": null, "version": "2.3.4" }))
  );
}

#[tokio::test]
async fn while_not_ready_the_gated_routes_answer_not_ready_with_when_to_ask_again() {
  let desk = Desk::new(&[ChatCapability::Text, ChatCapability::FetchMedia]);
  desk.unconfigured("No token is configured.");
  let router = router(&desk);
  for (method, path, body) in routes() {
    let answer = answer_as(&router, Some(&format!("Bearer {TOKEN}")), method, &path, body).await;
    match path.as_str() {
      "/declaration" => {
        assert_eq!(answer.status, 200);
        assert_eq!(answer.body["configured"], "No token is configured.");
      }
      "/health" => assert_eq!(
        (answer.status, answer.body),
        (200, json!({ "ready": false, "reason": "No token is configured.", "version": "2.3.4" }))
      ),
      path if ungated(path) => assert_eq!(answer.status, 200, "{path} answers in any state"),
      _ => {
        assert_eq!(
          (answer.status, answer.body),
          (
            503,
            json!({ "code": "not-ready", "error": "Platform is not ready yet: No token is configured." })
          ),
          "{method} {path}"
        );
        assert_eq!(answer.retry_after, Some(RETRY_AFTER_SECONDS.to_string()), "{method} {path}");
      }
    }
  }
  assert_eq!(desk.asked(), Vec::<String>::new(), "a provider that is not ready is never asked");
}

#[tokio::test]
async fn a_body_or_query_not_of_the_route_shape_is_a_bad_request_naming_what_is_wrong() {
  let desk = Desk::new(&[ChatCapability::Text, ChatCapability::FetchMedia]);
  let router = router(&desk);
  let (status, answer) =
    call(&router, "POST", "/dialect/readings", Some(json!({ "markdown": "hi" }))).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")));
  assert!(answer["error"].as_str().unwrap().contains("missing field `text`"), "{answer}");
  let shout = json!({ "kind": "shout", "roomId": ROOM, "fields": {} });
  let (status, answer) = call(&router, "POST", "/sends", Some(shout)).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  let (status, answer) = call(&router, "POST", "/sends", None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  let (status, answer) = call(&router, "GET", &format!("{}?sentAt=soon", files(5)), None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  assert!(answer["error"].as_str().unwrap().starts_with("The query is not the shape"), "{answer}");
  assert_eq!(desk.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_declared_send_reaches_the_provider_and_is_answered_created() {
  let desk = Desk::new(&[ChatCapability::Text]);
  let router = router(&desk);
  assert_eq!(
    call(&router, "POST", "/sends", text()).await,
    (201, json!({ "messageId": 40, "missed": [] }))
  );
  assert_eq!(desk.asked(), ["send Text to -100"]);
}

#[tokio::test]
async fn a_send_carrying_a_large_file_is_taken_whole() {
  let desk = Desk::new(&[ChatCapability::Document]);
  let router = router(&desk);
  let bytes = vec![7u8; 5 * 1024 * 1024];
  let send = json!({
    "kind": "document", "roomId": ROOM,
    "fields": { "bytes": STANDARD.encode(&bytes), "fileName": "large.bin" },
  });
  assert_eq!(
    call(&router, "POST", "/sends", Some(send)).await,
    (201, json!({ "messageId": 40, "missed": [] }))
  );
  assert_eq!(desk.asked(), [format!("send a document of {} bytes", bytes.len())]);
}

/// A send as a multipart body of these parts, each a name and its bytes, in order.
async fn send_parts(router: &Router, parts: &[(&str, Vec<u8>)]) -> (u16, Value) {
  let mut body = Vec::new();
  for (name, bytes) in parts {
    body.extend_from_slice(
      format!("--edge\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
  }
  body.extend_from_slice(b"--edge--\r\n");
  let request = Request::builder()
    .method("POST")
    .uri("/sends")
    .header("authorization", format!("Bearer {TOKEN}"))
    .header("content-type", "multipart/form-data; boundary=edge")
    .body(Body::from(body))
    .unwrap();
  let answer = router.clone().oneshot(request).await.expect("the router answers");
  let status = answer.status().as_u16();
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.expect("the answer has a body");
  (status, serde_json::from_slice(&bytes).expect("every answer is JSON"))
}

#[tokio::test]
async fn a_multipart_send_takes_each_part_its_body_names_and_refuses_a_body_of_unsound_parts() {
  let desk = Desk::new(&[ChatCapability::Document]);
  let router = router(&desk);
  let document = |part: &str| {
    let send = json!({
      "kind": "document", "roomId": ROOM, "fields": { "bytes": { "part": part }, "fileName": "a.bin" },
    });
    send.to_string().into_bytes()
  };
  let file = || b"abc".to_vec();
  let sound = [("body", document("file-0")), ("file-0", file())];
  assert_eq!(send_parts(&router, &sound).await, (201, json!({ "messageId": 40, "missed": [] })));
  assert_eq!(desk.asked(), ["send a document of 3 bytes"]);
  let unsound = [
    (vec![("file-0", file())], "no part named body"),
    (vec![("body", document("file-1")), ("file-0", file())], "names the part file-1"),
    (
      vec![("body", document("file-0")), ("file-0", file()), ("file-1", file())],
      "file-1 is named by no file",
    ),
    (
      vec![("body", document("file-0")), ("file-0", file()), ("file-0", file())],
      "two parts named file-0",
    ),
  ];
  for (parts, why) in unsound {
    let (status, answer) = send_parts(&router, &parts).await;
    assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
    assert!(answer["error"].as_str().unwrap().contains(why), "{why}: {answer}");
  }
  assert_eq!(desk.asked().len(), 1, "a body of unsound parts never reaches the provider");
}

#[tokio::test]
async fn an_undeclared_send_is_refused_before_the_provider_is_asked() {
  let desk = Desk::new(&[ChatCapability::Text]);
  let router = router(&desk);
  let pin = json!({ "kind": "pin", "roomId": ROOM, "fields": { "messageId": 5, "on": true } });
  assert_eq!(
    call(&router, "POST", "/sends", Some(pin)).await,
    (
      422,
      json!({ "code": "unsupported-capability", "error": desk.unsupported(ChatCapability::Pin).to_string() })
    )
  );
  assert_eq!(desk.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_refusal_the_provider_answers_crosses_with_its_code_and_status() {
  let desk = Desk::new(&[ChatCapability::Delete]);
  let delete = json!({ "kind": "delete", "roomId": ROOM, "fields": { "messageId": 5 } });
  assert_eq!(
    call(&router(&desk), "POST", "/sends", Some(delete)).await,
    (410, json!({ "code": "gone", "error": "Platform: Message 5 is no longer there." }))
  );
}

#[tokio::test]
async fn a_provider_that_fails_answers_failed() {
  let desk = Desk::new(&[
    ChatCapability::Text,
    ChatCapability::FetchMedia,
    ChatCapability::RoomList,
    ChatCapability::ContactList,
    ChatCapability::MemberList,
    ChatCapability::StartChat,
  ]);
  desk.fails();
  let router = router(&desk);
  let failed = json!({ "code": "failed", "error": "The platform connection dropped." });
  let gated: Vec<_> = routes().into_iter().filter(|(_, path, _)| !ungated(path)).collect();
  for (method, path, body) in &gated {
    assert_eq!(
      call(&router, method, path, body.clone()).await,
      (500, failed.clone()),
      "{method} {path}"
    );
  }
  assert_eq!(desk.asked().len(), gated.len(), "{:?}", desk.asked());
}

#[tokio::test]
async fn files_are_refused_where_undeclared_and_fetched_as_one_page_where_declared() {
  let undeclared = Desk::new(&[ChatCapability::Text]);
  assert_eq!(
    call(&router(&undeclared), "GET", &files(5), None).await,
    (
      422,
      json!({
        "code": "unsupported-capability", "error": "Platform cannot fetch a picture or a file later.",
      })
    )
  );
  assert_eq!(undeclared.asked(), Vec::<String>::new());
  let declared = Desk::new(&[ChatCapability::FetchMedia]);
  let router = router(&declared);
  let file = |id: &str, name: &str| json!({ "id": id, "name": name, "mime": "image/png", "bytes": "iVA=" });
  assert_eq!(
    call(&router, "GET", &format!("{}?sentAt=1760000000000", files(5)), None).await,
    (
      200,
      json!({ "items": [file("file-1", "a.png"), file("file-2", "b.png")], "more": false })
    )
  );
  assert_eq!(
    call(&router, "GET", &files(6), None).await,
    (404, json!({ "code": "unavailable", "error": "The platform no longer has it." }))
  );
  assert_eq!(declared.asked(), ["files -100 5 Some(1760000000000)", "files -100 6 None"]);
}

#[tokio::test]
async fn the_rooms_of_the_account_are_refused_where_undeclared_and_paged_by_number_where_declared() {
  let undeclared = Desk::new(&[ChatCapability::Text]);
  assert_eq!(
    call(&router(&undeclared), "GET", "/rooms", None).await,
    (
      422,
      json!({ "code": "unsupported-capability", "error": "Platform cannot list the rooms of its account." })
    )
  );
  assert_eq!(undeclared.asked(), Vec::<String>::new());
  let declared = Desk::new(&[ChatCapability::RoomList]);
  let router = router(&declared);
  let listed = async |query: &str| {
    let (status, answer) = call(&router, "GET", &format!("/rooms{query}"), None).await;
    assert_eq!(status, 200, "{query}: {answer}");
    let ids: Vec<i64> = answer["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|room| room["id"].as_i64().unwrap())
      .collect();
    (ids, answer["more"].as_bool().unwrap())
  };
  assert_eq!(listed("").await, (vec![ROOM, -7, 5], false));
  assert_eq!(listed("?after=-100").await, (vec![-7, 5], false));
  assert_eq!(listed("?after=-100&limit=1").await, (vec![-7], true));
  assert_eq!(listed("?limit=3").await, (vec![ROOM, -7, 5], false));
  assert_eq!(listed("?after=5").await, (Vec::new(), false));
  let (status, answer) = call(&router, "GET", "/rooms", None).await;
  assert_eq!(
    answer["items"][0],
    json!({
      "id": ROOM, "owns": true, "identity": 7, "privateTo": null, "title": "A Room",
      "modes": null,
    }),
    "{status}"
  );
  let (status, answer) = call(&router, "GET", "/rooms?after=first", None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  assert_eq!(declared.asked().len(), 6);
}

#[tokio::test]
async fn the_contacts_of_the_account_are_refused_where_undeclared_and_paged_by_number_where_declared() {
  let undeclared = Desk::new(&[ChatCapability::RoomList]);
  assert_eq!(
    call(&router(&undeclared), "GET", "/contacts", None).await,
    (
      422,
      json!({ "code": "unsupported-capability", "error": "Platform cannot list the contacts of its account." })
    )
  );
  assert_eq!(undeclared.asked(), Vec::<String>::new());
  let declared = Desk::new(&[ChatCapability::ContactList]);
  let router = router(&declared);
  let listed = async |query: &str| {
    let (status, answer) = call(&router, "GET", &format!("/contacts{query}"), None).await;
    assert_eq!(status, 200, "{query}: {answer}");
    let ids: Vec<i64> = answer["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|contact| contact["id"].as_i64().unwrap())
      .collect();
    (ids, answer["more"].as_bool().unwrap())
  };
  assert_eq!(listed("").await, (vec![5, 30, OWNER], false));
  assert_eq!(listed("?after=5").await, (vec![30, OWNER], false));
  assert_eq!(listed("?after=5&limit=1").await, (vec![30], true));
  assert_eq!(listed("?after=42").await, (Vec::new(), false));
  assert_eq!(listed("?accountId=77&limit=2").await, (vec![5, 30], true));
  let (status, answer) = call(&router, "GET", "/contacts", None).await;
  assert_eq!(
    answer["items"],
    json!([
      { "id": 5, "name": "Five", "kind": "person", "roomId": null },
      { "id": 30, "name": "Thirty", "kind": "bot", "roomId": null },
      { "id": OWNER, "name": "The owner", "kind": "person", "roomId": ROOM },
    ]),
    "{status}"
  );
  for query in ["limit=many", "accountId=seven"] {
    let (status, answer) = call(&router, "GET", &format!("/contacts?{query}"), None).await;
    assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{query}: {answer}");
  }
  let mut asked = vec!["contacts for None"; 6];
  asked[4] = "contacts for Some(77)";
  assert_eq!(declared.asked(), asked);
}

#[tokio::test]
async fn a_send_in_a_persons_voice_naming_no_account_is_refused_before_the_provider_is_asked() {
  let desk = Desk::new(&[ChatCapability::Text]);
  desk.attaching();
  let router = router(&desk);
  let refused = json!({
    "code": "account-required",
    "error": "Platform: a send in a person's voice names no account of theirs."
  });
  for voice in ["human-reader", "human-avatar"] {
    let send = json!({ "kind": "text", "roomId": ROOM, "fields": { "text": "hi" }, "mode": voice });
    assert_eq!(call(&router, "POST", "/sends", Some(send)).await, (422, refused.clone()), "{voice}");
  }
  assert_eq!(desk.asked(), Vec::<String>::new());

  let named = json!({ "kind": "text", "roomId": ROOM, "fields": { "text": "hi" }, "mode": "human-reader",
    "accountId": 77 });
  let through = json!({ "kind": "text", "roomId": ROOM, "fields": { "text": "hi" }, "mode": "human-avatar",
    "messengerAccount": { "mode": "node", "node": "node-a" } });
  let own = json!({ "kind": "text", "roomId": ROOM, "fields": { "text": "hi" }, "mode": "bot-account" });
  for send in [named, through, own] {
    assert_eq!(call(&router, "POST", "/sends", Some(send.clone())).await.0, 201, "{send}");
  }
  assert_eq!(desk.asked(), vec![format!("send Text to {ROOM}"); 3]);
}

#[tokio::test]
async fn a_call_handing_a_persons_messenger_account_is_refused_where_the_provider_attaches_none() {
  let desk = Desk::new(&[
    ChatCapability::Text,
    ChatCapability::ContactList,
    ChatCapability::StartChat,
    ChatCapability::RoomList,
  ]);
  let router = router(&desk);
  let through = json!({ "mode": "node", "node": "node-a" });
  let send = json!({ "kind": "text", "roomId": ROOM, "fields": { "text": "hi" }, "accountId": 77,
    "messengerAccount": through });
  let start = json!({ "contactId": 5, "accountId": 77, "messengerAccount": through });
  let refused = json!({
    "code": "platform",
    "error": "Platform: Platform acts in its own account alone and attaches no person's own messenger account."
  });
  assert_eq!(call(&router, "POST", "/sends", Some(send)).await, (422, refused.clone()));
  assert_eq!(call(&router, "POST", "/rooms", Some(start)).await, (422, refused.clone()));
  assert_eq!(
    call(&router, "GET", "/contacts?accountId=77&messengerMode=own&messengerHandle=someone", None).await,
    (422, refused.clone())
  );
  assert_eq!(
    call(&router, "GET", "/rooms?accountId=77&messengerMode=node&messengerNode=node-a", None).await,
    (422, refused.clone())
  );
  assert_eq!(
    call(
      &router,
      "GET",
      "/attached-person?accountId=77&messengerMode=node&messengerNode=node-a",
      None
    )
    .await,
    (422, refused)
  );
  assert_eq!(desk.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_provider_that_attaches_people_is_handed_the_messenger_account_and_a_wayless_one_is_a_bad_request()
 {
  let desk = Desk::new(&[ChatCapability::ContactList, ChatCapability::StartChat, ChatCapability::RoomList]);
  desk.attaching();
  let router = router(&desk);
  let (status, answer) =
    call(&router, "GET", "/rooms?accountId=77&messengerMode=node&messengerNode=node-a", None).await;
  assert_eq!(status, 200, "{answer}");
  let (status, answer) = call(&router, "GET", "/rooms?messengerNode=node-a", None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  let (status, answer) =
    call(&router, "GET", "/contacts?accountId=77&messengerMode=node&messengerNode=node-a", None).await;
  assert_eq!(status, 200, "{answer}");
  let start =
    json!({ "contactId": 5, "accountId": 77, "messengerAccount": { "mode": "own", "handle": "someone" } });
  let (status, answer) = call(&router, "POST", "/rooms", Some(start)).await;
  assert_eq!(status, 201, "{answer}");
  let (status, answer) = call(&router, "GET", "/contacts?messengerNode=node-a", None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  // A provider that supplies no answer of its own cannot tell whose account it attached as.
  assert_eq!(
    call(
      &router,
      "GET",
      "/attached-person?accountId=77&messengerMode=node&messengerNode=node-a",
      None
    )
    .await,
    (200, json!({ "personId": null }))
  );
  let (status, answer) = call(&router, "GET", "/attached-person?messengerNode=node-a", None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  assert_eq!(
    desk.asked(),
    vec![
      "rooms of Some(77) through ChatMessengerAccount { mode: Node, handle: None, node: Some(\"node-a\") }"
        .to_owned(),
      "rooms".to_owned(),
      "through ChatMessengerAccount { mode: Node, handle: None, node: Some(\"node-a\") }".to_owned(),
      "contacts for Some(77)".to_owned(),
      "start OneToOne { contact_id: 5 } for Some(77)".to_owned(),
    ]
  );
}

#[tokio::test]
async fn a_rooms_members_are_refused_where_undeclared_and_answered_whole_or_not_found_where_declared() {
  let undeclared = Desk::new(&[ChatCapability::ContactList]);
  assert_eq!(
    call(&router(&undeclared), "GET", &format!("/rooms/{ROOM}/members"), None).await,
    (
      422,
      json!({ "code": "unsupported-capability", "error": "Platform cannot list the members of a room." })
    )
  );
  assert_eq!(undeclared.asked(), Vec::<String>::new());
  let declared = Desk::new(&[ChatCapability::MemberList]);
  let router = router(&declared);
  assert_eq!(
    call(&router, "GET", &format!("/rooms/{ROOM}/members"), None).await,
    (
      200,
      json!({ "members": [
        { "person": OWNER, "name": "The owner", "statusMessage": "Away" },
        { "person": null, "name": "A guest", "statusMessage": null },
      ] })
    )
  );
  assert_eq!(
    call(&router, "GET", "/rooms/-7/members", None).await,
    (
      404,
      json!({ "code": "not-found", "error": "Platform: no members of room -7 are read yet" })
    )
  );
  assert_eq!(declared.asked(), ["members of -100", "members of -7"]);
}

#[tokio::test]
async fn a_start_of_an_undeclared_shape_is_refused_before_the_provider_is_asked() {
  let one_to_one = Desk::new(&[ChatCapability::StartGroup]);
  assert_eq!(
    call(&router(&one_to_one), "POST", "/rooms", Some(json!({ "contactId": 5 }))).await,
    (
      422,
      json!({ "code": "unsupported-capability", "error": "Platform cannot start a conversation with a contact." })
    )
  );
  assert_eq!(one_to_one.asked(), Vec::<String>::new());
  let group = Desk::new(&[ChatCapability::StartChat]);
  assert_eq!(
    call(&router(&group), "POST", "/rooms", Some(json!({ "title": "Plans", "contactIds": [5] }))).await,
    (
      422,
      json!({ "code": "unsupported-capability", "error": "Platform cannot start a group conversation." })
    )
  );
  assert_eq!(group.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_start_of_no_sound_shape_is_a_bad_request() {
  let desk = Desk::new(&[ChatCapability::StartChat, ChatCapability::StartGroup]);
  let router = router(&desk);
  for (body, said) in [
    (json!({ "title": " ", "contactIds": [5] }), Some("A group's title is blank.")),
    (json!({ "title": "Plans", "contactIds": [] }), Some("A group names no contact.")),
    (
      json!({ "title": "Plans", "contactIds": [5, 6, 5] }),
      Some("A group names contact 5 twice."),
    ),
    (json!({ "contactId": 5, "title": "Plans" }), None),
    (json!({ "contactId": 5, "contactIds": [5] }), None),
    (json!({ "contactIds": [5] }), None),
    (json!({ "contactId": 5, "accountId": "seven" }), None),
    (json!({ "contactId": 5, "accountId": 7, "account": 7 }), None),
    (json!({ "accountId": 7 }), None),
    (json!({}), None),
  ] {
    let (status, answer) = call(&router, "POST", "/rooms", Some(body.clone())).await;
    assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{body}: {answer}");
    if let Some(said) = said {
      assert_eq!(answer["error"], said, "{body}");
    }
  }
  assert_eq!(desk.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn a_declared_start_is_answered_with_its_room_or_why_not() {
  let desk = Desk::new(&[ChatCapability::StartChat, ChatCapability::StartGroup]);
  let router = router(&desk);
  let (status, room) = call(&router, "POST", "/rooms", Some(json!({ "contactId": 5 }))).await;
  assert_eq!(
    (status, room),
    (
      201,
      json!({
        "id": 5, "owns": true, "identity": null, "privateTo": 5, "title": "Five",
        "modes": ["human-reader"],
      })
    )
  );
  let (status, room) = call(&router, "POST", "/rooms", Some(json!({ "contactId": OWNER }))).await;
  assert_eq!((status, &room["id"]), (201, &json!(ROOM)), "the one-to-one that stood");
  let (status, room) = call(
    &router,
    "POST",
    "/rooms",
    Some(json!({ "title": "Plans", "contactIds": [5, 30], "accountId": 77 })),
  )
  .await;
  assert_eq!((status, &room["id"], &room["title"]), (201, &json!(-300), &json!("Plans")));
  assert_eq!(
    call(&router, "POST", "/rooms", Some(json!({ "contactId": UNKNOWN }))).await,
    (404, json!({ "code": "not-found", "error": "Platform knows no contact 13." }))
  );
  assert_eq!(
    call(&router, "POST", "/rooms", Some(json!({ "contactId": 66 }))).await,
    (
      422,
      json!({ "code": "platform", "error": "Platform: That person takes no new conversations." })
    )
  );
  assert_eq!(
    desk.asked(),
    [
      "start OneToOne { contact_id: 5 } for None",
      "start OneToOne { contact_id: 42 } for None",
      "start Group { title: \"Plans\", contact_ids: [5, 30] } for Some(77)",
      "start OneToOne { contact_id: 13 } for None",
      "start OneToOne { contact_id: 66 } for None",
    ]
  );
}

#[tokio::test]
async fn the_dialect_routes_answer_from_the_dialect() {
  let router = router(&Desk::new(&[]));
  assert_eq!(
    call(&router, "POST", "/dialect/readings", Some(json!({ "text": "first part\n\nsecond" }))).await,
    (
      200,
      json!({
        "markup": "FIRST PART\n\nSECOND", "plain": "first part\n\nsecond", "formatted": true,
        "parts": ["first part", "second"], "fold": "[folded] first part\n\nsecond",
      })
    )
  );
  assert_eq!(
    call(&router, "POST", "/dialect/readings", Some(json!({ "text": "short" }))).await,
    (
      200,
      json!({ "markup": "SHORT", "plain": "short", "formatted": true, "parts": ["short"], "fold": null })
    )
  );
  assert_eq!(
    call(&router, "POST", "/dialect/checks", Some(json!({ "markup": "<B Open" }))).await,
    (200, json!({ "fault": "A tag is left open.", "visible": "<b open" }))
  );
  assert_eq!(
    call(&router, "POST", "/dialect/checks", Some(json!({ "markup": "<B>Shut</B>" }))).await,
    (200, json!({ "fault": null, "visible": "<b>shut</b>" }))
  );
}

#[tokio::test]
async fn a_room_and_a_persons_private_room_are_answered_from_the_provider_and_an_unknown_room_is_not_found()
{
  let desk = Desk::new(&[]);
  let router = router(&desk);
  assert_eq!(
    call(&router, "GET", &format!("/rooms/{ROOM}"), None).await,
    (
      200,
      json!({
        "id": ROOM, "owns": true, "identity": 7, "privateTo": OWNER, "title": "A Room",
        "modes": null,
      })
    )
  );
  assert_eq!(
    call(&router, "GET", &format!("/rooms/{ELSEWHERE}"), None).await,
    (
      200,
      json!({
        "id": ELSEWHERE, "owns": false, "identity": null, "privateTo": null, "title": null,
        "modes": ["human-reader"],
      })
    )
  );
  assert_eq!(
    call(&router, "GET", &format!("/rooms/{UNKNOWN}"), None).await,
    (404, json!({ "code": "not-found", "error": "Nothing is known of room 13." }))
  );
  let private_room = |person: i64| format!("/people/{person}/private-room");
  assert_eq!(call(&router, "GET", &private_room(OWNER), None).await, (200, json!({ "roomId": ROOM })));
  assert_eq!(call(&router, "GET", &private_room(5), None).await, (200, json!({ "roomId": null })));
  assert_eq!(
    desk.asked(),
    [
      "room -100",
      "room 9",
      "room 13",
      &format!("private room of {OWNER}"),
      "private room of 5"
    ]
  );
}

/// One request with the token and no body, answered with its status, its type and its bytes.
async fn fetch(router: &Router, path: &str) -> (u16, Option<String>, Vec<u8>) {
  let request = Request::builder()
    .method("GET")
    .uri(path)
    .header("authorization", format!("Bearer {TOKEN}"))
    .body(Body::empty())
    .unwrap();
  let answer = router.clone().oneshot(request).await.expect("the router answers");
  let status = answer.status().as_u16();
  let mime = answer.headers().get("content-type").map(|value| value.to_str().unwrap().to_owned());
  let bytes = to_bytes(answer.into_body(), usize::MAX).await.expect("the answer has a body");
  (status, mime, bytes.to_vec())
}

#[tokio::test]
async fn a_provider_that_does_not_declare_avatars_keeps_none_and_is_not_asked() {
  let desk = Desk::new(&[ChatCapability::Text]);
  let router = router(&desk);
  assert_eq!(
    call(&router, "GET", "/avatars", None).await,
    (200, json!({ "items": [], "more": false }))
  );
  assert_eq!(
    call(&router, "GET", &format!("/rooms/{ROOM}/avatar"), None).await,
    (
      404,
      json!({ "code": "not-found", "error": "No profile picture is kept for room -100." })
    )
  );
  assert_eq!(desk.asked(), Vec::<String>::new());
}

#[tokio::test]
async fn the_kept_pictures_are_paged_oldest_first_from_the_cursor_and_never_parted_at_one_moment() {
  let desk = Desk::new(&[ChatCapability::Avatars]);
  let router = router(&desk);
  let listed = async |query: &str| {
    let (status, answer) = call(&router, "GET", &format!("/avatars{query}"), None).await;
    assert_eq!(status, 200, "{query}: {answer}");
    let subjects: Vec<String> = answer["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|avatar| format!("{} {} {}", avatar["kind"].as_str().unwrap(), avatar["id"], avatar["takenAt"]))
      .collect();
    (subjects, answer["more"].as_bool().unwrap())
  };
  let every = ["room -100 1000", "room 9 2000", "person 7 2000", "person 42 3000"];
  assert_eq!(listed("").await, (every.map(String::from).to_vec(), false));
  assert_eq!(listed("?after=1000").await, (every[1..].iter().map(|s| s.to_string()).collect(), false));
  assert_eq!(
    listed("?after=1000&limit=1").await,
    (every[1..3].iter().map(|s| s.to_string()).collect(), true)
  );
  assert_eq!(
    listed("?after=1000&limit=3").await,
    (every[1..].iter().map(|s| s.to_string()).collect(), false)
  );
  assert_eq!(listed("?limit=1").await, (vec![every[0].to_string()], true));
  assert_eq!(listed("?limit=0").await, (Vec::new(), true));
  assert_eq!(listed("?after=3000").await, (Vec::new(), false));
  let (status, answer) = call(&router, "GET", "/avatars?after=yesterday", None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  assert_eq!(desk.asked().len(), 7);
}

#[tokio::test]
async fn a_kept_picture_is_answered_as_its_bytes_and_a_missing_one_as_not_found() {
  let desk = Desk::new(&[ChatCapability::Avatars]);
  desk.unconfigured("No token is configured.");
  let router = router(&desk);
  assert_eq!(
    fetch(&router, &format!("/rooms/{ROOM}/avatar")).await,
    (200, Some("image/jpeg".into()), vec![0xff, 0xd8, 0xff]),
    "a kept picture is served whatever state the provider is in"
  );
  assert_eq!(
    call(&router, "GET", "/people/7/avatar", None).await,
    (404, json!({ "code": "not-found", "error": "No profile picture is kept for person 7." }))
  );
  assert_eq!(desk.asked(), ["avatar room -100", "avatar person 7"]);
  desk.fails();
  let failed = json!({ "code": "failed", "error": "The platform connection dropped." });
  assert_eq!(
    call(&router, "GET", &format!("/rooms/{ROOM}/avatar"), None).await,
    (500, failed.clone())
  );
  assert_eq!(call(&router, "GET", "/avatars", None).await, (500, failed));
}

#[tokio::test]
async fn people_are_found_by_name_where_declared_and_a_blank_name_or_an_undeclared_search_asks_nothing() {
  let undeclared = Desk::new(&[ChatCapability::ContactList]);
  let (status, answer) = call(&router(&undeclared), "GET", "/people?name=Seven", None).await;
  assert_eq!((status, &answer["code"]), (422, &json!("unsupported-capability")), "{answer}");
  assert_eq!(undeclared.asked(), Vec::<String>::new());

  let desk = Desk::new(&[ChatCapability::FindPeople]);
  let router = router(&desk);
  let (status, answer) = call(&router, "GET", "/people?name=%20", None).await;
  assert_eq!((status, &answer["code"]), (400, &json!("bad-request")), "{answer}");
  let (status, answer) = call(&router, "GET", "/people?accountId=77&name=%20Seven%20", None).await;
  assert_eq!(status, 200, "{answer}");
  assert_eq!(
    answer,
    json!({
      "items": [
        { "id": 7, "name": "Seven Person", "kind": "person", "roomId": null },
        { "id": 8, "name": "Seven Bot", "kind": "bot", "roomId": 80 },
      ],
      "more": false,
    })
  );
  assert_eq!(
    call(&router, "GET", "/people?name=Nobody", None).await,
    (200, json!({ "items": [], "more": false }))
  );
  assert_eq!(
    desk.asked(),
    vec!["people named Seven for Some(77)".to_owned(), "people named Nobody for None".to_owned()]
  );
}
