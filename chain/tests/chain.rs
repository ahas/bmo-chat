//! The client against a stand-in chain: a kind declared under the unit's name, a resolution read in its three
//! answers, and a write carrying the caller's key and the declaring unit.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, put};
use bmo_chain::{
  Chain, OldTokenLines, Refused, Resolution, Subject, Unchecked, Verdict, call_shape, flag, identity_key,
  opens_to_anyone, path_of, read_designed, refuses_key, units_of,
};
use serde_json::{Value, json};
use tokio::net::TcpSocket;

// What the stand-in heard: each call's path, its Owner-Key and Declared-By headers, and its body.
type Heard = Arc<Mutex<Vec<(String, Option<String>, Option<String>, Value)>>>;

fn header(headers: &HeaderMap, name: &str) -> Option<String> {
  headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned)
}

async fn stand() -> (Chain, Heard) {
  let heard: Heard = Arc::default();
  let app = axum::Router::new()
    .route(
      "/chain/kinds/{key}",
      put(
        |State(heard): State<Heard>, Path(key): Path<String>, Json(body): Json<Value>| async move {
          heard.lock().unwrap().push((format!("kind {key}"), None, None, body));
          StatusCode::OK
        },
      ),
    )
    .route(
      "/chain/kinds/{key}/resolve",
      get(|Path(key): Path<String>, Query(query): Query<Vec<(String, String)>>| async move {
        match key.as_str() {
          "unknown" => (StatusCode::NOT_FOUND, Json(json!({ "code": "no-such-kind" }))),
          _ if query.iter().any(|(_, value)| value == "404") => {
            (StatusCode::NOT_FOUND, Json(json!({ "code": "not-found" })))
          }
          _ => (
            StatusCode::OK,
            Json(json!({
              "value": true,
              "layers": [{ "link": "platform" }, { "link": "unit:3" }, { "link": "unit:7" }],
              "path": ["platform", { "link": "unit:3" }, "person:9"],
            })),
          ),
        }
      }),
    )
    .route(
      "/chain/kinds/{key}/links/{link}/value",
      put(
        |State(heard): State<Heard>,
         Path((key, link)): Path<(String, String)>,
         headers: HeaderMap,
         Json(body): Json<Value>| async move {
          heard.lock().unwrap().push((
            format!("value {key} {link}"),
            header(&headers, "Owner-Key"),
            header(&headers, "Declared-By"),
            body,
          ));
          (StatusCode::FORBIDDEN, Json(json!({ "code": "not-a-writer" })))
        },
      ),
    )
    .with_state(heard.clone());
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await });

  (Chain::new(&address, "token", "unit-a", Duration::from_secs(5)), heard)
}

#[tokio::test]
async fn a_kind_is_declared_under_the_unit_s_name() {
  let (chain, heard) = stand().await;

  chain.declare(&[json!({ "key": "app.x.offered", "shape": "flag" })]).await.unwrap();

  let heard = heard.lock().unwrap();

  assert_eq!(heard[0].0, "kind app.x.offered");
  assert_eq!(heard[0].3, json!({ "key": "app.x.offered", "shape": "flag", "declaredBy": "unit-a" }));
}

#[tokio::test]
async fn a_resolution_reads_as_resolved_undeclared_or_nothing() {
  let (chain, _) = stand().await;

  let Resolution::Resolved(answer) = chain.resolve("app.x.offered", Subject::Person(9)).await.unwrap()
  else {
    panic!("a resolved kind");
  };

  assert!(flag(Some(&answer), false));
  assert_eq!(units_of(&answer), [3, 7]);
  assert_eq!(path_of(&answer), ["platform", "unit:3", "person:9"]);
  assert_eq!(chain.resolve("unknown", Subject::Unit(3)).await.unwrap(), Resolution::Undeclared);
  assert_eq!(chain.resolve("app.x.offered", Subject::Person(404)).await.unwrap(), Resolution::Nothing);
  assert!(!flag(None, false), "the unit's fallback stands where the chain says nothing");
}

