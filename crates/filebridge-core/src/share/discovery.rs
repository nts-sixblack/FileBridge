//! Only devices actively waiting to receive answer discovery queries.
//! Names are display hints. Compare the optional codes to verify the connection.
use super::{local, Ipv4Addr, Result, SocketAddrV4};
use anyhow::{ensure, Context};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

const PORT: u16 = 45862;
const QUERY: &[u8] = b"FileBridge/3 discover";
const PREFIX: &str = "FileBridge/3 ready ";

#[derive(Serialize, Debug, PartialEq)]
pub struct Device {
    pub address: String,
    pub name: String,
}

pub(super) fn interfaces() -> Result<Vec<if_addrs::Ifv4Addr>> {
    let ips: Vec<_> = if_addrs::get_if_addrs()?
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(a) if local(a.ip) && !a.is_loopback() => Some(a),
            _ => None,
        })
        .collect();
    ensure!(!ips.is_empty(), "Connect to a private IPv4 network first");
    Ok(ips)
}

pub(super) fn label() -> String {
    let mut id = [0; 2];
    if getrandom::fill(&mut id).is_err() {
        return "FileBridge".into();
    }
    let platform = if cfg!(windows) { "Windows PC" } else { "Mac" };
    format!("{platform} {:04}", u16::from_be_bytes(id) % 10000)
}

pub(super) fn advertise() -> Result<UdpSocket> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))
        .context("Cannot start discovery. Close other receiving windows and try again.")?;
    s.set_nonblocking(true)?;
    Ok(s)
}
pub(super) fn answer(socket: &UdpSocket, port: u16, name: &str) {
    let mut buf = [0; 128];
    for _ in 0..32 {
        let Ok((n, SocketAddr::V4(from))) = socket.recv_from(&mut buf) else {
            break;
        };
        if local(*from.ip()) && &buf[..n] == QUERY {
            let _ = socket.send_to(format!("{PREFIX}{port} {name}").as_bytes(), from);
        }
    }
}

fn parse(data: &[u8], ip: Ipv4Addr) -> Option<Device> {
    let (port, name) = std::str::from_utf8(data)
        .ok()?
        .strip_prefix(PREFIX)?
        .split_once(' ')?;
    let port = port.parse::<u16>().ok()?;
    if !local(ip)
        || port == 0
        || name.trim().is_empty()
        || name.len() > 40
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b' ')
    {
        return None;
    }
    Some(Device {
        address: SocketAddrV4::new(ip, port).to_string(),
        name: name.into(),
    })
}
pub fn discover() -> Result<Vec<Device>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    socket.set_read_timeout(Some(Duration::from_millis(80)))?;
    let interfaces = interfaces()?;
    for addr in &interfaces {
        if let Some(broadcast) = addr
            .broadcast
            .filter(|ip| local(*ip) && addr.prefixlen < 31)
        {
            let _ = socket.send_to(QUERY, (broadcast, PORT));
        }
    }
    let _ = socket.send_to(QUERY, (Ipv4Addr::BROADCAST, PORT));
    let deadline = Instant::now() + Duration::from_millis(650);
    let mut devices = BTreeMap::new();
    let mut buf = [0; 128];
    while Instant::now() < deadline && devices.len() < 64 {
        if let Ok((n, SocketAddr::V4(from))) = socket.recv_from(&mut buf) {
            if from.port() == PORT && !interfaces.iter().any(|a| a.ip == *from.ip()) {
                if let Some(d) = parse(&buf[..n], *from.ip()) {
                    devices.insert(d.address.clone(), d);
                }
            }
        }
    }
    Ok(devices.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_reply_uses_packet_source() {
        let server = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let client = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        client.send_to(QUERY, server.local_addr().unwrap()).unwrap();
        answer(&server, 54321, "Windows PC 1234");
        let mut buf = [0; 128];
        let (n, _) = client.recv_from(&mut buf).unwrap();
        let d = parse(&buf[..n], Ipv4Addr::LOCALHOST).unwrap();
        assert_eq!(d.address, "127.0.0.1:54321");
        assert_eq!(d.name, "Windows PC 1234");
        assert!(parse(&buf[..n], Ipv4Addr::new(8, 8, 8, 8)).is_none());
        assert!(parse(b"FileBridge/3 ready 0 unknown", Ipv4Addr::LOCALHOST).is_none());
    }
}
