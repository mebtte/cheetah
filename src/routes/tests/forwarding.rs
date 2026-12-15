use super::*;

#[tokio::test]
async fn client_follows_forwarded_chains_only_from_trusted_http_proxies() {
    let trusted = "127.0.0.1,10.0.0.0/24,fd00:1234::/64";
    let default = router(&["cheetah"]);
    let http = router(&["cheetah", "--trusted-proxy", trusted]);
    let protocol = router(&["cheetah", "--trusted-proxy", trusted, "--proxy-protocol"]);
    for (app, address, expected_ip) in [
        (&default, "127.0.0.1:1234", "127.0.0.1"),
        (&http, "[::ffff:172.20.3.7]:1234", "172.20.3.7"),
        (&http, "[::ffff:127.0.0.1]:1234", "192.0.2.3"),
        (&http, "[fd00:1234::9]:1234", "192.0.2.3"),
        // A PROXY protocol address is final even when it falls in a trusted range.
        (&protocol, "[fd00:1234::9]:1234", "fd00:1234::9"),
    ] {
        let request = Request::builder()
            .uri("/api/v1/client")
            .header("X-Forwarded-For", "203.0.113.1")
            .header(
                "X-Forwarded-For",
                "192.0.2.2, ::ffff:192.0.2.3, fd00:1234::8",
            )
            .header("X-Forwarded-For", "::ffff:10.0.0.2")
            .header("X-Real-IP", "192.0.2.4")
            .header("Forwarded", "for=192.0.2.5")
            .body(Body::empty())
            .unwrap();
        let response = app
            .clone()
            .layer(peer(address))
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let json = to_bytes(response.into_body(), 1024).await.unwrap();
        let result = serde_json::from_slice::<serde_json::Value>(&json).unwrap();
        assert_eq!(result["ip"], expected_ip, "socket peer {address}");
    }
}

#[tokio::test]
async fn transfer_limits_follow_the_same_client_across_headers_and_methods() {
    let app = router(&["cheetah", "--trusted-proxy", "127.0.0.1"]).layer(peer("127.0.0.1:1234"));
    let download = "/api/v1/download?bytes=1";
    let mut outstanding = Vec::new();
    for _ in 0..16 {
        let request = Request::builder()
            .uri(download)
            .header("X-Forwarded-For", "192.0.2.1")
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        outstanding.push(response);
    }

    for (method, path, success) in [
        (Method::GET, download, StatusCode::OK),
        (Method::POST, "/api/v1/upload", StatusCode::NO_CONTENT),
    ] {
        for (ip, expected) in [
            ("::ffff:192.0.2.1", StatusCode::TOO_MANY_REQUESTS),
            ("192.0.2.2", success),
        ] {
            let request = Request::builder()
                .method(method.clone())
                .uri(path)
                .header("X-Real-IP", ip)
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), expected, "{path} for {ip}");
        }
    }
}
