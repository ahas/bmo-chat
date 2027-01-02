# The chat wire protocol

Providers and the receiving side are separate services and reach each other over HTTP with JSON bodies.
Every route below is part of the protocol. A route that is not here is not part of the base, whatever service
answers it. The pieces the bodies carry (messages, sends, refusals, declarations) are stated in `contract.md`,
and the wire format and API design every route follows in `conventions.md`.

There are two directions:

- **Provider routes**: a provider serves them (bmo-chat supplies the server) and the receiving side calls
  them (bmo-chat-client supplies the client). One client reaches every provider at the base address the
  receiving side's own configuration gives for it.
- **Receiving-side routes**: the receiving side serves them (bmo-chat-client supplies the server) and a
  provider calls them (bmo-chat supplies the link). The provider's own configuration gives the receiving
  side's base address.

Paths below are relative to that base address. A service may mount the routes under a prefix of its own.

This document states the libraries and the plugin as they stand on the set's main; their version is the
set's (`conventions.md`, 「Versions」), and a caller of a sibling depends on it by path, never by a version.

## The OpenAPI documents

Each direction is stated in OpenAPI 3.1 for a service written in any language, in its own document beside
this one, since the two sides serve paths of the same shape: `openapi/provider.json` for the provider routes
and `openapi/receiver.json` for the receiving-side routes. Each states every route's method and path, its
parameters, its request body, its answers and the error codes it can give, with every body as a JSON Schema.
A body is described as its sender writes it, so a field the sender may leave out is not required, and a
nullable field is required and may be null. A route that takes files as parts states both forms of its body,
the JSON and the multipart. The provider document also carries the harness plugin's tools
under `x-tools` and the plugin itself under `x-harness`.

bmo-chat-plugin generates both documents from the types bmo-chat-client sends and reads and from the tools
its MCP server lists, and its tests fail when a committed file differs from what it generates.
`cargo run -p bmo-chat-plugin --example openapi -- provider > docs/openapi/provider.json` writes the provider
document again, and the same with `receiver` the receiving side's. This document is the canonical statement:
where it and a generated document disagree, the code is repaired and the documents generated again.

## Conventions

The wire format is the common one of `conventions.md`: camelCase keys, times as integers of epoch
milliseconds, rooms, people and messages as signed 64-bit integers, lists as `{"items", "more"}` pages, and
every failure in the error shape. Beside it:

- **Optional and nullable fields.** An optional field may be left out. A field described as nullable is sent
  as null when it has no value.
- **Bytes.** Bytes inside a JSON body are base64 strings (standard alphabet, with padding). A file's bytes may
  instead cross as a part of a multipart body (see "Files carried as parts"). A profile picture is the one
  answer that is not JSON: it is answered as its own bytes, typed by `Content-Type`.
- **Auth.** Every route, on both sides, needs an `Authorization: Bearer <token>` header. The token is supplied
  by the service that serves the routes, from its own configuration; the libraries read no environment
  variable themselves. A caller is configured with the token of the service it calls. A request with a
  missing or wrong token is answered 401.
  A serving service may also admit the units that call under a key of their own, handing the router callers it
  has the account service answer for: the bearer is then a unit's key, and a key the callers do not admit, whether
  the account service does not know it or does not hold the call for its unit, is answered 403 `forbidden`, and a
  key that could not be judged because the account service did not answer is answered 503 `not-ready`. Every
  answer to a call let in under a key carries the header `Key-Taken`, so a 403 carrying it refuses what was asked
  and not the key. The callers are asked of the key and the call (its method, its path and the person its `Acting-Account` header
  names) and never of the token; which relation on which object a call needs is the serving service's own.
- **Refusals are errors.** A send the provider does not perform and a file it cannot fetch are answered with a
  non-2xx status in the error shape, like a request that could not be answered at all. A 2xx answer is
  always the route's success.

### Files carried as parts

Three request bodies carry files: a send (`POST /sends`), a hand-over (`PUT /rooms/{roomId}/messages/{messageId}`)
and a gathering's patch (`PATCH` of the same path), and one answer does: the fetch of a message's files
(`GET /rooms/{roomId}/messages/{messageId}/files`). Each of those bodies comes in either of two forms:

- **JSON** (`Content-Type: application/json`): every file's bytes inline, as a base64 string.
- **Multipart** (`Content-Type: multipart/form-data`): the part named `body` is the JSON body, typed
  `application/json`. A file whose bytes are not inline is written in it as `{"part": "<name>"}` where its
  base64 string would stand, and its bytes are the part of that name, as they are, with no encoding. A file
  may still be inline in a multipart body.

