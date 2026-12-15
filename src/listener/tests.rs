use std::{
    io::{self, ErrorKind},
    net::SocketAddr,
    time::Duration,
};

use clap::Parser;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

use super::{BoundedListener, PeerAddress};
use crate::{config::Config, routes};

const REQUEST: &[u8] = b"GET /api/v1/client HTTP/1.1\r\nHost: localhost\r\n\
    X-Forwarded-For: 192.0.2.6, 203.0.113.8\r\nX-Real-IP: 203.0.113.9\r\nConnection: close\r\n\r\n";

async fn serve(arguments: &[&str]) -> SocketAddr {
    let config = Config::try_parse_from(arguments).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = routes::build(&config).unwrap();
    let server = axum::serve(
        BoundedListener::new(listener),
        app.into_make_service_with_connect_info::<PeerAddress>(),
    );
    tokio::spawn(async move { server.await.unwrap() });
    address
}

async fn request(address: SocketAddr, bytes: &[u8]) -> io::Result<String> {
    timeout(Duration::from_secs(2), async {
        let mut socket = TcpStream::connect(address).await?;
        socket.write_all(bytes).await?;
        let mut response = String::new();
        socket.read_to_string(&mut response).await?;
        Ok(response)
    })
    .await
    .expect("request stalled")
}

async fn assert_client(address: SocketAddr, expected: &str) {
    let response = request(address, REQUEST).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let client: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(client["ip"], expected);
}

#[tokio::test]
async fn trusted_peers_must_send_http_from_the_start() {
    let address = serve(&["cheetah", "--trusted-proxy", "127.0.0.1"]).await;
    // The same PROXY IPv4 endpoints encoded in v1 and v2.
    for prefix in [
        b"PROXY TCP4 192.0.2.42 198.51.100.7 4567 8080\r\n".as_slice(),
        b"\r\n\r\n\0\r\nQUIT\n\x21\x11\0\x0c\
          \xc0\0\x02\x2a\xc6\x33\x64\x07\x11\xd7\x1f\x90",
    ] {
        // Closing a socket with unread data can reset it before the HTTP error arrives.
        match request(address, &[prefix, REQUEST].concat()).await {
            Ok(response) => assert!(
                response.is_empty() || response.starts_with("HTTP/1.1 400 "),
                "{response}"
            ),
            Err(error) => assert!(matches!(
                error.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe
            )),
        }
    }
}

#[tokio::test]
async fn ordinary_http_uses_forwarding_headers_only_for_trusted_peers() {
    let direct = serve(&["cheetah"]).await;
    assert_client(direct, "127.0.0.1").await;
    for (proxies, expected) in [
        ("127.0.0.1", "203.0.113.8"),
        ("127.0.0.*", "203.0.113.8"),
        ("127.0.1.*", "127.0.0.1"),
        ("*", "203.0.113.8"),
        ("*,203.0.113.0/24", "192.0.2.6"),
    ] {
        let address = serve(&["cheetah", "--trusted-proxy", proxies]).await;
        assert_client(address, expected).await;
    }
}