#[tokio::test]
async fn a_write_carries_the_caller_s_key_and_the_declaring_unit_and_answers_the_refusal_whole() {
  let (chain, heard) = stand().await;

  let answered = chain.write_value("app.x.offered", "unit:3", 9, json!(false)).await.unwrap();

  assert!(!answered.ok());
  assert_eq!((answered.status, &answered.body["code"]), (403, &json!("not-a-writer")));

  let heard = heard.lock().unwrap();

  assert_eq!(
    (&heard[0].0, heard[0].1.as_deref(), heard[0].2.as_deref(), &heard[0].3),
    (
      &"value app.x.offered unit:3".to_owned(),
      Some("9"),
      Some("unit-a"),
      &json!({ "value": false })
    )
  );
}

#[tokio::test]
async fn a_chain_naming_no_service_says_so() {
  assert!(!Chain::new("", "", "unit-a", Duration::from_secs(1)).named());
}

/// A road handed at the build carries every ask: the same client pointed at a loopback address
/// reaches the stand-in on the Unix socket the road names when one answers there, and on the
/// address when no road is handed (`docs/chain.md`, "What it leaves to the unit").
#[tokio::test]
async fn a_handed_road_carries_the_asks_and_the_address_carries_them_otherwise() {
  use tokio::net::{TcpListener, UnixListener};

  let answered_by = |who: &'static str| {
    axum::Router::new().route("/chain/road", get(move || async move { Json(json!({ "answered": who })) }))
  };

  let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let on_address = tokio::spawn(async move { axum::serve(listener, answered_by("address")).await });

  let socket = std::env::temp_dir().join(format!("bmo-chat-chain-road-{}", std::process::id()));
  let _ = std::fs::remove_file(&socket);
  let held = UnixListener::bind(&socket).unwrap();
  let on_socket = tokio::spawn(async move { axum::serve(held, answered_by("socket")).await });

  let road = socket.clone();
  let asked = Chain::new(&address, "t", "unit-a", Duration::from_secs(1))
    .with_road(move |builder, _| builder.unix_socket(road))
    .read("/chain/road", None)
    .await
    .unwrap();
  assert_eq!(asked.body["answered"], json!("socket"), "the handed road carried the ask");

  let plain = Chain::new(&address, "t", "unit-a", Duration::from_secs(1))
    .read("/chain/road", None)
    .await
    .unwrap();
  assert_eq!(plain.body["answered"], json!("address"), "with no road the address carries the ask");

  on_address.abort();
  on_socket.abort();
  let _ = std::fs::remove_file(&socket);
}

// What the stand-in account service heard of the callers' routes: each call's path, its Caller-Key header and its body.
type Callers = Arc<Mutex<Vec<(String, Option<String>, Value)>>>;

async fn account_service(declare: Vec<StatusCode>) -> (Chain, Callers) {
  let heard: Callers = Arc::default();
  let declares = Arc::new(Mutex::new(declare.into_iter()));
  let app = axum::Router::new()
    .route(
      "/callers/check",
      axum::routing::post(|State((heard, _)): State<(Callers, _)>, Json(body): Json<Value>| async move {
        heard.lock().unwrap().push(("check".into(), None, body.clone()));
        let known = body["key"] == "sk-bmo-known";
        Json(json!({ "caller": known.then_some("unit-b"), "holds": known && body["object"] == "unit-a/thing:1" }))
      }),
    )
    .route(
      "/relations/designed",
      put(|State((heard, declares)): State<(Callers, Arc<Mutex<std::vec::IntoIter<StatusCode>>>)>, headers: HeaderMap, Json(body): Json<Value>| async move {
        heard.lock().unwrap().push(("designed".into(), header(&headers, "Caller-Key"), body));
        declares.lock().unwrap().next().unwrap_or(StatusCode::OK)
      }),
    )
    .with_state((heard.clone(), declares));
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await });

  (Chain::new(&address, "token", "unit-a", Duration::from_secs(5)), heard)
}

