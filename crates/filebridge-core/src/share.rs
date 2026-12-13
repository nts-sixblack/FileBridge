//! One file per authenticated connection. The sender initiates Noise.
//! All integers on the wire are big endian. Transport frames have a u16 length.
mod discovery;
use super::{link, names, MAX_BYTES};
use anyhow::{bail, ensure, Context, Result};
pub use discovery::{discover, Device};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const CHUNK: usize = 60 * 1024;
const REVIEW: u64 = 120;
#[derive(Serialize, Debug)]
#[serde(tag = "stage", rename_all = "camelCase")]
pub enum Update {
    Waiting {
        addresses: Vec<String>,
        folder: PathBuf,
        name: String,
    },
    Review {
        code: String,
        peer: String,
        name: String,
        size: u64,
    },
    Progress {
        done: u64,
        size: u64,
    },
}

pub struct Transfer<'a> {
    pub notify: &'a dyn Fn(Update),
    pub cancelled: &'a dyn Fn() -> bool,
    pub approved: &'a dyn Fn() -> bool,
}

fn local(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_loopback()
}

struct Peer<'a> {
    stream: TcpStream,
    noise: snow::TransportState,
    buffer: Vec<u8>,
    transfer: &'a Transfer<'a>,
}

impl Transfer<'_> {
    fn check_cancelled(&self) -> Result<()> {
        ensure!(!(self.cancelled)(), "Transfer cancelled");
        Ok(())
    }
    fn check(&self, deadline: Instant) -> Result<()> {
        self.check_cancelled()?;
        ensure!(
            Instant::now() < deadline,
            "Transfer timed out. Start a new share."
        );
        Ok(())
    }
    fn read(&self, s: &mut TcpStream, mut buf: &mut [u8], deadline: Instant) -> Result<()> {
        while !buf.is_empty() {
            self.check(deadline)?;
            match s.read(buf) {
                Ok(0) => bail!("The other device disconnected"),
                Ok(n) => buf = &mut buf[n..],
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    fn pair(
        &self,
        mut stream: TcpStream,
        initiator: bool,
        deadline: Instant,
    ) -> Result<(Peer<'_>, String)> {
        stream.set_read_timeout(Some(Duration::from_millis(400)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        stream.set_nodelay(true)?;
        let builder = snow::Builder::new("Noise_NN_25519_ChaChaPoly_BLAKE2s".parse()?)
            .prologue(b"FileBridge/3");
        let mut state = if initiator {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        // Both handshake messages contain an ephemeral key and an empty payload.
        let mut msg = [0; 48];
        for (writing, len) in [(initiator, 32), (!initiator, 48)] {
            if writing {
                let n = state.write_message(&[], &mut msg)?;
                stream.write_all(&msg[..n])?;
            } else {
                self.read(&mut stream, &mut msg[..len], deadline)?;
                state.read_message(&msg[..len], &mut []).context(
                    "Pairing failed. Check that both devices have the same app version.",
                )?;
            }
        }
        let transcript = state.get_handshake_hash().to_vec();
        let mut peer = Peer {
            stream,
            noise: state.into_transport_mode()?,
            buffer: vec![0; CHUNK + 16],
            transfer: self,
        };
        // Commit before revealing either nonce so neither peer can choose
        // its contribution after learning the other's to force a short code.
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).map_err(|e| anyhow::anyhow!("{e}"))?;
        peer.write(blake3::hash(&nonce).as_bytes())?;
        let commitment = peer.receive(deadline)?;
        peer.write(&nonce)?;
        let other = peer.receive(deadline)?;
        ensure!(
            other.len() == 32 && commitment == blake3::hash(&other).as_bytes(),
            "Invalid pairing commitment"
        );
        let mut hash = blake3::Hasher::new();
        hash.update(&transcript);
        if initiator {
            hash.update(&nonce).update(&other);
        } else {
            hash.update(&other).update(&nonce);
        }
        let number = u64::from_be_bytes(hash.finalize().as_bytes()[..8].try_into()?) % 1_000_000;
        Ok((peer, format!("{number:06}")))
    }
    pub fn send(&self, path: &Path, address: &str) -> Result<()> {
        let meta = fs::symlink_metadata(path)?;
        ensure!(
            meta.is_file() && !link(&meta),
            "Choose a regular file or ZIP"
        );
        let mut file = File::open(path)?;
        let size = file.metadata()?.len();
        ensure!(size <= MAX_BYTES, "File exceeds 100 GiB");
        let name = names::clean(
            path.file_name()
                .context("Missing file name")?
                .to_string_lossy()
                .as_ref(),
        );
        let addr: SocketAddrV4 = address
            .trim()
            .parse()
            .context("Enter the receiver address including the port")?;
        ensure!(
            local(*addr.ip()) && addr.port() > 0,
            "Use a local IPv4 address and port"
        );
        let stream = TcpStream::connect_timeout(&addr.into(), Duration::from_secs(5))
            .context("Cannot connect. Check the receiver, network and firewall.")?;
        let (mut peer, code) = self.pair(stream, true, after(8))?;
        peer.write(&[size.to_be_bytes().as_slice(), name.as_bytes()].concat())?;
        (self.notify)(Update::Review {
            peer: addr.ip().to_string(),
            code,
            name,
            size,
        });
        ensure!(
            peer.receive(after(REVIEW + 5))? == b"accept",
            "File declined"
        );
        let mut buf = vec![0; CHUNK];
        let mut hash = blake3::Hasher::new();
        peer.copy(size, |p, n| {
            file.read_exact(&mut buf[..n])?;
            hash.update(&buf[..n]);
            p.write(&buf[..n])
        })?;
        ensure!(file.read(&mut buf[..1])? == 0, "File changed while sending");
        peer.write(hash.finalize().as_bytes())?;
        ensure!(
            peer.receive(after(30))
                .context("Delivery unconfirmed. Check the receiving device.")?
                == b"saved",
            "File was not saved"
        );
        Ok(())
    }
    pub fn receive(&self, folder: &Path) -> Result<PathBuf> {
        ensure!(folder.is_dir(), "Choose a destination folder");
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        let port = listener.local_addr()?.port();
        let addresses = discovery::interfaces()?
            .iter()
            .map(|a| format!("{}:{port}", a.ip))
            .collect();
        let socket = discovery::advertise()?;
        static LABEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let name = LABEL.get_or_init(discovery::label);
        (self.notify)(Update::Waiting {
            addresses,
            folder: folder.to_owned(),
            name: name.clone(),
        });
        listener.set_nonblocking(true)?;

        let stream = loop {
            self.check_cancelled()?;
            discovery::answer(&socket, port, name);
            match listener.accept() {
                Ok((s, std::net::SocketAddr::V4(addr))) if local(*addr.ip()) => break s,
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(60))
                }
                Err(e) => return Err(e.into()),
            }
        };
        drop(socket);
        drop(listener);
        stream.set_nonblocking(false)?;
        self.incoming(stream, folder)
    }
    fn incoming(&self, stream: TcpStream, folder: &Path) -> Result<PathBuf> {
        let (mut peer, code) = self.pair(stream, false, after(8))?;
        let offer = peer.receive(after(10))?;
        ensure!((9..=248).contains(&offer.len()), "Invalid offer");
        let size = u64::from_be_bytes(offer[..8].try_into()?);
        let name = std::str::from_utf8(&offer[8..])?;
        ensure!(
            size <= MAX_BYTES && names::clean(name) == name,
            "Invalid file name or size"
        );
        let path = folder.join(name);
        (self.notify)(Update::Review {
            peer: peer.stream.peer_addr()?.ip().to_string(),
            code,
            name: name.into(),
            size,
        });
        if let Err(error) = peer.wait_for(self.approved, after(REVIEW)) {
            let _ = peer.write(b"decline");
            return Err(error);
        }
        ensure!(
            !path.try_exists()?,
            "{name} already exists. Choose another folder before retrying."
        );
        let mut temp = tempfile::NamedTempFile::new_in(folder)?;
        peer.write(b"accept")?;
        let mut hash = blake3::Hasher::new();
        peer.copy(size, |p, n| {
            let data = p.receive(after(30))?;
            ensure!(data.len() == n, "Invalid chunk size");
            hash.update(&data);
            temp.write_all(&data)?;
            Ok(())
        })?;
        ensure!(
            peer.receive(after(30))? == hash.finalize().as_bytes(),
            "File verification failed"
        );
        temp.as_file().sync_all()?;
        self.check_cancelled()?;
        temp.persist_noclobber(&path)?;
        let _ = peer.write(b"saved");
        Ok(path)
    }
}
fn after(seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(seconds)
}
impl Peer<'_> {
    fn wait_for(&self, approved: &dyn Fn() -> bool, deadline: Instant) -> Result<()> {
        while !approved() {
            self.transfer.check(deadline)?;
            match self.stream.peek(&mut [0]) {
                Ok(0) => bail!("The other device disconnected"),
                Ok(_) => thread::sleep(Duration::from_millis(80)),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue
                }
                Err(e) => return Err(e.into()),
            }
        }
        self.transfer.check(deadline)
    }

    fn write(&mut self, data: &[u8]) -> Result<()> {
        let n = self.noise.write_message(data, &mut self.buffer)?;
        self.stream.write_all(&(n as u16).to_be_bytes())?;
        self.stream.write_all(&self.buffer[..n])?;
        Ok(())
    }
    fn receive(&mut self, deadline: Instant) -> Result<Vec<u8>> {
        let mut len = [0; 2];
        self.transfer.read(&mut self.stream, &mut len, deadline)?;
        let n = u16::from_be_bytes(len) as usize;
        ensure!((16..=self.buffer.len()).contains(&n), "Invalid frame");
        self.transfer
            .read(&mut self.stream, &mut self.buffer[..n], deadline)?;
        let mut data = vec![0; n - 16];
        self.noise.read_message(&self.buffer[..n], &mut data)?;
        Ok(data)
    }
    fn copy(
        &mut self,
        size: u64,
        mut chunk: impl FnMut(&mut Self, usize) -> Result<()>,
    ) -> Result<()> {
        let mut done = 0;
        let mut last = Instant::now();
        (self.transfer.notify)(Update::Progress { done, size });
        while done < size {
            self.transfer.check_cancelled()?;
            let n = (size - done).min(CHUNK as u64);
            chunk(self, n as usize)?;
            done += n;
            if done == n || last.elapsed().as_millis() >= 120 || done == size {
                (self.transfer.notify)(Update::Progress { done, size });
                last = Instant::now();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    fn exchange(data: &[u8], cancel: bool, collision: bool) {
        let dir = tempfile::tempdir().unwrap();
        let input = tempfile::tempdir().unwrap();
        let source = input.path().join("Résumé 東京.zip");
        fs::write(&source, data).unwrap();

        let target = dir.path().join("Résumé 東京.zip");
        if collision {
            fs::write(&target, b"original").unwrap()
        }
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();

        let address = listener.local_addr().unwrap().to_string();
        let (tx, rx) = mpsc::channel();
        let sender = thread::spawn(move || {
            let transfer = Transfer {
                notify: &|event| {
                    if let Update::Review { code, .. } = event {
                        tx.send(code).unwrap()
                    }
                },
                cancelled: &|| false,
                approved: &|| false,
            };
            transfer.send(&source, &address)
        });
        let reviewed = std::cell::Cell::new(false);
        let stop = std::cell::Cell::new(false);
        let receiver = Transfer {
            notify: &|event| match event {
                Update::Review { code, .. } => {
                    assert_eq!(code.len(), 6);
                    assert_eq!(code, rx.recv_timeout(Duration::from_secs(3)).unwrap());
                    reviewed.set(true)
                }
                Update::Progress { done, size } if done > 0 && done < size && cancel => {
                    stop.set(true)
                }
                _ => {}
            },
            cancelled: &|| stop.get(),
            approved: &|| reviewed.get(),
        };
        let result = receiver.incoming(listener.accept().unwrap().0, dir.path());
        let sent = sender.join().unwrap();
        if collision || cancel {
            assert!(result.is_err() && sent.is_err());
            if cancel {
                assert!(stop.get());
            }
            if collision {
                assert_eq!(fs::read(&target).unwrap(), b"original")
            }
            assert_eq!(
                fs::read_dir(dir.path()).unwrap().count(),
                usize::from(collision)
            );
        } else {
            assert_eq!(result.unwrap(), target);
            sent.unwrap();
            assert_eq!(fs::read(target).unwrap(), data);
        }
    }
    #[test]
    fn encrypted_transfer() {
        exchange(&vec![42; CHUNK * 2 + 13], false, false)
    }
    #[test]
    fn empty_file() {
        exchange(&[], false, false)
    }
    #[test]
    fn cancel_removes_partial() {
        exchange(&vec![33; CHUNK * 3], true, false)
    }
    #[test]
    fn no_overwrite() {
        exchange(b"new", false, true)
    }

    #[test]
    fn decline_prevents_file_data() {
        let input = tempfile::NamedTempFile::new().unwrap();
        fs::write(input.path(), b"private").unwrap();
        let output = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let sender = thread::spawn(move || {
            let transfer = Transfer {
                notify: &|event| assert!(matches!(event, Update::Review { .. })),
                cancelled: &|| false,
                approved: &|| false,
            };
            transfer.send(input.path(), &address)
        });
        let declined = std::cell::Cell::new(false);
        let receiver = Transfer {
            notify: &|event| {
                assert!(matches!(event, Update::Review { size: 7, .. }));
                declined.set(true);
            },
            cancelled: &|| declined.get(),
            approved: &|| false,
        };
        assert!(receiver
            .incoming(listener.accept().unwrap().0, output.path())
            .is_err());
        assert!(declined.get());
        assert_eq!(
            sender.join().unwrap().unwrap_err().to_string(),
            "File declined"
        );
        assert_eq!(fs::read_dir(output.path()).unwrap().count(), 0);
    }
}
