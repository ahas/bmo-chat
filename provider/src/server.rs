//! The server for the provider routes: every route `docs/protocol.md` lists for a provider, over any
//! provider, behind the token the serving service supplies.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{StatusCode, Uri};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde::de::DeserializeOwned;

use crate::admission::{Admission, Standing};
use crate::avatar::{AvatarsQuery, ChatAvatar, ChatAvatarKind, ChatPicture};
use crate::bodies::{
  AccountRoomsQuery, ChatHealth, DialectCheck, DialectChecked, DialectRead, DialectReading, Page,
  ProviderPrivateRoom, ProviderRoom,
};
use crate::capability::ChatCapability;
use crate::contacts::{
  AttachedQuery, ChatAttached, ChatContact, ChatStartRequest, ChatStartResult, ContactsQuery, PeopleQuery,
};
use crate::declaration::ChatDeclaration;
use crate::error::{ErrorCode, WireError};
use crate::media::{ChatMediaRequest, ChatMediaResult, FilesQuery};
use crate::members::{ChatMembers, ChatMembersResult};
use crate::parts::{Outgoing, arrived};
use crate::provider::{ChatFailure, ChatProvider};
use crate::send::{ChatSendRequest, ChatSendResult, ChatSent};

/// The provider routes over `provider`, each answering only a request that carries the admission's token as its
/// bearer token, or the key of a unit its callers admit. The serving service mounts the router where it likes and
/// supplies the admission from its own configuration. No body limit is set, since a send carries its files in its body, and a file part is
/// written to the provider's spool as it arrives rather than held in memory.
pub fn provider_router(provider: Arc<dyn ChatProvider>, admission: impl Into<Admission>) -> Router {
  let served = Served {
    provider,
    admission: admission.into(),
  };
  Router::new()
    .route("/declaration", get(declaration))
    .route("/health", get(health))
    .route("/sends", post(send))
    .route("/accounts-changed", post(accounts_changed))
    .route("/rooms", get(account_rooms).post(start_chat))
    .route("/contacts", get(contacts))
    .route("/people", get(people))
    .route("/attached-person", get(attached_person))
    .route("/rooms/{room_id}", get(room))
    .route("/rooms/{room_id}/members", get(members))
    .route("/people/{person_id}/private-room", get(private_room))
    .route("/rooms/{room_id}/messages/{message_id}/files", get(files))
    .route("/dialect/readings", post(dialect_reading))
    .route("/dialect/checks", post(dialect_check))
    .route("/avatars", get(avatars))
    .route("/rooms/{room_id}/avatar", get(room_avatar))
    .route("/people/{person_id}/avatar", get(person_avatar))
    .fallback(no_route)
    .method_not_allowed_fallback(no_route)
    .layer(DefaultBodyLimit::disable())
    .layer(from_fn_with_state(served.clone(), authorized))
    .with_state(served)
}

#[derive(Clone)]
struct Served {
  provider: Arc<dyn ChatProvider>,
  admission: Admission,
}

/// A provider that failed while answering is answered `failed`, with the failure as the sentence.
impl From<ChatFailure> for WireError {
  fn from(failure: ChatFailure) -> Self {
    WireError::new(ErrorCode::Failed, failure.to_string())
  }
}

type Answered<T> = Result<Json<T>, WireError>;

async fn authorized(State(served): State<Served>, request: Request, next: Next) -> Response {
  match served.admission.stand(request.headers(), request.method(), request.uri().path()).await {
    Standing::Admitted => next.run(request).await,
    Standing::Missing => {
      WireError::new(ErrorCode::Unauthorized, "The bearer token is missing or wrong.").into_response()
    }
    Standing::Refused => {
      WireError::new(ErrorCode::Forbidden, "The key is known, but its unit may not make this call.")
        .into_response()
    }
  }
}

async fn no_route(request: Request) -> WireError {
  no_route_at(request.method().as_str(), request.uri())
}

fn no_route_at(method: &str, uri: &Uri) -> WireError {
  WireError::new(ErrorCode::NoRoute, format!("There is no route at {method} {}.", uri.path()))
}

/// The body read as the shape the route takes.
fn read<T: DeserializeOwned>(body: &Bytes) -> Result<T, WireError> {
  serde_json::from_slice(body).map_err(|error| {
    WireError::new(ErrorCode::BadRequest, format!("The body is not the shape this route takes: {error}."))
  })
}

