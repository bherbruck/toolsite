//! Real loopback listeners and the connection fixture, without a registry.
//! The Postgres integration test additionally exercises worker discovery.
use super::*;
use crate::{
    Config,
    runtime::wasm::Runtime,
    state::{Backend, Stores, runners::Runner},
};
use tokio::io::{AsyncBufReadExt, BufReader};

const TEST_KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

pub(in crate::platform) struct Site {
    _dir: tempfile::TempDir,
    pub state: AppState,
    pub guard: WorkerStreams,
    pub addr: SocketAddr,
}

impl Site {
    pub(in crate::platform) async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::local(dir.path().to_owned(), "test");
        config.ports.mappings = ports::parse("7777=chat,5514/udp=chat").unwrap();
        let app = dir.path().join("chat");
        std::fs::create_dir(&app).unwrap();
        std::fs::write(
            app.join("handler.wasm"),
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/handler.wasm")),
        )
        .unwrap();
        std::fs::write(app.join("index.html"), "chat").unwrap();
        let mapped = config.ports.mappings.iter().map(|m| m.socket).collect();
        crate::content::catalog::update_meta_blocking(&config, "chat", move |meta| {
            meta.ports = mapped;
            Ok(())
        })
        .unwrap();
        let reserved = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = reserved.local_addr().unwrap();
        let http = SocketAddr::new(addr.ip(), addr.port() - 1);
        let runner = Arc::new(Runner::new(
            Role::Worker.labels(),
            "default",
            Some(addr.ip().to_string()),
            http.port(),
        ));
        config.stores = Stores::new(Backend::Files, Some(runner), Some(TEST_KEY)).unwrap();
        let state = AppState {
            config: Arc::new(config),
            runtime: Runtime::new().unwrap(),
        };
        drop(reserved);
        let guard = listen_worker(state.clone(), http).await.unwrap();
        Self {
            _dir: dir,
            state,
            guard,
            addr,
        }
    }

    fn request(&self, peer: Option<SocketAddr>) -> Preamble {
        Preamble {
            edge: "test-edge".into(),
            worker: runner_id(&self.state).unwrap().to_owned(),
            sent: now(),
            app: "chat".into(),
            port: self.state.config.ports.mappings[usize::from(peer.is_none())].socket,
            peer,
        }
    }

    pub(in crate::platform) async fn open(&self, peer: Option<SocketAddr>) -> Stream {
        let socket = TcpStream::connect(self.addr).await.unwrap();
        dial(socket, key(&self.state).unwrap(), &self.request(peer))
            .await
            .unwrap()
            .unwrap()
    }
}

#[tokio::test]
async fn only_fresh_matching_preambles_for_mapped_apps_are_admitted() {
    let site = Site::new().await;
    let peer = Some("192.0.2.2:8888".parse().unwrap());
    let try_request = |request: Preamble, key: [u8; 32]| async move {
        let socket = TcpStream::connect(site.addr).await.unwrap();
        dial(socket, &key, &request).await
    };
    let expected = *key(&site.state).unwrap();
    assert!(try_request(site.request(peer), [1; 32]).await.is_err());
    let mut stale = site.request(peer);
    stale.sent -= 60;
    assert!(try_request(stale, expected).await.is_err());
    let mut wrong_id = site.request(peer);
    wrong_id.worker.push('x');
    assert!(try_request(wrong_id, expected).await.is_err());
    let mut invalid_peer = site.request(peer);
    invalid_peer.peer = None;
    assert!(try_request(invalid_peer, expected).await.is_err());
    let mut unmapped = site.request(peer);
    unmapped.port.port += 1;
    assert!(try_request(unmapped, expected).await.unwrap().is_none());
    assert_eq!(site.state.config.connections.open("chat"), 0);
    assert!(stream_addr("127.0.0.1:65535".parse().unwrap()).is_err());
    site.guard.drain().await;
}

#[tokio::test]
async fn tcp_splice_preserves_peer_and_finishes_in_flight_work_on_drain() {
    let site = Site::new().await;
    let public = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut device = BufReader::new(TcpStream::connect(public.local_addr().unwrap()).await.unwrap());
    let (edge, peer) = public.accept().await.unwrap();
    let worker = site.open(Some(peer)).await;
    let relay = tokio::spawn(tcp::splice(
        edge,
        worker.socket,
        Duration::from_secs(90),
        Duration::from_secs(5),
    ));
    let mut greeting = String::new();
    timeout(Duration::from_secs(90), device.read_line(&mut greeting))
        .await
        .unwrap()
        .unwrap();
    assert!(greeting.starts_with("id:"), "{greeting}");
    site.guard.stop_token().cancel();
    let address = site.addr;
    let draining = tokio::spawn(site.guard.drain());
    device.get_mut().write_all(b"remote\n").await.unwrap();
    let mut remote = String::new();
    timeout(Duration::from_secs(5), device.read_line(&mut remote))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(remote.trim(), peer.to_string());
    drop(device);
    timeout(Duration::from_secs(5), relay).await.unwrap().unwrap();
    timeout(Duration::from_secs(5), draining).await.unwrap().unwrap();
    assert!(TcpStream::connect(address).await.is_err());
}
