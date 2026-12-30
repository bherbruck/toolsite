//! Private stream listener for mapped TCP and UDP ports. One handshake per
//! TCP client or UDP port. Authenticate both endpoints before sending client
//! data, then keep the chosen worker for the lifetime of the connection.
//! As with worker HTTP, use a private, encrypted network for confidentiality.
use super::{ports, tcp, udp, workers};
use crate::{
    AppState,
    content::store::{PortProtocol, PortSocket},
    state::{placement::Role, runners::worker_ip},
};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::{
    io,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{OwnedSemaphorePermit, Semaphore},
    task::{JoinHandle, JoinSet},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

const HANDSHAKE: Duration = Duration::from_secs(5);
const MAX_PREAMBLE: usize = 1024;
const ACCEPT: u8 = 1;
const RESELECT: u8 = 2;

#[derive(serde::Serialize, serde::Deserialize)]
struct Preamble {
    edge: String,
    worker: String,
    sent: u64,
    app: String,
    port: PortSocket,
    // For UDP the peer is carried in each authenticated frame.
    peer: Option<SocketAddr>,
}

pub(super) struct Stream {
    pub socket: TcpStream,
    pub key: [u8; 32],
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid worker stream")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn stream_addr(http: SocketAddr) -> io::Result<SocketAddr> {
    let port = http.port().checked_add(1).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "worker streams need TOOLSITE_INTERNAL_PORT below 65535",
        )
    })?;
    Ok(SocketAddr::new(http.ip(), port))
}

pub(super) fn mac(key: &[u8; 32], fields: &[&[u8]]) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("32-byte key");
    mac.update(b"toolsite.stream.v1");
    for field in fields {
        mac.update(&(field.len() as u64).to_be_bytes());
        mac.update(field);
    }
    mac
}

fn key(state: &AppState) -> io::Result<&[u8; 32]> {
    state
        .config
        .stores
        .cluster
        .as_ref()
        .map(|cluster| &cluster.key)
        .ok_or_else(invalid)
}

fn runner_id(state: &AppState) -> io::Result<&str> {
    state
        .config
        .stores
        .runner
        .as_ref()
        .map(|r| r.id.as_str())
        .ok_or_else(invalid)
}

// Both sides contribute a fresh nonce. The worker proves its identity
// before the edge discloses the peer address. Never put the session key on
// the wire, even as a challenge response.
async fn dial(mut socket: TcpStream, key: &[u8; 32], request: &Preamble) -> io::Result<Option<Stream>> {
    socket.set_nodelay(true)?;
    let client: [u8; 32] = rand::random();
    socket.write_all(&client).await?;
    let mut server = [0; 32];
    let mut tag = [0; 32];
    socket.read_exact(&mut server).await?;
    socket.read_exact(&mut tag).await?;
    mac(key, &[b"worker", &client, &server, request.worker.as_bytes()])
        .verify_slice(&tag)
        .map_err(|_| invalid())?;
    let session = mac(key, &[b"session", &client, &server]).finalize().into_bytes().into();
    let data = serde_json::to_vec(request).map_err(|_| invalid())?;
    if data.len() > MAX_PREAMBLE {
        return Err(invalid());
    }
    socket.write_u16(data.len() as u16).await?;
    socket.write_all(&data).await?;
    socket
        .write_all(&mac(&session, &[b"edge", &data]).finalize().into_bytes())
        .await?;
    let status = socket.read_u8().await?;
    socket.read_exact(&mut tag).await?;
    mac(&session, &[b"status", &data, &[status]])
        .verify_slice(&tag)
        .map_err(|_| invalid())?;
    match status {
        ACCEPT => Ok(Some(Stream { socket, key: session })),
        RESELECT => Ok(None),
        _ => Err(invalid()),
    }
}

/// Resolve again once on an explicit placement refusal. Once the handshake
/// succeeds, transport bytes are never replayed to a replacement worker.
pub(super) async fn connect(
    state: &AppState,
    app: &str,
    port: PortSocket,
    peer: Option<SocketAddr>,
) -> io::Result<Stream> {
    for _ in 0..2 {
        let (worker, http) = timeout(HANDSHAKE, workers::stream_target(state, app))
            .await?
            .map_err(io::Error::other)?;
        let target = stream_addr(http)?;
        let socket = timeout(Duration::from_secs(2), TcpStream::connect(target)).await??;
        let request = Preamble {
            edge: runner_id(state)?.to_owned(),
            worker,
            sent: now(),
            app: app.to_owned(),
            port,
            peer,
        };
        if let Some(stream) = timeout(HANDSHAKE, dial(socket, key(state)?, &request)).await?? {
            return Ok(stream);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::ConnectionRefused,
        "worker declined placement",
    ))
}