#[tokio::test]
async fn a_caller_is_checked_by_its_key_alone_or_acting_for_a_person() {
  let (chain, heard) = account_service(vec![]).await;

  let held = chain.check_caller("sk-bmo-known", "viewer", "unit-a/thing:1", None).await.unwrap();
  assert_eq!(
    held,
    Verdict {
      caller: Some("unit-b".into()),
      holds: true
    }
  );
  let acting = chain
    .check_caller("sk-bmo-known", "viewer", "unit-a/thing:2", Some("user:5"))
    .await
    .unwrap();
  assert_eq!(
    acting,
    Verdict {
      caller: Some("unit-b".into()),
      holds: false
    }
  );
  let unknown = chain.check_caller("sk-bmo-other", "viewer", "unit-a/thing:1", None).await.unwrap();
  assert_eq!(
    unknown,
    Verdict {
      caller: None,
      holds: false
    }
  );

  let heard = heard.lock().unwrap();
  assert_eq!(
    heard[0].2,
    json!({ "key": "sk-bmo-known", "relation": "viewer", "object": "unit-a/thing:1" })
  );
  assert_eq!(heard[1].2["for"], "user:5", "the person the call acts for is sent as `for`");
}

/// An address that refuses connections until the test process ends: bound, never listened on, never closed.
fn closed_address() -> SocketAddr {
  let socket = TcpSocket::new_v4().unwrap();
  socket.bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
  let address = socket.local_addr().unwrap();
  std::mem::forget(socket);
  address
}

#[tokio::test]
async fn a_call_that_did_not_reach_the_service_says_its_cause() {
  let address = closed_address();
  let cause = std::net::TcpStream::connect(address).unwrap_err().to_string();
  let chain = Chain::new(&format!("http://{address}"), "token", "unit-a", Duration::from_secs(5));

  let why = chain.check_caller("sk-bmo-known", "viewer", "unit-a/thing:1", None).await.unwrap_err();

  assert!(why.contains(&cause), "{why}");
}

#[tokio::test]
async fn relations_are_declared_under_the_unit_s_key_and_asked_again_while_the_service_fails() {
  let (chain, heard) = account_service(vec![StatusCode::BAD_GATEWAY, StatusCode::OK]).await;
  let lines = read_designed(
    "[[relation]]\nsubject = \"public:anyone\"\nrelation = \"viewer\"\nobject = \"unit-a/health:root\"\nwhy = \"the deployment waits on it\"\n",
  )
  .unwrap();

  chain.declare_when_answered("sk-bmo-a", &lines, Duration::from_millis(1)).await.unwrap();

  let heard = heard.lock().unwrap();
  assert_eq!(heard.len(), 2, "a failing service is asked again");
  assert_eq!(heard[1].1.as_deref(), Some("sk-bmo-a"));
  assert_eq!(heard[1].2["relations"][0]["object"], "unit-a/health:root");
}

#[tokio::test]
async fn a_refused_declaration_is_not_asked_again() {
  let (chain, heard) = account_service(vec![StatusCode::BAD_REQUEST]).await;
  let lines = read_designed(
    "[[relation]]\nsubject = \"user:*\"\nrelation = \"viewer\"\nobject = \"other/x:1\"\nwhy = \"w\"\n",
  )
  .unwrap();

  let refused = chain
    .declare_when_answered("sk-bmo-a", &lines, Duration::from_millis(1))
    .await
    .unwrap_err();

  assert!(matches!(refused, Refused::Answered { status: 400, .. }));
  assert_eq!(heard.lock().unwrap().len(), 1);
}

#[test]
fn a_relations_file_reads_each_line_and_refuses_a_field_it_does_not_know() {
  let lines = read_designed(
    "[[relation]]\nsubject = \"service:a\"\nrelation = \"editor\"\nobject = \"unit-a/node:*\"\nwhy = \"w\"\n",
  )
  .unwrap();
  assert_eq!(lines.len(), 1);
  assert!(
    read_designed(
      "[[relation]]\nsubject = \"a\"\nrelation = \"b\"\nobject = \"c/d:e\"\nwhy = \"w\"\nextra = 1\n"
    )
    .is_err()
  );
  assert!(read_designed("[[relation]]\nsubject = \"a\"\n").is_err());
  assert_eq!(read_designed("").unwrap(), vec![]);
}

