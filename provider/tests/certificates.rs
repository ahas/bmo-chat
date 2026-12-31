//! What a client handed a road reads of the machine's certificates, in a process of its own: the settings
//! naming the certificates are the whole process's.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bmo_chat::{ChatReceiver, ChatReceiverLink, RoomsQuery};

const EMPTY: &str = "BMO_TEST_NO_CERTIFICATES";

#[tokio::test]
async fn a_road_that_needs_no_certificate_reads_none() {
  if std::env::var_os(EMPTY).is_some() {
    return asked().await;
  }
  let empty =
    std::env::temp_dir().join(format!("bmo-chat-provider-no-certificates-{}", std::process::id()));
  std::fs::write(&empty, "").unwrap();
  let ran = Command::new(std::env::current_exe().unwrap())
    .args(["--exact", "certificates::a_road_that_needs_no_certificate_reads_none"])
    .env(EMPTY, "1")
    .env("SSL_CERT_FILE", &empty)
    .env_remove("SSL_CERT_DIR")
    .output()
    .unwrap();
  std::fs::remove_file(&empty).unwrap();
  let said = String::from_utf8_lossy(&ran.stdout);

  assert!(ran.status.success() && said.contains("1 passed"), "{said}");
}

// One call to a plain stand-in, over a road that asks for no certificate.
async fn asked() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let calls = Arc::new(AtomicUsize::new(0));
  let counted = calls.clone();
  let stand_in = axum::Router::new().fallback(move || async move {
    counted.fetch_add(1, Ordering::Relaxed);
    axum::http::StatusCode::NOT_FOUND
  });
  let serving = tokio::spawn(async move { axum::serve(listener, stand_in).await });

  let link = ChatReceiverLink::new(&address, "t").with_road(|builder, _| builder.tls_certs_only([]));
  let _ = link
    .rooms(RoomsQuery {
      via: "a".to_owned(),
      after: None,
      limit: None,
    })
    .await;

  assert_eq!(calls.load(Ordering::Relaxed), 1);
  serving.abort();
}
