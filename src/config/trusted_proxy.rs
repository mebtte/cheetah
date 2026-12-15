use std::{net::IpAddr, str::FromStr};

use ipnet::IpNet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TrustedProxy {
    Any,
    Network(IpNet),
    Ipv4Pattern([Option<u8>; 4]),
}

impl TrustedProxy {
    pub fn matches_peer(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        match self {
            Self::Any => true,
            Self::Network(network) => network.contains(&ip),
            Self::Ipv4Pattern(pattern) => match ip {
                IpAddr::V4(addr) => pattern
                    .iter()
                    .zip(addr.octets())
                    .all(|(expected, actual)| expected.is_none_or(|value| value == actual)),
                IpAddr::V6(_) => false,
            },
        }
    }

    pub fn matches_hop(&self, ip: IpAddr) -> bool {
        // A catch-all admits the sender. Only scoped rules identify proxies inside XFF.
        match self {
            Self::Any | Self::Ipv4Pattern([None, None, None, None]) => false,
            _ => self.matches_peer(ip),
        }
    }
}

impl FromStr for TrustedProxy {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "*" => Ok(Self::Any),
            pattern if pattern.contains('*') => parse_pattern(pattern).map(Self::Ipv4Pattern),
            value => parse_network(value).map(Self::Network),
        }
    }
}

fn parse_pattern(value: &str) -> Result<[Option<u8>; 4], &'static str> {
    const INVALID: &str = "expected four IPv4 octets, each a number from 0 to 255 or *";
    let mut fields = value.split('.');
    let mut pattern = [None; 4];
    for octet in &mut pattern {
        let field = fields.next().ok_or(INVALID)?;
        if field != "*" {
            if field.starts_with('+') || (field.len() > 1 && field.starts_with('0')) {
                return Err(INVALID);
            }
            *octet = Some(field.parse().map_err(|_| INVALID)?);
        }
    }
    if fields.next().is_some() {
        return Err(INVALID);
    }
    Ok(pattern)
}

fn parse_network(value: &str) -> Result<IpNet, &'static str> {
    let mut network = value
        .parse::<IpAddr>()
        .map(IpNet::from)
        .or_else(|_| value.parse::<IpNet>())
        .map_err(|_| "expected an IP address, CIDR, IPv4 pattern or *")?;

    // Use the same IPv4 representation for mapped peers, forwarded hops and CIDRs.
    if let IpNet::V6(ipv6) = network
        && let Some(ipv4) = ipv6.addr().to_ipv4_mapped()
    {
        let prefix = ipv6
            .prefix_len()
            .checked_sub(96)
            .ok_or("IPv4-mapped IPv6 CIDR must use a prefix of at least /96")?;
        network = IpNet::new(ipv4.into(), prefix).expect("valid mapped IPv4 prefix");
    }

    if network.prefix_len() == 0 {
        return Err("trusted proxy CIDR must have a nonzero prefix length");
    }
    Ok(network.trunc())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::TrustedProxy;
    use crate::config::Config;

    #[test]
    fn accepts_repeated_flags_and_comma_separated_addresses_and_networks() {
        let config = Config::try_parse_from([
            "cheetah",
            "--trusted-proxy",
            "::ffff:127.0.0.1, 2001:db8:1::/64",
            "--trusted-proxy",
            "::ffff:172.30.42.7/120,10.1.2.3/16,::1",
        ])
        .unwrap();
        assert_eq!(
            config.trusted_proxy,
            [
                "127.0.0.1/32",
                "2001:db8:1::/64",
                "172.30.42.0/24",
                "10.1.0.0/16",
                "::1/128"
            ]
            .map(|cidr| TrustedProxy::Network(cidr.parse().unwrap()))
        );
        assert!(!config.proxy_protocol);
    }

    #[test]
    fn wildcard_patterns_match_whole_ipv4_octets() {
        for (pattern, matches, misses) in [
            ("192.168.1.*", "192.168.1.255", "192.168.10.1"),
            ("172.17.*.*", "::ffff:172.17.0.1", "172.18.0.1"),
            ("10.*.*.*", "10.0.1.2", "100.0.1.2"),
            ("172.*.0.1", "172.18.0.1", "172.18.0.2"),
            ("*.*.*.*", "203.0.113.7", "fd00::7"),
        ] {
            let rule: TrustedProxy = pattern.parse().unwrap();
            assert!(rule.matches_peer(matches.parse().unwrap()), "{pattern}");
            assert!(!rule.matches_peer(misses.parse().unwrap()), "{pattern}");
        }
    }

    #[test]
    fn rejects_invalid_entries_and_unscoped_networks() {
        for invalid in [
            "",
            "127.0.0.1,",
            "**",
            "172.17.*",
            "172.17.0.1.*",
            "172.1*.0.1",
            "172.256.0.*",
            "172.01.0.*",
            "172.+1.0.*",
            "172..0.*",
            "172.17.*.*/16",
            "fd00::*",
            "10.0.0.0/33",
            "0.0.0.0/0",
            "::/0",
            "::ffff:0:0/96",
            "::ffff:192.0.2.1/95",
        ] {
            assert!(
                Config::try_parse_from(["cheetah", "--trusted-proxy", invalid]).is_err(),
                "accepted {invalid}"
            );
        }
    }

    #[test]
    fn proxy_protocol_requires_a_trusted_proxy() {
        assert!(Config::try_parse_from(["cheetah", "--proxy-protocol"]).is_err());
        let config = Config::try_parse_from([
            "cheetah",
            "--proxy-protocol",
            "--trusted-proxy",
            "127.0.0.1",
        ])
        .unwrap();
        assert!(config.proxy_protocol);
    }
}