/// The query read as the shape the route takes.
fn query<T>(query: Result<Query<T>, QueryRejection>) -> Result<T, WireError> {
  let Query(query) = query.map_err(|rejection| {
    WireError::new(
      ErrorCode::BadRequest,
      format!("The query is not the shape this route takes: {rejection}."),
    )
  })?;
  Ok(query)
}

/// The path's keys, where they are numbers; a key that is not names no route.
fn keys<T>(uri: &Uri, path: Result<Path<T>, PathRejection>) -> Result<T, WireError> {
  let Path(keys) = path.map_err(|_| no_route_at("GET", uri))?;
  Ok(keys)
}

/// The provider, where it is ready to answer the gated routes.
fn ready(served: &Served) -> Result<&dyn ChatProvider, WireError> {
  let provider = &*served.provider;
  let ChatHealth { ready, reason, .. } = provider.health();
  if ready {
    return Ok(provider);
  }
  let label = provider.label();
  let error = match reason {
    Some(reason) => format!("{label} is not ready yet: {reason}"),
    None => format!("{label} is not ready yet."),
  };
  Err(WireError::new(ErrorCode::NotReady, error))
}

async fn declaration(State(served): State<Served>) -> Json<ChatDeclaration> {
  Json(served.provider.declaration())
}

async fn health(State(served): State<Served>) -> Json<ChatHealth> {
  Json(served.provider.health())
}

/// A send the provider performed is answered 201 with what it came to; a refusal, in the error shape. Its body
/// is JSON, or multipart with each file part written into the provider's spool as it arrives.
async fn send(
  State(served): State<Served>,
  body: Request,
) -> Result<(StatusCode, Json<ChatSent>), WireError> {
  let request: ChatSendRequest = arrived(body, &served.provider.spool()).await?;
  let provider = ready(&served)?;
  if let Some(refusal) = provider.undeclared(request.send.kind().into()) {
    return Err(refusal.into());
  }
  if let Some(refusal) = provider.unnamed(&request) {
    return Err(refusal.into());
  }
  if let Some(refusal) = provider.unattached(request.messenger_account.as_ref()) {
    return Err(refusal.into());
  }
  match provider.send(request).await? {
    ChatSendResult::Sent(sent) => Ok((StatusCode::CREATED, Json(sent))),
    ChatSendResult::Refused(refusal) => Err(refusal.into()),
  }
}

/// Word that the people's messenger accounts changed, told to the provider at the moment a person sets or
/// removes one or moves its node, so the provider re-reads the accounts list and applies it at once. Answered
/// 201 where the provider took the word.
async fn accounts_changed(State(served): State<Served>) -> Result<StatusCode, WireError> {
  let provider = ready(&served)?;
  provider.accounts_changed().await?;
  Ok(StatusCode::CREATED)
}

/// The rooms of the account the query names, or of the provider's own, as one page; refused where the provider
/// does not declare `roomList`.
async fn account_rooms(
  State(served): State<Served>,
  asked: Result<Query<AccountRoomsQuery>, QueryRejection>,
) -> Answered<Page<ProviderRoom>> {
  let asked = query(asked)?;
  let provider = ready(&served)?;
  if let Some(refusal) = provider.undeclared(ChatCapability::RoomList) {
    return Err(refusal.into());
  }
  let messenger = asked.messenger_account().map_err(|why| {
    WireError::new(ErrorCode::BadRequest, format!("The query is not the shape this route takes: {why}."))
  })?;
  if let Some(refusal) = provider.unattached(messenger.as_ref()) {
    return Err(refusal.into());
  }
  let rooms = provider.account_rooms_through(asked.account_id, messenger.as_ref()).await?;
  Ok(Json(asked.page(rooms)))
}