async fn authenticate(mut socket: TcpStream, key: &[u8; 32], worker: &str) -> io::Result<(Stream, Preamble, Vec<u8>)> {
    socket.set_nodelay(true)?;
    let mut client = [0; 32];
    socket.read_exact(&mut client).await?;
    let server: [u8; 32] = rand::random();
    socket.write_all(&server).await?;
    socket
        .write_all(
            &mac(key, &[b"worker", &client, &server, worker.as_bytes()])
                .finalize()
                .into_bytes(),
        )
        .await?;
    let session = mac(key, &[b"session", &client, &server]).finalize().into_bytes().into();
    let len = socket.read_u16().await? as usize;
    if len > MAX_PREAMBLE {
        return Err(invalid());
    }
    let mut data = vec![0; len];
    socket.read_exact(&mut data).await?;
    let mut tag = [0; 32];
    socket.read_exact(&mut tag).await?;
    mac(&session, &[b"edge", &data])
        .verify_slice(&tag)
        .map_err(|_| invalid())?;
    let request: Preamble = serde_json::from_slice(&data).map_err(|_| invalid())?;
    if request.sent.abs_diff(now()) > 30
        || request.worker != worker
        || request.edge.is_empty()
        || (request.port.protocol == PortProtocol::Tcp) != request.peer.is_some()
    {
        return Err(invalid());
    }
    Ok((Stream { socket, key: session }, request, data))
}

async fn confirm(stream: &mut Stream, data: &[u8], status: u8) -> io::Result<()> {
    stream.socket.write_u8(status).await?;
    stream
        .socket
        .write_all(&mac(&stream.key, &[b"status", data, &[status]]).finalize().into_bytes())
        .await
}

async fn handle(
    state: AppState,
    socket: TcpStream,
    permit: OwnedSemaphorePermit,
    stop: CancellationToken,
) -> io::Result<()> {
    let handshake = async {
        let (mut stream, request, data) = authenticate(socket, key(&state)?, runner_id(&state)?).await?;
        let allowed = ports::admits(&state.config, &request.app, request.port).await
            && workers::accepts_stream(&state, &request.app).await;
        confirm(&mut stream, &data, if allowed { ACCEPT } else { RESELECT }).await?;
        Ok::<_, io::Error>(allowed.then_some((stream, request)))
    };
    let ready = tokio::select! {
        _ = stop.cancelled() => return Ok(()),
        result = timeout(HANDSHAKE, handshake) => result??,
    };
    drop(permit);
    let Some((stream, request)) = ready else { return Ok(()) };
    match request.peer {
        Some(peer) => tcp::accept(state, stream.socket, peer, request.app, request.port).await,
        None => udp::serve_worker(state, stream, request.app, request.port, stop).await,
    }
    Ok(())
}

pub struct WorkerStreams {
    stop: CancellationToken,
    task: Option<JoinHandle<()>>,
}

impl WorkerStreams {
    pub fn stop_token(&self) -> CancellationToken {
        self.stop.clone()
    }

    /// Stop accepting immediately. Existing TCP sessions can finish until
    /// the drain deadline. Long-lived UDP tunnels reconnect on another pod.
    pub async fn drain(mut self) {
        self.stop.cancel();
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for WorkerStreams {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

/// Bind before publishing the worker in the registry. Only the private
/// stream port is bound here, never the individual public app ports.
pub async fn listen_worker(state: AppState, http: SocketAddr) -> io::Result<WorkerStreams> {
    let stop = CancellationToken::new();
    let mut guard = WorkerStreams {
        stop: stop.clone(),
        task: None,
    };
    if state.config.ports.mappings.is_empty() {
        return Ok(guard);
    }
    match state.config.stores.role {
        Role::Edge | Role::ControlEdge => {
            // Public listeners stop on cluster drain. Keep the gateway alive
            // for the TCP splices that still hold edge admission slots.
            let cluster = state.config.stores.cluster.clone().ok_or_else(invalid)?;
            guard.task = Some(tokio::spawn(async move {
                stop.cancelled().await;
                cluster.drain();
                let config = state.config;
                let _ = timeout(Duration::from_secs(10), async {
                    while config
                        .ports
                        .mappings
                        .iter()
                        .any(|m| config.connections.open(&m.app) > 0)
                    {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                })
                .await;
            }));
            return Ok(guard);
        }
        Role::Worker => {}
        _ => return Ok(guard),
    }
    let runner = state.config.stores.runner.as_ref().ok_or_else(invalid)?;
    let ip = worker_ip(runner.address.as_deref().ok_or_else(invalid)?).map_err(io::Error::other)?;
    if SocketAddr::new(ip, runner.internal_port) != http {
        return Err(invalid());
    }
    let address = stream_addr(http)?;
    let listener = TcpListener::bind(address).await?;
    tracing::info!(%address, "listening for authenticated worker streams");
    guard.task = Some(tokio::spawn(async move {
        let slots = Arc::new(Semaphore::new(128));
        let mut tasks = JoinSet::new();
        loop {
            tokio::select! {
                biased;
                _ = stop.cancelled() => break,
                Some(_) = tasks.join_next(), if !tasks.is_empty() => {},
                accepted = listener.accept() => {
                    let Ok((socket, peer)) = accepted else {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    };
                    let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
                    let (state, stop) = (state.clone(), stop.clone());
                    tasks.spawn(async move {
                        if let Err(error) = handle(state, socket, permit, stop).await {
                            tracing::debug!(%peer, %error, "worker stream closed");
                        }
                    });
                }
            }
        }
        drop(listener);
        // Dropping the JoinSet after this grace period closes remaining streams.
        let _ = timeout(Duration::from_secs(10), async {
            while tasks.join_next().await.is_some() {}
        })
        .await;
    }));
    Ok(guard)
}

#[cfg(test)]
pub(super) mod tests;