A multipart request body is answered 400 `bad-request` where it has no `body` part, carries two parts of one
name, names a part it does not carry, or carries a part no file names. A multipart answer of that kind is not
the route's answer, and the caller takes it as such.

```mermaid
flowchart TD
  S["sender: a file in memory, or a file on its disk"] --> J["JSON body: in-memory files inline"]
  S --> M["multipart body: files on disk as parts, read from disk as sent"]
  J --> R["receiving end: inline files in memory"]
  M --> D["receiving end: each part written to its disk as it arrives"]
  R --> H["handed on to the provider, the receiving side or the caller of a fetch"]
  D --> H
```

- **The sender chooses the form, file by file.** The libraries send a file held in memory inline and a file
  kept on disk as a part, read from the disk while it is sent; a body with no file on disk goes as JSON. A
  file in memory is meant to be small; a large one is kept on disk, so neither side holds it whole. For the
  fetch of a message's files the sender is the provider, which answers the files its platform gave it as it
  holds them.
- **The receiving end never holds a part whole.** It writes each part to its own disk as it arrives and hands
  the file on as a file kept there (`contract.md`, "Files"). For a fetch's answer the receiving end is the
  caller, and the provider client writes each part to the caller's spool.
- **The other answers stay JSON.** The answer of a hand-over and of a gathering's patch names each file without
  its bytes, since the provider that sent them holds them.

### Error codes

Every non-2xx answer is the error shape of `conventions.md`: `code` and `error`, an English sentence saying
what went wrong. A code means what that document's table says it means; the protocol answers these, beside
its refusals:

| Status | `code` | When |
|---|---|---|
| 400 | `bad-request` | the body is not JSON, or the body or the query is not the shape the route takes; the sentence names what is wrong |
| 401 | `unauthorized` | the token is missing or wrong |
| 404 | `no-route` | no route answers this method and path, a path key that is not a number among them |
| 404 | `not-found` | the route is right, but nothing stands at the key the path or the body names (a room the provider knows nothing of, a contact a start names that it does not know, a profile picture it has not kept, a message the receiving side does not hold) |
| 409 | `conflict` | the receiving side holds the member, and its state does not allow the change |
| 500 | `failed` | the service failed while answering; the sentence is the failure |
| 503 | `not-ready` | the service is up but cannot answer yet (a provider whose platform connection is not open yet); `Retry-After` says when to ask again |

Both libraries carry every code `conventions.md` lists, so a receiving side may answer any of them, and so may
a route a service serves of its own beside the protocol's. bmo-chat's error shape answers as an HTTP response
with its code's status, `Retry-After` included where the code is `not-ready`, so such a route returns it as it
is.

### Refusals

A refusal of a send or of a file fetch is answered in the error shape. Its `code` is the refusal's kind as
`contract.md` lists it, and `error` is the refusal's English sentence as the provider rendered it, which
carries the refusal's own fields (the capability, the speaker, each missed picture with its reason). No other
key crosses.

| Status | `code` | When |
|---|---|---|
| 403 | `speaker-not-allowed` | the send names a speaker, and the provider speaks as the room's own account alone |
| 404 | `unavailable` | the platform would not give the files a fetch asked for; the sentence says why |
| 410 | `gone` | the message the call is about is one the platform no longer has, or will never let change again, so the caller lets go of it instead of asking again |
| 422 | `unsupported-capability` | the provider does not declare the capability the send or the call needs |
| 422 | `no-picture-sent` | none of the pictures of a send went |
| 422 | `speaker-unnumbered` | the provider has no number in the room for the speaker the send names |
| 413 | `too-large` | a file of the send is larger than the provider carries; the sentence says why |
| 422 | `read-only` | the room is read and takes no words in the voice the send names; the sentence says why |
| 422 | `account-required` | the call is for a person and names no account of theirs; the sentence says which call |
| 422 | `account-unavailable` | the account the call is for cannot be spoken in now; the sentence says why |
| 422 | `unchangeable` | the message is not one the provider changes in the voice the call names; the sentence says why |
| 422 | `platform` | the platform refused, for the provider's own English reason |
| 503 | `not-ready` | the provider is not ready yet: the same code and status as the error above |

### Retrying

A caller offers a request again only when the connection was refused, meaning nothing listened and the request
cannot have been received. It keeps offering within a patience window, which covers the time a service takes
to restart for a deployment. Two minutes, offered every two seconds, is the default. The window and the
interval can be set by the caller, so a test never waits on the real clock. A request that reached a listener
is never offered again by the libraries, whatever it was answered, so a send is never made twice; a caller
answered `not-ready` decides itself whether to ask again after `Retry-After`.

