use leftcar_viewer::{
    media_crypto::{MediaSessionCrypto, MAX_CHALLENGE_BYTES},
    media_datagram::COMMAND_BYE,
    prepared_udp::is_challenge,
};
use std::{
    collections::{HashSet, VecDeque},
    io,
    net::{IpAddr, SocketAddr, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

pub(crate) struct Link {
    pub socket: UdpSocket,
    host: IpAddr,
    crypto: MediaSessionCrypto,
    peer: Option<SocketAddr>,
    nonce: Vec<u8>,
    previous: HashSet<Vec<u8>>,
}
pub(crate) enum Packet<'a> {
    NewPeer,
    Data(&'a [u8]),
    Ignore,
}
impl Link {
    pub fn peer(&self) -> Option<SocketAddr> {
        self.peer
    }
    fn send_to(&self, p: &[u8], peer: SocketAddr) -> bool {
        self.crypto
            .seal(p)
            .is_some_and(|v| self.socket.send_to(&v, peer).is_ok())
    }
    pub fn send(&self, p: &[u8]) -> bool {
        self.peer.is_some_and(|peer| self.send_to(p, peer))
    }
    pub fn open<'a>(&mut self, src: SocketAddr, buf: &'a mut [u8]) -> Packet<'a> {
        if src.ip() != self.host {
            return Packet::Ignore;
        }
        if buf.len() <= MAX_CHALLENGE_BYTES + 24 {
            if let Some(nonce) = self
                .crypto
                .authenticate_packet(buf)
                .filter(|p| is_challenge(p) && p.len() > 4)
            {
                if self.nonce == nonce {
                    if self.peer == Some(src) {
                        self.send_to(&nonce, src);
                    }
                } else if self.previous.len() < 1024
                    && !self.previous.contains(&nonce)
                    && self.crypto.open_challenge(buf).is_some()
                    && self.send_to(&nonce, src)
                {
                    if !self.nonce.is_empty() {
                        self.previous.insert(std::mem::take(&mut self.nonce));
                    }
                    self.nonce = nonce;
                    self.peer = Some(src);
                    return Packet::NewPeer;
                }
                return Packet::Ignore;
            }
        }
        if self.peer == Some(src) {
            if let Some(p) = self.crypto.open_into(buf) {
                return Packet::Data(p);
            }
        }
        Packet::Ignore
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.send(COMMAND_BYE);
    }
}

pub(crate) fn viewer_socket(ports: std::ops::RangeInclusive<u16>) -> io::Result<UdpSocket> {
    for port in ports.clone() {
        match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], port))) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => continue,
            result => return result,
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AddrInUse,
        format!(
            "no available viewer UDP port in {}..={}",
            ports.start(),
            ports.end()
        ),
    ))
}

type Handoff = (Link, VecDeque<Vec<u8>>);
pub(crate) struct Prepared {
    pub port: u16,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<io::Result<Handoff>>>,
}
impl Prepared {
    pub fn bind(host: IpAddr, key: [u8; 32], socket: UdpSocket) -> io::Result<Self> {
        socket.set_read_timeout(Some(Duration::from_millis(2)))?;
        let port = socket.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let worker = thread::Builder::new()
            .name("desktop-udp-proof".into())
            .spawn(move || {
                let mut link = Link {
                    socket,
                    host,
                    crypto: MediaSessionCrypto::new(key),
                    peer: None,
                    nonce: Vec::new(),
                    previous: HashSet::new(),
                };
                let mut queue = VecDeque::new();
                let mut buf = [0; leftcar_viewer::media_datagram::MEDIA_BUFFER_BYTES];
                while !stopping.load(Ordering::Acquire) {
                    match link.socket.recv_from(&mut buf) {
                        Ok((n, src)) => match link.open(src, &mut buf[..n]) {
                            Packet::Data(p) => {
                                if queue.len() == 512 {
                                    queue.pop_front();
                                }
                                queue.push_back(p.to_vec());
                            }
                            Packet::NewPeer => queue.clear(),
                            Packet::Ignore => {}
                        },
                        Err(e)
                            if matches!(
                                e.kind(),
                                io::ErrorKind::TimedOut
                                    | io::ErrorKind::WouldBlock
                                    | io::ErrorKind::Interrupted
                            ) => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok((link, queue))
            })?;
        Ok(Self {
            port,
            stop,
            worker: Some(worker),
        })
    }
    pub fn claim(mut self) -> io::Result<Handoff> {
        self.stop.store(true, Ordering::Release);
        self.worker
            .take()
            .unwrap()
            .join()
            .map_err(|_| io::Error::other("UDP preflight worker failed"))?
    }
}
impl Drop for Prepared {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupied_udp_port_advances_or_reports_the_exhausted_range() {
        let occupied = UdpSocket::bind("0.0.0.0:0").unwrap();
        let port = occupied.local_addr().unwrap().port();
        let error = viewer_socket(port..=port).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
        assert!(error.to_string().contains(&format!("{port}..={port}")));
        let socket = viewer_socket(port..=u16::MAX).unwrap();
        assert!(socket.local_addr().unwrap().port() > port);
    }
}