/// A conversation started, answered 201 with its room; a start of no sound shape is a bad request, and no
/// contact and a refusal are answered in the error shape.
async fn start_chat(
  State(served): State<Served>,
  body: Bytes,
) -> Result<(StatusCode, Json<ProviderRoom>), WireError> {
  let request: ChatStartRequest = read(&body)?;
  if let Some(fault) = request.start.fault() {
    return Err(WireError::new(ErrorCode::BadRequest, fault));
  }
  let provider = ready(&served)?;
  if let Some(refusal) = provider.undeclared(request.start.capability()) {
    return Err(refusal.into());
  }
  if let Some(refusal) = provider.unattached(request.messenger_account.as_ref()) {
    return Err(refusal.into());
  }
  match provider.start_chat(request).await? {
    ChatStartResult::Started(room) => Ok((StatusCode::CREATED, Json(room))),
    ChatStartResult::NoContact { contact_id } => Err(WireError::new(
      ErrorCode::NotFound,
      format!("{} knows no contact {contact_id}.", provider.label()),
    )),
    ChatStartResult::Refused(refusal) => Err(refusal.into()),
  }
}

/// The contacts of the account the query names, or of the provider's own, as one page; refused where the
/// provider does not declare `contactList`.
async fn contacts(
  State(served): State<Served>,
  asked: Result<Query<ContactsQuery>, QueryRejection>,
) -> Answered<Page<ChatContact>> {
  let asked = query(asked)?;
  let provider = ready(&served)?;
  if let Some(refusal) = provider.undeclared(ChatCapability::ContactList) {
    return Err(refusal.into());
  }
  let messenger = asked.messenger_account().map_err(|why| {
    WireError::new(ErrorCode::BadRequest, format!("The query is not the shape this route takes: {why}."))
  })?;
  if let Some(refusal) = provider.unattached(messenger.as_ref()) {
    return Err(refusal.into());
  }
  Ok(Json(asked.page(provider.contacts_through(asked.account_id, messenger.as_ref()).await?)))
}

/// The people the platform offers under the query's name, found for the account the query names or for the
/// provider's own, answered whole as one page; refused where the provider does not declare `findPeople`, and a
/// blank name is a bad request.
async fn people(
  State(served): State<Served>,
  asked: Result<Query<PeopleQuery>, QueryRejection>,
) -> Answered<Page<ChatContact>> {
  let asked = query(asked)?;
  let name = asked.name.trim();
  if name.is_empty() {
    return Err(WireError::new(ErrorCode::BadRequest, "A search for people names no one to find."));
  }
  let provider = ready(&served)?;
  if let Some(refusal) = provider.undeclared(ChatCapability::FindPeople) {
    return Err(refusal.into());
  }
  let messenger = asked.messenger_account().map_err(|why| {
    WireError::new(ErrorCode::BadRequest, format!("The query is not the shape this route takes: {why}."))
  })?;
  if let Some(refusal) = provider.unattached(messenger.as_ref()) {
    return Err(refusal.into());
  }
  let items = provider.people(asked.account_id, messenger.as_ref(), name).await?;
  Ok(Json(Page { items, more: false }))
}

/// The person number of the account the query's messenger account attaches as, or null where the provider cannot
/// tell; refused where the provider attaches no person's account.
async fn attached_person(
  State(served): State<Served>,
  asked: Result<Query<AttachedQuery>, QueryRejection>,
) -> Answered<ChatAttached> {
  let asked = query(asked)?;
  let provider = ready(&served)?;
  let messenger = asked.messenger_account();
  if let Some(refusal) = provider.unattached(Some(&messenger)) {
    return Err(refusal.into());
  }
  let person_id = provider.attached_person(asked.account_id, &messenger).await?;
  Ok(Json(ChatAttached { person_id }))
}

async fn room(
  State(served): State<Served>,
  uri: Uri,
  path: Result<Path<i64>, PathRejection>,
) -> Answered<ProviderRoom> {
  let room_id = keys(&uri, path)?;
  let room = ready(&served)?.room(room_id).await?;
  let room = room
    .ok_or_else(|| WireError::new(ErrorCode::NotFound, format!("Nothing is known of room {room_id}.")))?;
  Ok(Json(room))
}

/// The members of a room, whole; refused where the provider does not declare `memberList`, and answered
/// `not-found` with the provider's reason where it holds none of them.
async fn members(
  State(served): State<Served>,
  uri: Uri,
  path: Result<Path<i64>, PathRejection>,
) -> Answered<ChatMembers> {
  let room_id = keys(&uri, path)?;
  let provider = ready(&served)?;
  if let Some(refusal) = provider.undeclared(ChatCapability::MemberList) {
    return Err(refusal.into());
  }
  match provider.members(room_id).await? {
    ChatMembersResult::Listed(members) => Ok(Json(ChatMembers { members })),
    ChatMembersResult::Unheld { reason } => {
      Err(WireError::new(ErrorCode::NotFound, format!("{}: {reason}", provider.label())))
    }
    ChatMembersResult::Refused(refusal) => Err(refusal.into()),
  }
}

