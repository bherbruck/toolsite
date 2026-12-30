//! Multiplex one UDP port over one authenticated worker stream. Each
//! direction signs frames in order. Replies must match a live flow.
use super::{MAX_MESSAGE_BYTES, MAX_REPLY_CREDIT, QUEUE, REPLY_ALLOWANCE, REPLY_RATIO, Remotes};
use crate::{
    AppState,
    content::store::PortSocket,
    platform::{
        ports,
        streams::{self, Stream},
        workers,
    },
    runtime::connections::{Limits, Registration},
};
use hmac::Mac;
use std::{
    collections::HashMap,
    io,
    net::{Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        UdpSocket,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{OwnedSemaphorePermit, Semaphore, mpsc},
    task::JoinHandle,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

struct Frame {
    flow: u64,
    peer: SocketAddr,
    bytes: Vec<u8>,
}

// u64 flow | 16-byte IP (IPv4 mapped to IPv6) | u16 port | u32 length
// followed by the datagram and its 32-byte tag.
const HEADER: usize = 30;

fn header(frame: &Frame) -> [u8; HEADER] {
    let mut out = [0; HEADER];
    out[..8].copy_from_slice(&frame.flow.to_be_bytes());
    let ip = match frame.peer {
        SocketAddr::V4(addr) => addr.ip().to_ipv6_mapped(),
        SocketAddr::V6(addr) => *addr.ip(),
    };
    out[8..24].copy_from_slice(&ip.octets());
    out[24..26].copy_from_slice(&frame.peer.port().to_be_bytes());
    out[26..].copy_from_slice(&(frame.bytes.len() as u32).to_be_bytes());
    out
}

struct Reader {
    socket: OwnedReadHalf,
    key: [u8; 32],
    direction: &'static [u8],
    next: u64,
}

impl Reader {
    async fn read(&mut self) -> io::Result<Frame> {
        let mut head = [0; HEADER];
        self.socket.read_exact(&mut head).await?;
        let len = u32::from_be_bytes(head[26..].try_into().unwrap()) as usize;
        if len > MAX_MESSAGE_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0; len];
        self.socket.read_exact(&mut bytes).await?;
        let mut tag = [0; 32];
        self.socket.read_exact(&mut tag).await?;
        streams::mac(&self.key, &[self.direction, &self.next.to_be_bytes(), &head, &bytes])
            .verify_slice(&tag)
            .map_err(|_| io::ErrorKind::InvalidData)?;
        self.next += 1;
        let ip = Ipv6Addr::from(<[u8; 16]>::try_from(&head[8..24]).unwrap()).to_canonical();
        Ok(Frame {
            flow: u64::from_be_bytes(head[..8].try_into().unwrap()),
            peer: SocketAddr::new(ip, u16::from_be_bytes(head[24..26].try_into().unwrap())),
            bytes,
        })
    }
}

struct Pending {
    frame: Frame,
    _bytes: OwnedSemaphorePermit,
    _slot: Option<OwnedSemaphorePermit>,
}

#[derive(Clone)]
struct Sender {
    tx: mpsc::Sender<Pending>,
    room: Arc<Semaphore>,
}

impl Sender {
    // A stalled worker cannot block the public socket or grow its queue.
    fn enqueue(&self, frame: Frame, slot: Option<OwnedSemaphorePermit>) -> bool {
        if frame.bytes.len() > MAX_MESSAGE_BYTES {
            return false;
        }
        let Ok(permit) = self.room.clone().try_acquire_many_owned(frame.bytes.len() as u32) else {
            return false;
        };
        self.tx
            .try_send(Pending {
                frame,
                _bytes: permit,
                _slot: slot,
            })
            .is_ok()
    }
}

struct Writer {
    socket: OwnedWriteHalf,
    key: [u8; 32],
    direction: &'static [u8],
    queue: mpsc::Receiver<Pending>,
    deadline: Duration,
}

impl Writer {
    async fn run(mut self) -> io::Result<()> {
        let mut next = 0u64;
        while let Some(item) = self.queue.recv().await {
            let head = header(&item.frame);
            let bytes = &item.frame.bytes;
            let tag = streams::mac(&self.key, &[self.direction, &next.to_be_bytes(), &head, bytes])
                .finalize()
                .into_bytes();
            timeout(self.deadline, async {
                self.socket.write_all(&head).await?;
                self.socket.write_all(bytes).await?;
                self.socket.write_all(&tag).await
            })
            .await??;
            next += 1;
        }
        Ok(())
    }
}

fn split(stream: Stream, limits: &Limits, edge: bool) -> (Sender, Writer, Reader) {
    let (read, write) = stream.socket.into_split();
    let (tx, queue) = mpsc::channel(1024);
    let room = Arc::new(Semaphore::new(limits.udp_queued_bytes.min(Semaphore::MAX_PERMITS)));
    let (out, incoming): (&[u8], &[u8]) = if edge {
        (b"request", b"reply")
    } else {
        (b"reply", b"request")
    };
    (
        Sender { tx, room },
        Writer {
            socket: write,
            key: stream.key,
            direction: out,
            queue,
            deadline: limits.tcp_send_timeout,
        },
        Reader {
            socket: read,
            key: stream.key,
            direction: incoming,
            next: 0,
        },
    )
}

#[derive(Clone)]
pub(super) struct Reply {
    pub flow: u64,
    sender: Sender,
}

impl Reply {
    pub(super) async fn closed(&self) {
        self.sender.tx.closed().await;
    }

    pub(super) fn send(&self, bytes: Vec<u8>, peer: SocketAddr) {
        self.sender.enqueue(
            Frame {
                flow: self.flow,
                peer,
                bytes,
            },
            None,
        );
    }
}

/// On EOF, drain or placement change, dropping the writer wakes all its
/// remotes. Each still runs the normal handler close event.
pub(in crate::platform) async fn serve_worker(
    state: AppState,
    stream: Stream,
    app: String,
    port: PortSocket,
    stop: CancellationToken,
) {
    let (sender, writer, mut reader) = split(stream, &state.config.connections.limits, false);
    let remotes = Remotes::default();
    let receive = async {
        while let Ok(frame) = reader.read().await {
            let reply = super::Reply::Tunnel(Reply {
                flow: frame.flow,
                sender: sender.clone(),
            });
            let _ = remotes
                .receive(&state, reply, &app, port, frame.peer, frame.bytes)
                .await;
        }
    };
    let changed = async {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if !ports::admits(&state.config, &app, port).await || !workers::accepts_stream(&state, &app).await {
                break;
            }
        }
    };
    tokio::select! {
        _ = stop.cancelled() => {},
        _ = changed => {},
        _ = receive => {},
        _ = writer.run() => {},
    }
}