#[test]
fn a_public_line_opens_what_it_gives_and_what_that_implies_for_the_object_or_its_kind() {
  let lines = read_designed(
    "[[relation]]\nsubject = \"public:anyone\"\nrelation = \"editor\"\nobject = \"unit-a/page:*\"\nwhy = \"w\"\n\n[[relation]]\nsubject = \"service:b\"\nrelation = \"viewer\"\nobject = \"unit-a/health:root\"\nwhy = \"w\"\n",
  )
  .unwrap();
  assert!(opens_to_anyone(&lines, "viewer", "unit-a/page:7"));
  assert!(opens_to_anyone(&lines, "editor", "unit-a/page:7"));
  assert!(!opens_to_anyone(&lines, "owner", "unit-a/page:7"));
  assert!(!opens_to_anyone(&lines, "viewer", "unit-a/other:7"));
  assert!(
    !opens_to_anyone(&lines, "viewer", "unit-a/health:root"),
    "a service's line opens nothing to anyone"
  );
}

#[test]
fn a_key_is_read_from_the_data_root_and_an_empty_or_missing_one_is_refused() {
  let root = std::env::temp_dir().join(format!("chain-identity-{}", std::process::id()));
  std::fs::create_dir_all(root.join("env/identity")).unwrap();
  std::fs::write(root.join("env/identity/unit-a.token"), "sk-bmo-a\n").unwrap();
  std::fs::write(root.join("env/identity/unit-b.token"), "\n").unwrap();

  assert_eq!(identity_key(&root, "unit-a").unwrap(), "sk-bmo-a");
  assert!(identity_key(&root, "unit-b").is_err());
  assert!(identity_key(&root, "unit-c").is_err());

  std::fs::remove_dir_all(&root).unwrap();
}

// What the stand-in heard of each call: its path, its Authorization and its Caller-Key.
type Credentials = Vec<(String, Option<String>, Option<String>)>;

#[tokio::test]
async fn a_keyed_chain_names_its_unit_on_every_ask_beside_the_token() {
  let heard = Arc::<Mutex<Credentials>>::default();
  let seen = heard.clone();
  let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
    let seen = seen.clone();

    async move {
      let headers = request.headers();

      seen.lock().unwrap().push((
        request.uri().path().to_owned(),
        header(headers, "authorization"),
        header(headers, "caller-key"),
      ));

      Json(json!({ "caller": "a-unit", "holds": true, "value": true }))
    }
  });
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await });

  let chain = Chain::new(&address, "the-token", "a-unit", Duration::from_secs(5));
  let keyed = chain.clone().keyed("the-key".to_owned());

  keyed.declare(&[json!({ "key": "a.kind" })]).await.unwrap();
  keyed.read("/units/1", Some(3)).await.unwrap();
  keyed.check_caller("another", "viewer", "a/b:c", None).await.unwrap();
  let _ = keyed.resolve("a.kind", Subject::Person(3)).await;
  chain.read("/units/1", None).await.unwrap();
  chain.keyed(String::new()).read("/units/1", None).await.unwrap();

  let heard = heard.lock().unwrap().clone();

  assert_eq!(heard.len(), 6, "{heard:?}");
  assert!(heard.iter().all(|call| call.1.as_deref() == Some("Bearer the-token")), "{heard:?}");
  assert!(heard[..4].iter().all(|call| call.2.as_deref() == Some("the-key")), "{heard:?}");
  assert!(heard[4..].iter().all(|call| call.2.is_none()), "{heard:?}");
}

// An account service that answers a keyed caller check with `status`, and a bare one by holding.
async fn refusing_keys(status: StatusCode) -> (Chain, Arc<Mutex<Vec<Option<String>>>>) {
  let heard: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
  let app = axum::Router::new()
    .route(
      "/callers/check",
      axum::routing::post(
        move |State(heard): State<Arc<Mutex<Vec<Option<String>>>>>, headers: HeaderMap| async move {
          let key = header(&headers, "Caller-Key");
          let answered = if key.is_some() { status } else { StatusCode::OK };

          heard.lock().unwrap().push(key);

          (answered, Json(json!({ "caller": "unit-b", "holds": true })))
        },
      ),
    )
    .with_state(heard.clone());
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await });

  (
    Chain::new(&address, "token", "unit-a", Duration::from_secs(5)).keyed("own".to_owned()),
    heard,
  )
}