## Provider routes

| Method | Path | Answer |
|---|---|---|
| `GET` | `/declaration` | 200, the provider's declaration |
| `GET` | `/health` | 200, whether the provider is ready |
| `POST` | `/sends` | 201, what the send came to |
| `POST` | `/accounts-changed` | 201, no body: the word was taken |
| `GET` | `/rooms` | 200, a page of the rooms the provider's account is in |
| `POST` | `/rooms` | 201, the room a conversation started came to |
| `GET` | `/contacts` | 200, a page of the contacts of the provider's account |
| `GET` | `/people` | 200, the people the platform offers under a name |
| `GET` | `/attached-person` | 200, the person number of the account a person's messenger account attaches as |
| `GET` | `/rooms/{roomId}` | 200, what the provider knows of a room |
| `GET` | `/rooms/{roomId}/members` | 200, the members of a room |
| `GET` | `/people/{personId}/private-room` | 200, the room to reach a person in privately |
| `GET` | `/rooms/{roomId}/messages/{messageId}/files` | 200, a page of the files a message carried |
| `POST` | `/dialect/readings` | 200, the dialect's reading of markdown |
| `POST` | `/dialect/checks` | 200, the dialect's check of markup |
| `GET` | `/avatars` | 200, a page of the profile pictures kept |
| `GET` | `/rooms/{roomId}/avatar` | 200, a room's kept picture as its bytes |
| `GET` | `/people/{personId}/avatar` | 200, a person's kept picture as its bytes |