async fn private_room(
  State(served): State<Served>,
  uri: Uri,
  path: Result<Path<i64>, PathRejection>,
) -> Answered<ProviderPrivateRoom> {
  let person = keys(&uri, path)?;
  let room_id = ready(&served)?.private_room(person).await?;
  Ok(Json(ProviderPrivateRoom { room_id }))
}

/// The fetched files are answered as one page, each as the provider holds it: a file in memory inline and a
/// file on disk as a part, read from the disk as the answer is sent. Files the platform would not give, and a
/// refusal, are answered in the error shape.
async fn files(
  State(served): State<Served>,
  uri: Uri,
  path: Result<Path<(i64, i64)>, PathRejection>,
  asked: Result<Query<FilesQuery>, QueryRejection>,
) -> Result<Response, WireError> {
  let (room_id, message_id) = keys(&uri, path)?;
  let FilesQuery { sent_at } = query(asked)?;
  let provider = ready(&served)?;
  if let Some(refusal) = provider.undeclared(ChatCapability::FetchMedia) {
    return Err(refusal.into());
  }
  let request = ChatMediaRequest {
    room_id,
    message_id,
    sent_at,
  };
  match provider.fetch_media(request).await? {
    ChatMediaResult::Fetched(files) => {
      let page = Outgoing::of(&Page::whole(files)).map_err(|error| {
        WireError::new(ErrorCode::Failed, format!("The fetched files could not be answered: {error}."))
      })?;
      page.answer().await
    }
    ChatMediaResult::Unavailable { reason } => Err(WireError::new(ErrorCode::Unavailable, reason)),
    ChatMediaResult::Refused(refusal) => Err(refusal.into()),
  }
}

async fn dialect_reading(State(served): State<Served>, body: Bytes) -> Answered<DialectReading> {
  let DialectRead { text } = read(&body)?;
  let dialect = served.provider.dialect();
  Ok(Json(DialectReading {
    markup: dialect.convert(&text),
    parts: dialect.parts(&text),
    fold: dialect.folded(&text),
  }))
}

async fn dialect_check(State(served): State<Served>, body: Bytes) -> Answered<DialectChecked> {
  let DialectCheck { markup } = read(&body)?;
  let dialect = served.provider.dialect();
  Ok(Json(DialectChecked {
    fault: dialect.fault(&markup),
    visible: dialect.visible(&markup),
  }))
}

async fn avatars(
  State(served): State<Served>,
  asked: Result<Query<AvatarsQuery>, QueryRejection>,
) -> Answered<Page<ChatAvatar>> {
  let asked = query(asked)?;
  let provider = &*served.provider;
  if !provider.can().contains(&ChatCapability::Avatars) {
    return Ok(Json(Page::whole(Vec::new())));
  }
  Ok(Json(asked.page(provider.avatars().await?)))
}

async fn room_avatar(
  State(served): State<Served>,
  uri: Uri,
  path: Result<Path<i64>, PathRejection>,
) -> Result<Response, WireError> {
  picture(&served, ChatAvatarKind::Room, keys(&uri, path)?).await
}

async fn person_avatar(
  State(served): State<Served>,
  uri: Uri,
  path: Result<Path<i64>, PathRejection>,
) -> Result<Response, WireError> {
  picture(&served, ChatAvatarKind::Person, keys(&uri, path)?).await
}

/// The picture kept for a room or a person, as its bytes; `not-found` where none is kept.
async fn picture(served: &Served, kind: ChatAvatarKind, id: i64) -> Result<Response, WireError> {
  let provider = &*served.provider;
  let kept = if provider.can().contains(&ChatCapability::Avatars) {
    provider.avatar(kind, id).await?
  } else {
    None
  };
  let ChatPicture { mime, bytes } = kept.ok_or_else(|| {
    WireError::new(ErrorCode::NotFound, format!("No profile picture is kept for {kind} {id}."))
  })?;
  Ok(([(CONTENT_TYPE, mime)], bytes).into_response())
}