#[tokio::test]
async fn a_caller_check_is_asked_again_without_the_key_only_where_the_key_is_refused() {
  for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN] {
    let (chain, heard) = refusing_keys(status).await;
    let mut told = false;
    let verdict = chain
      .check_caller_retried("caller", "viewer", "unit-a/thing:1", None, || told = true)
      .await
      .unwrap();

    assert!(verdict.holds && told, "{status}");
    assert_eq!(*heard.lock().unwrap(), [Some("own".to_owned()), None], "{status}");
  }

  for status in [
    StatusCode::NOT_FOUND,
    StatusCode::INTERNAL_SERVER_ERROR,
    StatusCode::SERVICE_UNAVAILABLE,
  ] {
    let (chain, heard) = refusing_keys(status).await;
    let asked = chain.check_caller_retried("caller", "viewer", "unit-a/thing:1", None, || {}).await;

    assert!(asked.is_err(), "{status} allows nothing");
    assert_eq!(heard.lock().unwrap().len(), 1, "{status} is not asked again");
  }

  let unreached = Chain::new("http://127.0.0.1:1", "token", "unit-a", Duration::from_secs(1))
    .keyed("own".to_owned())
    .check_caller_retried("caller", "viewer", "unit-a/thing:1", None, || panic!("no retry"))
    .await;

  assert!(unreached.is_err());
}

// A stand-in answering the caller check with each status in turn, the last one for good, and counting the asks.
async fn checking(statuses: &'static [u16]) -> (Chain, Arc<Mutex<usize>>) {
  let asked: Arc<Mutex<usize>> = Arc::default();
  let counted = asked.clone();
  let app = axum::Router::new().route(
    "/callers/check",
    axum::routing::post(move || {
      let counted = counted.clone();

      async move {
        let mut asks = counted.lock().unwrap();
        let status = statuses[(*asks).min(statuses.len() - 1)];

        *asks += 1;
        (
          StatusCode::from_u16(status).unwrap(),
          Json(json!({ "caller": "agent-a", "holds": true })),
        )
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await });

  (Chain::new(&address, "token", "unit-a", Duration::from_secs(5)), asked)
}

#[tokio::test]
async fn a_caller_check_is_asked_again_while_the_service_fails_and_at_no_other_answer() {
  let quickly = |chain: Chain| chain.asking_again(Duration::from_millis(1), Duration::from_secs(5));
  let (chain, asked) = checking(&[503, 503, 200]).await;
  let verdict = quickly(chain).check_caller_when_answered("key", "viewer", "a/b:*", None).await.unwrap();

  assert!(verdict.holds);
  assert_eq!(*asked.lock().unwrap(), 3);

  let (chain, asked) = checking(&[401, 200]).await;
  let refused = quickly(chain).check_caller_when_answered("key", "viewer", "a/b:*", None).await;

  assert!(matches!(refused, Err(Unchecked::Refused(_))), "{refused:?}");
  assert_eq!(*asked.lock().unwrap(), 1);

  let (chain, asked) = checking(&[503]).await;
  let chain = chain.asking_again(Duration::from_millis(1), Duration::from_millis(100));
  let failed = chain.check_caller_when_answered("key", "viewer", "a/b:*", None).await;

  assert!(matches!(failed, Err(Unchecked::Unanswered(_))), "{failed:?}");
  assert!(*asked.lock().unwrap() > 1);
}

#[test]
fn a_call_made_again_is_named_once_by_its_shape_alone() {
  assert!(refuses_key(401, true) && refuses_key(403, false));
  assert!(!refuses_key(403, true) && !refuses_key(404, false));

  let shape = call_shape("GET", "/rooms/-100/messages/21?token=secret");

  assert_eq!(shape, "GET /rooms/*/messages/*");
  assert_eq!(
    call_shape("PUT", "/users/Tester/avatar-changes/abcdefghijklmnopqrstuvwxy"),
    "PUT /users/*/avatar-changes/*"
  );

  let lines = OldTokenLines::new();

  assert_eq!(
    lines.line("http://peer", &shape, 403).as_deref(),
    Some("http://peer refused the key with 403 for GET /rooms/*/messages/*, retried under the old token")
  );
  assert_eq!(lines.line("http://peer", &shape, 403), None);
  assert!(lines.line("http://peer", "POST /rooms", 403).is_some());
}
