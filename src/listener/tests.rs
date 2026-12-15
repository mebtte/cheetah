use std::{
    io::{self, ErrorKind},
    net::{Ipv6Addr, SocketAddr},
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

const V1: &[u8] = b"PROXY TCP4 192.0.2.42 198.51.100.7 4567 8080\r\n";
const REQUEST: &[u8] = b"GET /api/v1/client HTTP/1.1\r\nHost: localhost\r\n\
    X-Forwarded-For: 192.0.2.6, 203.0.113.8\r\nX-Real-IP: 203.0.113.9\r\nConnection: close\r\n\r\n";

async fn serve(arguments: &[&str]) -> SocketAddr {
    let config = Config::try_parse_from(arguments).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = routes::build(&config).unwrap();
    let server = axum::serve(
        BoundedListener::new(listener, &config),
        app.into_make_service_with_connect_info::<PeerAddress>(),
    );
    tokio::spawn(async move { server.await.unwrap() });
    address
}

async fn serve_proxy(trusted: &str) -> SocketAddr {
    serve(&["cheetah", "--trusted-proxy", trusted, "--proxy-protocol"]).await
}

async fn request(address: SocketAddr, prefix: &[u8]) -> io::Result<String> {
    timeout(Duration::from_secs(2), async {
        let mut socket = TcpStream::connect(address).await?;
        // The first read can include both the PROXY header and HTTP request.
        socket.write_all(&[prefix, REQUEST].concat()).await?;
        let mut response = String::new();
        socket.read_to_string(&mut response).await?;
        Ok(response)
    })
    .await
    .expect("request stalled")
}

async fn assert_client(address: SocketAddr, prefix: &[u8], expected: &str) {
    let response = request(address, prefix).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let client: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(client["ip"], expected);
}

async fn assert_rejected(address: SocketAddr, prefix: &[u8]) {
    // Closing a socket with unread data can produce a reset instead of EOF.
    match request(address, prefix).await {
        Ok(response) => assert!(response.is_empty(), "{response}"),
        Err(error) => assert!(matches!(
            error.kind(),
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe
        )),
    }
}

#[tokio::test]
async fn proxy_connections_resolve_independently_while_one_header_is_incomplete() {
    let address = serve_proxy("127.0.0.1,192.0.2.0/24,2001:db8::/32").await;
    let mut slow = TcpStream::connect(address).await.unwrap();
    slow.write_all(b"PRO").await.unwrap();

    // Even when the reported client matches a trusted range, its HTTP headers are user input.
    assert_client(address, V1, "192.0.2.42").await;
    let mut v2 = b"\r\n\r\n\0\r\nQUIT\n\x21\x21\0\x24".to_vec();
    v2.extend("2001:db8::42".parse::<Ipv6Addr>().unwrap().octets());
    v2.extend("2001:db8::7".parse::<Ipv6Addr>().unwrap().octets());
    v2.extend([0x11, 0xd7, 0x1f, 0x90]);
    assert_client(address, &v2, "2001:db8::42").await;
}

#[tokio::test]
async fn proxy_mode_requires_a_trusted_sender_and_valid_header() {
    let address = serve_proxy("127.0.0.1").await;
    assert_rejected(address, b"").await;
    assert_rejected(address, b"PROXY TCP4 invalid\r\n").await;

    let untrusted = serve_proxy("192.0.2.1").await;
    assert_rejected(untrusted, V1).await;

    let wildcard = serve_proxy("*").await;
    assert_rejected(wildcard, b"").await;
    assert_client(wildcard, V1, "192.0.2.42").await;
}

#[tokio::test]
async fn ordinary_http_uses_forwarding_headers_only_for_trusted_peers() {
    let direct = serve(&["cheetah"]).await;
    assert_client(direct, b"", "127.0.0.1").await;
    for (proxies, expected) in [
        ("127.0.0.1", "203.0.113.8"),
        ("127.0.0.*", "203.0.113.8"),
        ("127.0.1.*", "127.0.0.1"),
        ("*", "203.0.113.8"),
        ("*,203.0.113.0/24", "192.0.2.6"),
    ] {
        let address = serve(&["cheetah", "--trusted-proxy", proxies]).await;
        assert_client(address, b"", expected).await;
    }
}
