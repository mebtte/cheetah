use tokio::io::BufReader;

use super::*;

const PEER: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080);
const HTTP: &[u8] = b"GET / HTTP/1.1\r\n";

async fn check_frame(header: &[u8], expected: SocketAddr) {
    let bytes = [header, HTTP].concat();
    for size in [1, 7, 128] {
        let mut stream = BufReader::with_capacity(size, bytes.as_slice());
        assert_eq!(read(&mut stream, PEER).await.unwrap(), expected);
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).await.unwrap();
        assert_eq!(rest, HTTP);
    }
}

#[tokio::test]
async fn fragmented_headers_preserve_the_following_http_request() {
    check_frame(
        b"PROXY TCP6 2001:db8::1 2001:db8::2 1024 80\r\n",
        "[2001:db8::1]:1024".parse().unwrap(),
    )
    .await;

    // IPv4 endpoints plus a NOOP TLV spanning multiple buffers.
    let mut v2 = b"\r\n\r\n\0\r\nQUIT\n\x21\x11\0\x8f".to_vec();
    v2.extend([192, 0, 2, 3, 198, 51, 100, 7, 4, 0, 0, 80]);
    v2.extend([0x04, 0, 128]);
    v2.extend([0; 128]);
    check_frame(&v2, "192.0.2.3:1024".parse().unwrap()).await;
}

#[tokio::test]
async fn health_check_headers_keep_the_socket_address() {
    check_frame(b"PROXY UNKNOWN\r\n", PEER).await;
    check_frame(b"\r\n\r\n\0\r\nQUIT\n\x20\0\0\x03abc", PEER).await;
    check_frame(b"\r\n\r\n\0\r\nQUIT\n\x21\0\0\0", PEER).await;
}

#[tokio::test]
async fn rejects_malformed_and_truncated_headers() {
    let long = format!("PROXY UNKNOWN {}\r\n", "x".repeat(100));
    for mut frame in [
        long.as_bytes(),
        b"PROXY UNKNOWN\n",
        b"PROXY TCP4 192.0.2.1 ::1 1 2\r\n",
        b"PROXY TCP4 192.0.2.1 192.0.2.2 1 65536\r\n",
        b"PROXY TCP4 192.0.2.1 192.0.2.2 01 2\r\n",
        b"PROXY TCP4 192.0.2.1 192.0.2.2 1 2 3\r\n",
        b"\r\n\r\n\0\r\nQUIT\n\x21\x11\0\x0b12345678901",
        b"\r\n\r\n\0\r\nQUIT\n\x21\x21\0\x24short",
        b"\r\n\r\n\0\r\nQUIT\n\x21\x11\0\x0d123456789012",
        b"\r\n\r\n\0\r\nQUIT\n\x21\x12\0\x0c123456789012",
        b"\r\n\r\n\0\r\nQUIT\n\x22\0\0\0",
        b"\r\n\r\n\0\r\nFAKE\n\x20\0\0\0",
    ] {
        assert!(read(&mut frame, PEER).await.is_err());
    }
}
