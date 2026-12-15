//! HAProxy PROXY v1 and v2 framing for a TCP listener.
use std::{
    io::{self, ErrorKind::InvalidData},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};

use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};

#[cfg(test)]
mod tests;

const V1_MAX_LEN: u64 = 107;
const V2_SIGNATURE: &[u8] = b"\r\n\r\n\0\r\nQUIT\n";

pub(super) async fn read(
    stream: &mut (impl AsyncBufRead + Unpin),
    peer: SocketAddr,
) -> io::Result<SocketAddr> {
    match stream.fill_buf().await?.first() {
        Some(b'P') => {
            let mut line = Vec::new();
            stream.take(V1_MAX_LEN).read_until(b'\n', &mut line).await?;
            parse_v1(&line, peer).ok_or_else(|| InvalidData.into())
        }
        Some(b'\r') => read_v2(stream, peer).await,
        _ => Err(InvalidData.into()),
    }
}

fn parse_v1(line: &[u8], peer: SocketAddr) -> Option<SocketAddr> {
    let line = line.strip_suffix(b"\r\n")?.strip_prefix(b"PROXY ")?;
    if !line
        .iter()
        .all(|&byte| byte.is_ascii_graphic() || byte == b' ')
    {
        return None;
    }

    let mut fields = str::from_utf8(line).ok()?.split(' ');
    let family = fields.next()?;
    if family == "UNKNOWN" {
        return Some(peer);
    }
    let source: IpAddr = fields.next()?.parse().ok()?;
    let destination: IpAddr = fields.next()?.parse().ok()?;
    let port = parse_port(fields.next()?)?;
    parse_port(fields.next()?)?;
    match (family, source, destination, fields.next()) {
        ("TCP4", IpAddr::V4(_), IpAddr::V4(_), None)
        | ("TCP6", IpAddr::V6(_), IpAddr::V6(_), None) => Some(SocketAddr::new(source, port)),
        _ => None,
    }
}

fn parse_port(port: &str) -> Option<u16> {
    if port.starts_with('+') || (port.len() > 1 && port.starts_with('0')) {
        return None;
    }
    port.parse().ok()
}

async fn read_v2(
    stream: &mut (impl AsyncBufRead + Unpin),
    peer: SocketAddr,
) -> io::Result<SocketAddr> {
    let mut header = [0; 16];
    stream.read_exact(&mut header).await?;
    if &header[..12] != V2_SIGNATURE {
        return Err(InvalidData.into());
    }

    // The declared length covers both endpoints, both ports and any optional TLVs.
    let len = u16::from_be_bytes([header[14], header[15]]) as usize;
    let (client, used) = match (header[12], header[13]) {
        (0x20, _) | (0x21, 0x00) => (peer, 0), // LOCAL or UNSPEC
        (0x21, 0x11) if len >= 12 => {
            let ip = Ipv4Addr::from(stream.read_u32().await?);
            let _destination = stream.read_u32().await?;
            let port = stream.read_u16().await?;
            let _destination_port = stream.read_u16().await?;
            (SocketAddr::new(ip.into(), port), 12)
        }
        (0x21, 0x21) if len >= 36 => {
            let ip = Ipv6Addr::from(stream.read_u128().await?);
            let _destination = stream.read_u128().await?;
            let port = stream.read_u16().await?;
            let _destination_port = stream.read_u16().await?;
            (SocketAddr::new(ip.into(), port), 36)
        }
        _ => return Err(InvalidData.into()),
    };

    // Consume exactly the remaining bytes without allocating a peer-sized buffer.
    let mut remaining = len - used;
    while remaining > 0 {
        let count = remaining.min(stream.fill_buf().await?.len());
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        stream.consume(count);
        remaining -= count;
    }
    Ok(client)
}
