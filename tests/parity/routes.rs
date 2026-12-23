//! The real provider router served to the real provider client, and the real link calling the real
//! receiving-side router.

use super::*;

const TOKEN: &str = "the-shared-token";

/// The person the first private room fixture is asked for; each next one is asked for the next person.
const FIRST_PERSON: i64 = 42;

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