The declaration, health, dialect and avatar routes answer whatever state the provider is in. The others
(sends, the word that accounts changed, the rooms, a start, the contacts, a search for people, a room, a room's members, a person's private room and a message's files) answer 503 `not-ready`
while the provider's health is not ready, without asking the provider.

### `GET /declaration`

The provider's self-declaration (`contract.md`, "The provider's declaration"). The answer:

| Field | Type |
|---|---|
| `key` | string |
| `label` | string |
| `configured` | string or null: null when the provider can run, else why not |
| `modes` | list of read modes: `voice`, `reach`, `standing`, `reason` (string or null), `canReplyTo` (boolean) |
| `can` | list of capabilities |
| `dialect` | `name` (string), `limits` (`text`, `caption`, `albumPhotos`, `fileBytes`, each a number or null), `writing` (string), `foldable` (boolean) |
| `shows` | string or null |
| `numbering` | `rooms`, `people`, `messages`, each a number space; `ranges`: `rooms` and `people`, each a range (`first`, `last`, numbers, both included) or null |
| `speakers` | boolean |

A mode's standing can change while the provider runs, so a caller asks again instead of keeping an old
answer.

### `GET /health`

Whether the provider is ready. The answer is `ready` (boolean), `reason` (string or null: why not, where it is
not ready) and `version` (string: the provider service's own version, in semver).

### `POST /sends`

One send. The body is a send as `contract.md` states it:

| Field | Type |
|---|---|
| `kind` | the send's kind: `text`, `photo`, `album`, `document`, `audio`, `voice`, `sticker`, `reaction`, `pin`, `typing`, `edit` or `delete` |
| `roomId` | number: the room the send goes into |
| `fields` | object: the kind's own fields, as `contract.md` lists them |
| `mode` | optional voice to speak with |
| `speaker` | optional string: who speaks, where it is not the one the room is answered by |
| `tag` | optional string returned on the platform's echo of the send |
| `prefix` | optional string put before the words in the `human-avatar` voice |
| `replyToMessageId` | optional number: the message the send answers |
| `accountId` | optional number: the account the send goes out in (`contract.md`, "The account a call is for") |
| `messengerAccount` | optional object: the person's messenger account the send goes out through, `mode` (`own` or `node`) with `handle` or `node` (`contract.md`, "The account a call is for") |

A file's bytes (`bytes` of a document, `audio` of an audio or a voice, `bytes` of an inline album item) are
base64 inline, or a part of a multipart body (see "Files carried as parts").

The answer, for a send the provider performed, is 201 with `messageId` (number or null) and `missed`, the
list of the pictures of an album that did not go, each `address` and `reason`, empty where everything went. A
missed picture's `reason` is an object with `code`, `message` (the English sentence) and, for `platform`,
`detail`.

A send the provider does not perform is answered with a refusal (see Refusals). A send of a kind the provider
does not declare is refused `unsupported-capability` by the base before the provider is asked, and so is a send
in a person's voice (`human-reader`, `human-avatar`) that names neither `accountId` nor `messengerAccount`,
refused `account-required`. A provider that fails while sending answers 500 `failed`.

### `POST /accounts-changed`

Word that the people's messenger accounts changed: a person set or removed one, or moved the node it is read
through. The receiving side tells it at the moment the change is saved, and the provider reads the accounts list
again and applies it at once. The request has no body, and the answer, 201, has none either. A provider that
fails while taking the word answers 500 `failed`; one that reads no person's account takes it and does nothing.

### `GET /rooms`

The rooms the provider's account is in (`contract.md`, "The rooms of the account"). The query takes `after` (a
room number) and `limit`, each optional, and `accountId` with the person's messenger account the listing goes
through, `messengerMode` with `messengerHandle` or `messengerNode`, as `GET /contacts` takes them: the rooms are
then that account's. The answer is a page whose `items` are rooms in ascending order of
`id`, only those after `after`, each as `GET /rooms/{roomId}` answers it, and at most `limit` of them; `more`
says whether rooms stand past the last one, and the next page is asked with its `id` as `after`. A provider
that does not declare `roomList` is refused `unsupported-capability` by the base before the provider is asked.

Nothing in the page says whether the receiving side holds a room; a receiving side marks that itself
(`contract.md`, "The rooms of the account").

### `POST /rooms`

A conversation started on the platform (`contract.md`, "Starting a conversation"). The body is one of two
shapes, each of which may also name `accountId` (number: the account the start is for, `contract.md`, "The
account a call is for") and `messengerAccount` (object: the person's messenger account the start goes through, as
a send names it), and nothing else:

| Shape | Fields |
|---|---|
| one-to-one | `contactId` (number) |
| group | `title` (string, not blank) and `contactIds` (list of numbers, at least one, each once) |

The answer is 201 with the room as `GET /rooms/{roomId}` answers it: the room started, or the one-to-one the
account already had with the contact. A body of neither shape, and a group with no contact, a contact named
twice or a blank title, is answered 400 `bad-request`; a one-to-one from a provider that does not declare
`startChat`, or a group from one that does not declare `startGroup`, is refused `unsupported-capability` by the
base before the provider is asked. A contact the provider does not know is answered 404 `not-found`, and what
the platform will not do is refused `platform`.

### `GET /contacts`

The contacts of the provider's account (`contract.md`, "The contacts of the account"). The query takes `after`
(a contact number), `limit`, `accountId` (the account the listing is for, `contract.md`, "The account a call
is for") and the person's messenger account the listing goes through, as `messengerMode` (`own` or `node`) with
`messengerHandle` or `messengerNode`, each optional; a handle or a node named without a mode is a bad request. The answer is a page whose `items` are contacts in ascending order of `id`, only those
after `after`, and at most `limit` of them, each:

| Field | Type |
|---|---|
| `id` | number: the contact, in the provider's `people` space |
| `name` | string: what the account calls the contact |
| `kind` | `person` or `bot` |
| `roomId` | number or null: the one-to-one the account already has with the contact |

`more` says whether contacts stand past the last one, and the next page is asked with its `id` as `after`. A
provider that does not declare `contactList` is refused `unsupported-capability` by the base before the provider
is asked.

### `GET /people`

The people the platform offers under a name (`contract.md`, "Finding people by name"). The query takes `name`
(string, not blank: the name searched for), and optionally `accountId` and the person's messenger account, as
`GET /contacts` takes them. The answer is a page whose `items` are contacts, in the shape `GET /contacts` answers
them, all of them at once, so `more` is false; an empty page found nobody. A blank name is answered 400
`bad-request`, and a provider that does not declare `findPeople` is refused `unsupported-capability` by the base
before the provider is asked.

### `GET /attached-person`

The person number of the account a call handing a person's messenger account attaches as (`contract.md`, "The
account a call is for"). The query names the messenger account as a listing of contacts does, `messengerMode`
(`own` or `node`, required) with `messengerHandle` or `messengerNode`, and optionally `accountId`, the account the
call is for. The answer is 200 with `personId`, a number of the provider's `people` space: the sender number the
attached account's own lines carry, or null where the provider cannot tell. A query with no `messengerMode` is a bad
request, and a provider that attaches no person's account is refused `platform` by the base before the provider is
asked. A receiving side reads a provider that serves no such route, answered `no-route`, as answering null.

### `GET /rooms/{roomId}`

What the provider knows of a room (`contract.md`, "A room as a provider knows it"). The answer:

| Field | Type |
|---|---|
| `id` | number: the room |
| `owns` | boolean: whether the room is one of this provider's |
| `identity` | number or null: the sender number the account's own words carry in the room |
| `privateTo` | number or null: the one person in a one-to-one with the account |
| `title` | string or null: what the platform calls the room |
| `modes` | array of `ChatVoice`, or null: the voices the room is read by and may be sent in; null where the provider does not say, standing for every mode the declaration lists, and read as null where a provider leaves it out |

A room the provider knows nothing of is answered 404 `not-found`.

### `GET /rooms/{roomId}/members`

The people in a room (`contract.md`, "The members of a room"). The answer is `members`, the whole list, each:

| Field | Type |
|---|---|
| `person` | number or null: the person in the provider's `people` space, the sender number the room's messages carry; null where the provider has given the person none |
| `name` | string: what the room calls the person |
| `statusMessage` | string or null: the person's status line |

A provider that does not declare `memberList` is refused `unsupported-capability` by the base before the provider
is asked. A room whose members the provider does not hold is answered 404 `not-found` with the provider's own
reason.

### `GET /people/{personId}/private-room`

The room to speak into to reach a person unprompted, `personId` being a number of the provider's `people` space:
their one-to-one with the account. The answer is `roomId`: number or null, null where the provider has or can
open none.

### `GET /rooms/{roomId}/messages/{messageId}/files`

The pictures and files a message carried, fetched again from the platform. Gated by the `fetchMedia`
capability. The query takes `sentAt` (number, epoch milliseconds), optional, for a platform that finds an old
message by its time. The answer is a page whose `items` are message files, each `id`, `name`, `mime`, `bytes`
(base64 inline, or a part of a multipart answer; see "Files carried as parts") and optionally `kind`, in the
order the message carried them; `more` is always false, since a message's files come in one page. A provider
that fetched a file without its bytes is answered 500 `failed`.

Files the platform would not give are answered 404 `unavailable`, and a fetch the provider refuses is
answered with its refusal (see Refusals). A provider that does not declare `fetchMedia` is refused
`unsupported-capability` by the base before the provider is asked.

### `POST /dialect/readings`

The provider's dialect reading markdown. The body is `text` (the markdown). The answer:

| Field | Type |
|---|---|
| `markup` | string: what would go out |
| `plain` | string: the same words with the marks stripped |
| `formatted` | boolean |
| `parts` | list of strings: the markdown divided into pieces that each fit one message |
| `fold` | string or null: the folded markup, or null where the dialect does not fold or there is nothing worth folding |

### `POST /dialect/checks`

The provider's dialect checking markup it built. The body is `markup`. The answer is `fault` (string or null:
null when the markup is sound, else the reason) and `visible` (string: what a reader sees of it).

### `GET /avatars`

The profile pictures the provider keeps (`contract.md`, "Profile pictures"). The query takes `after` (a time)
and `limit`, each optional. The answer is a page whose `items` are the pictures, each `kind` (`room` or
`person`), `id` (number) and `takenAt` (number: when the picture was taken), oldest taken first and only those
taken after `after`; `more` says whether pictures stand past the last one, and the next page is asked with its
`takenAt` as `after`. A page never ends between two pictures taken at the same moment, so it holds more than
`limit` items where `limit` would part them. A provider that does not declare `avatars` answers an empty page.

### `GET /rooms/{roomId}/avatar`, `GET /people/{personId}/avatar`

The picture the provider keeps for a room or a person by its number. The answer is the picture's bytes, with
its type as `Content-Type`. Where none is kept, or the provider does not declare `avatars`, the answer is 404
`not-found`.

## Receiving-side routes

| Method | Path | Answer |
|---|---|---|
| `GET` | `/rooms` | 200, a page of the provider's rooms whose past it may read back |
| `GET` | `/rooms/{roomId}` | 200, one room as the receiving side holds it |
| `GET` | `/accounts` | 200, a page of the person messenger accounts the provider is asked to read |
| `GET` | `/accounts/{accountId}` | 200, one person messenger account it is asked to read, with its rooms; 404 where it asks for nothing of it |
| `PUT` | `/rooms/{roomId}/messages/{messageId}` | 201 or 200, the message handed over, as held |
| `PATCH` | `/rooms/{roomId}/messages/{messageId}` | 200, the message with the files its gathering promised |
| `POST` | `/avatar-changes` | 201, word that kept pictures changed |
| `POST` | `/reaction-changes` | 201, a message's reactions as the platform shows them now |
| `POST` | `/deletions` | 201, messages deleted on the platform |
| `POST` | `/room-moves` | 201, a chat the provider gives another number than the one it may be held under |
| `POST` | `/typing-marks` | 201, a person writing in a room now, or no longer |
| `POST` | `/presence-changes` | 201, whether people are reachable now |

Every receiving-side route can answer 503 `not-ready` where the receiving side cannot take or answer it yet,
and 500 `failed` where it failed while doing so, beside the codes each route names.

A provider holding a second credential reaches these routes through `ReceiverLinks`: every call goes over the
first link and, where the receiving side refuses it 401 or 403, once more over the second, whose answer stands.
Any other answer is the call's. The first such retry of a `ReceiverLinks` is said in the words the provider hands in.

### `GET /rooms`

The rooms of one provider whose past it may read back, each with the oldest message the receiving side holds
of it. The query takes `via` (the key of the provider asking), required, and `after` (a room number) and
`limit`, each optional. The page is the rooms of the provider's own account; the rooms it is asked to read
through a person's account are the `rooms` of `GET /accounts/{accountId}`. The answer is a page whose `items`
are rooms in ascending order of `id`, only those after `after`, each as `GET /rooms/{roomId}` answers it;
`more` says whether rooms stand past the last one.

### `GET /rooms/{roomId}`

One room as the receiving side holds it, asked through the provider's own account. The query takes `via`, the
key of the provider asking, required. The answer:

| Field | Type |
|---|---|
| `id` | number: the room |
| `listened` | boolean: whether the receiving side listens to the room |
| `read` | boolean: whether the receiving side asked for the room to be read through the asking provider's own account; read as false where a receiving side leaves it out |
| `oldestMessageId` | number or null: the oldest message held of the room, null where none is |
| `oldestSentAt` | number or null: when that message was sent, null where none is |

A room the receiving side holds nothing of is answered 404 `not-found`, which a provider reads as a room not
listened to and not asked to be read.

### `GET /accounts`

The person messenger accounts the receiving side asks the asking provider to read (`contract.md`, "The account
a call is for"). The query takes `via`, the key of the provider asking, required, and `after` (an account
number) and `limit`, each optional. The answer is a page whose `items` are accounts in ascending order of
`accountId`, only those after `after`, each as `GET /accounts/{accountId}` answers it, and at most `limit` of
them; `more` says whether accounts stand past the last one. A receiving side that serves no such route is read
as asking for none.

A provider reads every account the pages list and no other, asking the list again as often as it would learn
a change: a person who sets an account, takes it off or chooses another node is read so from the next list. The
list holds no account of another provider: each provider is told only of the accounts people set on it.

### `GET /accounts/{accountId}`

Whether the receiving side asks the asking provider to read one person's messenger account, and what of it. The
account is the person's number as the receiving side knows it, the same number a hand-over names when it is read
through that account; the query takes `via`, the key of the provider asking, required. The answer:

| Field | Type |
|---|---|
| `accountId` | number: the person's account, as the receiving side knows it, and the number a hand-over read through that account names |
| `mode` | string: `own` or `node`, the way the person set their account on the asking provider |
| `handle` | string or null: where `mode` is `own`, the account as the platform shows it |
| `node` | string or null: where `mode` is `node`, the one node the account is read on, the one the person chose |
| `rooms` | list of `GET /rooms/{roomId}`'s answers, each for that account: the rooms of it the receiving side holds, `read` true where it asks the people's words of the room read through it, in ascending order of room number |

A provider reads a person's chats for no account but one it is asked to read, and hands what it reads through
such an account under its `accountId`: the account's one-to-ones whole, and in every other room the account's
own words, the people's words only where `rooms` lists the room with `read` true. A person who set no account on
the provider, and anyone the receiving side asks nothing of, are answered 404 `not-found`, which the link reads
as null; a receiving side that serves no such route is read the same way, so a provider reads no person's chats
and goes on reading its own account as before.

### `GET /accounts/{accountId}/own-node`

The node a person's own PC stands as, for the asking provider to place a look on for that person's own sign-in
alone, where the person set no account on it. The query takes `via`, as `GET /accounts/{accountId}` does. The
answer is `accountId` and `node`, the one node the receiving side holds as the person's own PC. A provider reads
nothing of the person's chats through it and hands nothing over under it: it places there only what the person's
own page holds for them, such as a token a unit acting for that person asks of it. A person the receiving side
holds no own PC for is answered 404 `not-found`, which the link reads as null; a receiving side that serves no such
route is read the same way, so a provider places nothing.

### `PUT /rooms/{roomId}/messages/{messageId}`

A message handed over: said live, changed, or read back from the room's past. The room and the message are
the path's; the body is the message as `contract.md` states it:

| Field | Type |
|---|---|
| `origin` | `live`, `edit` or `history` |
| `senderId` | number or null |
| `senderName` | string |
| `sentAt` | number |
| `text` | string |
| `replyToMessageId` | number or null |
| `via` | string: the key of the provider that took the message in |
| `album` | number or null |
| `mode` | the voice of the mode that delivered it |
| `context` | object: `roomTitle`, `senderUsername`, `replyToSenderId`, `quotedPassage`, `spokenText`, `metadata` (any JSON), `carriesFile`, `tag`, `place` (`latitude`, `longitude`, `live`, and optionally `title`, `address`), each optional |
| `room` | object: `identity` (number or null), `privateTo` (number or null), each optional |
| `files` | list of message files, each `id`, `name`, `mime`, `bytes` (base64 inline, or a part) and optionally `kind`: the files the message carries, where they are already gathered |
| `gathering` | boolean: the provider is still gathering the message's files and sends them with a `PATCH` |
| `gatherFailure` | optional string or null: why the files gathering promised could not be kept |

The answer is the message as the receiving side holds it after the hand-over, each file named without its
`bytes`: 201 where it did not hold the message before, 200 where it did. A file of the body that carries no
`bytes` is answered 400 `bad-request`.

- A `live` message is one a room said. One the receiving side already holds is not taken again.
- An `edit` replaces the message the receiving side holds: its words and its sender (`senderId`,
  `senderName`) are taken as the hand-over carries them.
- A `history` message is kept where the receiving side does not hold it yet, and wakes nobody and routes
  nothing. One already held is left as it is, and the answer is 200.
- A hand-over whose query carries `accountId` was read through that person's messenger account: the receiving
  side keeps the message, and the room it stands in, as that account's. What it asks such an account to read,
  and what it takes in on its lines, is the receiving side's own (`contract.md`, "The account a call is for").

A message whose files are still on their way says `gathering: true`, carries no `files`, and is followed by a
`PATCH` of the same message.

A message file's `id` is a string, required, the same each time the same file crosses and never shared by two
files of one message (`contract.md`, "Files"). An inline album item of a send is a file item and carries no
`id`.

### `PATCH /rooms/{roomId}/messages/{messageId}`

The files a message's `gathering` promised, or why they could not be kept, as a JSON merge patch of the
message. The body is `files`, a list of message files, and optionally `gatherFailure`, an English sentence
saying why the files could not be kept; each file's bytes are inline or a part, as a hand-over's are. The
answer is the message as the receiving side now holds it, with `gathering` false and each file named without
its `bytes`. A message the receiving side does not hold is answered 404 `not-found`, and one that
promised no files 409 `conflict`.

### `POST /avatar-changes`

Word that kept profile pictures changed: taken for the first time, taken again, or dropped. The body is `via`,
`roomIds` and `personIds`, each a list of numbers whose picture changed. The word is for whatever shows the
pictures, which fetches them again through the provider's avatar routes. The answer is 201 with the word as
taken.

### `POST /reaction-changes`

A message's reactions as the platform shows them now. The body is `via`, `roomId`, `messageId`, `reactions`, a
list of `{personId, emojis}` — `personId` the person's number, or null for the account itself, and `emojis` every
emoji that person has on the message now, empty where they took theirs off — and `whole`, true where the list is
every reaction the message carries. Where the account knows the message by no number the receiving side holds,
`stamp` names it instead, `{senderId, sentAt}`, and `messageId` is not read. The answer is 201 with the change as
taken; a message the receiving side does not hold is answered 404 `not-found`.

### `POST /read-changes`

How many people have read messages of one room, as `contract.md` states a read count. The body is `via`,
`roomId`, and `reads`, a list of `{messageId, readers}` — `readers` the number of people other than the message's
sender who have read it now — each with `stamp`, `{senderId, sentAt}`, naming the message instead where the
account knows it by no number the receiving side holds, `messageId` then not read. The answer is 201 with the
change as taken. A count of a message the receiving side does not hold is passed over, and the change still
answered 201. A provider whose declaration lacks `readCounts` never calls the route: the link drops the change.

### `POST /deletions`

Messages of one room deleted on the platform. The body is `via`, `roomId`, `messageIds`, and `stamps`, a list of
`{senderId, sentAt}` naming the messages the account knows by no number the receiving side holds. The receiving
side marks each message it holds as deleted, keeping its words, and passes over one it does not hold. The answer is
201 with the deletion as taken.

### `POST /room-moves`

A chat the provider gives another number than the one the receiving side may hold it under, as `contract.md`
states ("A room given another number"). The body is `via`, `fromRoomId`, the number it gives no longer,
`toRoomId`, the number it gives the same chat now, and `numbers`, a list of `{first, last, add}`: a message the
provider knew in the old room by a number from `first` to `last` carries that number and `add` together in the
new one, and a number in no span is the same in both. The answer is 201 with the move as taken. The receiving
side may carry it out after it answered; a move told again, or of a room nothing is held of, changes nothing and
is answered the same. A move to the room's own number is answered 400 `bad-request`. The link reads a receiving
side that serves no such route as one that moves no room.

### `POST /typing-marks`

A person writing in a room now, or no longer, as `contract.md` states a typing mark. The body:

| Field | Type |
|---|---|
| `via` | string: the key of the provider telling |
| `roomId` | number: the room |
| `personId` | number: the person, a number of the provider's `people` space |
| `on` | boolean: whether the person is writing |
| `lastsMs` | number or null: how long the mark stands unless told again; null takes the base's six seconds |

The answer is 201 with the mark as taken. A mark about a room the receiving side holds nothing of is passed over
and still answered 201. A provider whose declaration lacks `peopleTyping` never calls the route: the link drops
the mark.

### `POST /presence-changes`

Whether people are reachable now, as `contract.md` states presence. The body is `via`; `people`, a list of
`{personId, state, lastSeenAt}`, `state` one of `online`, `away` or `offline` and `lastSeenAt` a moment or null;
and `whole`, true where the list is every person the provider tells presence of, so a person not listed is
unknown. The answer is 201 with the change as taken. A person the receiving side holds in no room is passed
over, and the change still answered 201. A provider whose declaration lacks `presence` never calls the route:
the link drops the change.

A receiving side that shows neither typing nor presence serves both routes all the same, and one that keeps no
read counts serves `POST /read-changes` all the same: bmo-chat-client's default takes each and passes it over.

## The harness plugin

The protocol's harness plugin is `bmo-chat`: an MCP server and a skill, both in bmo-chat-plugin, which also
builds the `bmo-chat` command.

`bmo-chat mcp --provider <url>` starts the MCP server on standard input and output, driving the provider whose
routes stand at `<url>` through bmo-chat-client. The provider's token is given as `--token`, or in the
`BMO_CHAT_TOKEN` environment variable where the flag is left out. Each tool is one provider route, called
through the client:

| Tool | Route | Input |
|---|---|---|
| `chat_declaration` | `GET /declaration` | none |
| `chat_health` | `GET /health` | none |
| `chat_rooms` | `GET /rooms` | optional `after` and `limit` |
| `chat_start` | `POST /rooms` | `body`: a start |
| `chat_contacts` | `GET /contacts` | optional `after`, `limit` and `accountId` |
| `chat_room` | `GET /rooms/{roomId}` | `roomId` |
| `chat_members` | `GET /rooms/{roomId}/members` | `roomId` |
| `chat_private_room` | `GET /people/{personId}/private-room` | `personId` |
| `chat_message_files` | `GET /rooms/{roomId}/messages/{messageId}/files` | `roomId`, `messageId`, optional `sentAt` |
| `chat_dialect_reading` | `POST /dialect/readings` | `body`: `text` |
| `chat_dialect_check` | `POST /dialect/checks` | `body`: `markup` |
| `chat_avatars` | `GET /avatars` | optional `after` and `limit` |

No tool sends. `POST /sends` has no tool, so words reach a room only through the receiving side, never from a
harness past it.

A tool answers with the route's answer as JSON, both as its structured content and as its text. A tool's answer
is JSON alone, so `chat_message_files` answers every file's bytes inline, read from where the provider client
kept a file that came as a part. A route answered with an error, or a provider that could not be reached, is a
tool error whose text is the error shape the provider answered with, `status` beside it, or the sentence saying
why nothing answered; a file kept on disk that could not be read is a tool error whose text is the sentence
saying why. The server offers
each request once, so a provider nothing listens at is answered at once with that sentence, and the harness
asks again when it chooses. The server sends no notifications: the provider routes publish no events.

The `bmo-chat` skill tells a harness building or testing a chat provider when and how to use the server:
read the declaration first, then read the provider's rooms and check its dialect, all with no receiving side
running.

## Not in the protocol

| What | Where it belongs |
|---|---|
| a notice that a process beside the receiving side filed an answer in a room | the receiving side's own API for processes beside it; no provider calls it |
| per-platform send routes | `POST /sends`: the kind, not the path, carries the difference |
| speaking as the account's owner from a console, as text or as files | the receiving side and the console: it is their seam, not a provider's |
| news of anything but what a room said, and the event streams screens read | the receiving side and the services that publish them |