struct Flow {
    id: u64,
    heard: Instant,
    credit: usize,
    slots: Arc<Semaphore>,
    _registration: Registration,
}

type Flows = Arc<Mutex<HashMap<SocketAddr, Flow>>>;

struct Link {
    sender: Sender,
    flows: Flows,
    task: JoinHandle<()>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Link {
    fn new(socket: Arc<UdpSocket>, stream: Stream, limits: &Limits) -> Self {
        let (sender, writer, mut reader) = split(stream, limits, true);
        let flows: Flows = Arc::default();
        let active = flows.clone();
        let idle = limits.udp_idle;
        let task = tokio::spawn(async move {
            let replies = async {
                while let Ok(frame) = reader.read().await {
                    {
                        let mut flows = active.lock().unwrap();
                        let Some(flow) = flows.get_mut(&frame.peer) else {
                            continue;
                        };
                        if flow.id != frame.flow || flow.heard.elapsed() >= idle || flow.credit < frame.bytes.len() {
                            continue;
                        }
                        flow.credit -= frame.bytes.len();
                    }
                    let _ = socket.send_to(&frame.bytes, frame.peer).await;
                }
            };
            let expire = async {
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let mut flows = active.lock().unwrap();
                    flows.retain(|_, flow| flow.heard.elapsed() < idle);
                    if flows.is_empty() {
                        break;
                    }
                }
            };
            tokio::select! {
                _ = replies => {},
                _ = expire => {},
                _ = writer.run() => {},
            }
            active.lock().unwrap().clear();
        });
        Self { sender, flows, task }
    }

    fn forward(&self, state: &AppState, app: &str, peer: SocketAddr, bytes: Vec<u8>) {
        let mut flows = self.flows.lock().unwrap();
        if self.sender.tx.is_closed() {
            return;
        }
        let hub = &state.config.connections;
        if flows
            .get(&peer)
            .is_some_and(|f| f.heard.elapsed() >= hub.limits.udp_idle)
        {
            flows.remove(&peer);
        }
        let flow = match flows.entry(peer) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let Ok((registration, _)) = hub.register_from(app, None, Some(peer)) else {
                    return;
                };
                entry.insert(Flow {
                    id: rand::random(),
                    heard: Instant::now(),
                    credit: REPLY_ALLOWANCE,
                    slots: Arc::new(Semaphore::new(QUEUE)),
                    _registration: registration,
                })
            }
        };
        let Ok(slot) = flow.slots.clone().try_acquire_owned() else {
            return;
        };
        let earned = REPLY_RATIO * bytes.len();
        if self.sender.enqueue(
            Frame {
                flow: flow.id,
                peer,
                bytes,
            },
            Some(slot),
        ) {
            flow.credit = (flow.credit + earned).min(MAX_REPLY_CREDIT);
            flow.heard = Instant::now();
        }
    }
}

#[derive(Default)]
pub(super) struct Edge {
    link: Option<Link>,
    retry_after: Option<Instant>,
}

