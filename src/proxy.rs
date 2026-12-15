use std::net::IpAddr;

use axum::http::HeaderMap;

use crate::config::TrustedProxy;

pub fn is_trusted(ip: IpAddr, trusted: &[TrustedProxy]) -> bool {
    trusted.iter().any(|proxy| proxy.matches_peer(ip))
}

pub fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &[TrustedProxy]) -> IpAddr {
    if !is_trusted(peer, trusted) {
        return peer;
    }

    // A present X-Forwarded-For is authoritative. A broken chain falls back to the peer.
    if headers.contains_key("x-forwarded-for") {
        forwarded_for(headers, trusted).unwrap_or(peer)
    } else {
        real_ip(headers).unwrap_or(peer)
    }
}

fn forwarded_for(headers: &HeaderMap, trusted: &[TrustedProxy]) -> Option<IpAddr> {
    // Read all header lines as one chain, stopping at the first untrusted hop from the right.
    for line in headers.get_all("x-forwarded-for").iter().rev() {
        for hop in line.as_bytes().rsplit(|byte| *byte == b',') {
            let ip = parse_ip(hop)?;
            if !trusted.iter().any(|proxy| proxy.matches_hop(ip)) {
                return Some(ip);
            }
        }
    }
    None
}

fn real_ip(headers: &HeaderMap) -> Option<IpAddr> {
    let mut values = headers.get_all("x-real-ip").iter();
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    parse_ip(value.as_bytes())
}

fn parse_ip(value: &[u8]) -> Option<IpAddr> {
    let ip: IpAddr = str::from_utf8(value.trim_ascii()).ok()?.parse().ok()?;
    Some(ip.to_canonical())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_or_fully_trusted_chains_fall_back_to_the_peer() {
        let peer = "10.0.0.1".parse().unwrap();
        let trusted = ["10.0.0.0/8".parse().unwrap()];
        for chain in [
            "",
            "192.0.2.1,",
            "192.0.2.1, unknown, 10.0.0.2",
            "192.0.2.1:1234",
            "10.0.0.2, 10.0.0.3",
        ] {
            let mut headers = HeaderMap::new();
            headers.insert("x-forwarded-for", chain.parse().unwrap());
            headers.insert("x-real-ip", "192.0.2.2".parse().unwrap());
            assert_eq!(client_ip(peer, &headers, &trusted), peer, "{chain}");
        }
    }

    #[test]
    fn real_ip_requires_one_address_from_a_trusted_peer() {
        let peer: IpAddr = "10.0.0.1".parse().unwrap();
        let trusted = [TrustedProxy::Network(peer.into())];
        let mut headers = HeaderMap::new();
        for value in ["", "unknown", "192.0.2.1, 192.0.2.2", "192.0.2.1:8080"] {
            headers.insert("x-real-ip", value.parse().unwrap());
            assert_eq!(client_ip(peer, &headers, &trusted), peer, "{value}");
        }

        headers.insert("x-real-ip", " 2001:db8::1 ".parse().unwrap());
        assert_eq!(client_ip(peer, &headers, &[]), peer);
        assert_eq!(
            client_ip(peer, &headers, &trusted).to_string(),
            "2001:db8::1"
        );
        headers.append("x-real-ip", "192.0.2.1".parse().unwrap());
        assert_eq!(client_ip(peer, &headers, &trusted), peer);
    }

    #[test]
    fn wildcard_trusts_the_sender_and_preserves_the_nearest_client() {
        let peer = "fd00::2".parse().unwrap();
        let any = "*".parse::<TrustedProxy>().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("x-real-ip", "192.0.2.42".parse().unwrap());
        let trusted = [any, "172.*.0.1".parse().unwrap()];
        assert_eq!(
            client_ip(peer, &headers, &trusted).to_string(),
            "192.0.2.42"
        );
        headers.insert(
            "x-forwarded-for",
            "192.0.2.3, 2001:db8::1, 172.17.0.1".parse().unwrap(),
        );
        assert_eq!(
            client_ip(peer, &headers, &trusted[..1]).to_string(),
            "172.17.0.1"
        );
        assert_eq!(
            client_ip(peer, &headers, &trusted).to_string(),
            "2001:db8::1"
        );
        headers.append("x-forwarded-for", "unknown".parse().unwrap());
        assert_eq!(client_ip(peer, &headers, &trusted), peer);
    }
}