impl Edge {
    /// Called after the public socket's per-IP rate check. A tunnel stays
    /// pinned until idle or disconnected. Only new packets use its successor.
    pub(super) async fn forward(
        &mut self,
        state: &AppState,
        socket: &Arc<UdpSocket>,
        app: &str,
        port: PortSocket,
        peer: SocketAddr,
        bytes: Vec<u8>,
    ) {
        if bytes.len() > state.config.connections.limits.udp_queued_bytes {
            return;
        }
        if self
            .link
            .as_ref()
            .is_some_and(|link| link.task.is_finished() || link.sender.tx.is_closed())
        {
            self.link = None;
        }
        if self.link.is_none() {
            if self.retry_after.is_some_and(|deadline| deadline > Instant::now()) {
                return;
            }
            let stream = match streams::connect(state, app, port, None).await {
                Ok(stream) => stream,
                Err(error) => {
                    self.retry_after = Some(Instant::now() + Duration::from_secs(1));
                    tracing::debug!(%app, %port, %error, "could not establish worker UDP tunnel");
                    return;
                }
            };
            self.link = Some(Link::new(socket.clone(), stream, &state.config.connections.limits));
        }
        if let Some(link) = &self.link {
            link.forward(state, app, peer, bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, platform::streams::tests::Site, runtime::connections::Hub};
    use tokio::net::TcpListener;

    async fn pair() -> (Stream, Stream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (b, _) = listener.accept().await.unwrap();
        (
            Stream {
                socket: a,
                key: [1; 32],
            },
            Stream {
                socket: b,
                key: [1; 32],
            },
        )
    }

    #[tokio::test]
    async fn flood_is_bounded_even_before_a_writer_starts() {
        let (a, b) = pair().await;
        let limits = Limits {
            udp_queued_bytes: 96,
            ..Default::default()
        };
        let (tx, writer, _) = split(a, &limits, true);
        let (_, _, mut rx) = split(b, &limits, false);
        let peer = "[fd01::10]:10000".parse().unwrap();
        for n in 0..2000 {
            let frame = Frame {
                flow: 53,
                peer,
                bytes: vec![n as u8; 32],
            };
            assert_eq!(tx.enqueue(frame, None), n < 3);
        }
        assert_eq!(tx.room.available_permits(), 0);
        let task = tokio::spawn(writer.run());
        for n in 0..3 {
            let packet = rx.read().await.unwrap();
            assert_eq!((packet.peer, packet.flow, packet.bytes), (peer, 53, vec![n; 32]));
        }
        assert_eq!(tx.room.available_permits(), 96);
        drop(tx);
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn invalid_tag_and_oversize_header_close_the_tunnel() {
        for len in [0, MAX_MESSAGE_BYTES + 1] {
            let (mut a, b) = pair().await;
            let (_, _, mut rx) = split(b, &Limits::default(), false);
            let mut bytes = [0u8; HEADER + 32];
            bytes[26..HEADER].copy_from_slice(&(len as u32).to_be_bytes());
            a.socket.write_all(&bytes).await.unwrap();
            assert_eq!(rx.read().await.err().unwrap().kind(), io::ErrorKind::InvalidData);
        }
    }

    async fn recv(socket: &UdpSocket) -> String {
        let mut bytes = [0; 256];
        let size = timeout(Duration::from_secs(90), socket.recv(&mut bytes))
            .await
            .unwrap()
            .unwrap();
        String::from_utf8(bytes[..size].to_vec()).unwrap()
    }

    #[tokio::test]
    async fn two_udp_devices_share_one_tunnel_with_separate_flows_and_a_shared_ip_limit() {
        let site = Site::new().await;
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::local(dir.path().to_owned(), "edge");
        config.connections = Arc::new(Hub::new(Limits {
            per_ip: 2,
            ..Default::default()
        }));
        let edge = AppState {
            config: Arc::new(config),
            runtime: site.state.runtime.clone(),
        };
        let public = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let link = Link::new(public.clone(), site.open(None).await, &edge.config.connections.limits);
        let mut ids = Vec::new();
        let mut devices = Vec::new();
        for n in 0..3 {
            let device = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            device.connect(public.local_addr().unwrap()).await.unwrap();
            let peer = device.local_addr().unwrap();
            link.forward(&edge, "chat", peer, b"remote\n".to_vec());
            if n < 2 {
                let id = recv(&device).await;
                assert!(id.starts_with("id:"), "{id}");
                ids.push(id);
                assert_eq!(recv(&device).await, format!("{peer}\n"));
            } else {
                assert_eq!(link.flows.lock().unwrap().len(), 2);
                assert!(
                    timeout(Duration::from_millis(100), device.recv(&mut [0; 32]))
                        .await
                        .is_err()
                );
            }
            devices.push(device);
        }
        assert_ne!(ids[0], ids[1]);
        for (n, device) in devices.iter().take(2).enumerate() {
            let data = format!("device {n}");
            link.forward(&edge, "chat", device.local_addr().unwrap(), data.clone().into_bytes());
            assert_eq!(recv(device).await, data);
        }
        site.guard.drain().await;
        timeout(Duration::from_secs(2), link.sender.tx.closed()).await.unwrap();
    }
}
