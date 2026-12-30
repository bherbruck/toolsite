//! End to end with a real discovery registry and shared bucket. Run via
//! scripts/test-postgres.sh. The two processes have separate app directories,
//! hubs and Wasm runtimes. The edge only sees the worker via discovery.
mod common;

use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream, UdpSocket},
    time::timeout,
};
use toolsite::{
    AppState, Config, build_router,
    content::catalog,
    platform::{ports, streams, workers::Role},
    runtime::{
        connections::{Hub, Limits},
        wasm::Runtime,
    },
    state::{Backend, Stores, runners::Runner},
};

const HANDLER: &[u8] = include_bytes!("fixtures/handler.wasm");

async fn next_datagram(socket: &UdpSocket) -> String {
    let mut bytes = [0; 512];
    let size = timeout(Duration::from_secs(10), socket.recv(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8(bytes[..size].to_vec()).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "scripts/test-postgres.sh supplies a disposable Postgres and bucket"]
async fn mapped_tcp_and_udp_cross_the_edge_on_postgres() {
    let database = common::Database::new().await;
    let local = "127.0.0.1:0";
    let (http, reserved) = loop {
        let listener = TcpListener::bind(local).await.unwrap();
        let addr = listener.local_addr().unwrap();
        if let Some(port) = addr.port().checked_add(1)
            && let Ok(streams) = TcpListener::bind((addr.ip(), port)).await
        {
            break (listener, streams);
        }
    };
    let address = http.local_addr().unwrap();
    let tcp = TcpListener::bind(local).await.unwrap();
    let udp = UdpSocket::bind(local).await.unwrap();
    let t = tcp.local_addr().unwrap();
    let u = udp.local_addr().unwrap();
    let mappings = ports::parse(&format!("{}=chat,{}/udp=chat", t.port(), u.port())).unwrap();
    let here = tempfile::tempdir().unwrap();
    let there = tempfile::tempdir().unwrap();
    let runner = |role: Role, dir: &tempfile::TempDir| {
        let runner = Arc::new(Runner::new(
            role.labels(),
            "default",
            Some(address.ip().to_string()),
            address.port(),
        ));
        AppState {
            config: Arc::new(Config {
                stores: Stores::new(
                    Backend::Postgres(database.postgres.clone()),
                    Some(runner),
                    Some(&common::secret_key()),
                )
                .unwrap(),
                ports: ports::PortMap {
                    bind: address.ip(),
                    mappings: mappings.clone(),
                },
                connections: Arc::new(Hub::new(Limits {
                    udp_per_second: if role == Role::Edge { 1 } else { 100 },
                    per_ip: if role == Role::Edge { 1 } else { 50 },
                    ..Default::default()
                })),
                blobs: database.blobs(),
                ..Config::local(dir.path().to_owned(), "test")
            }),
            runtime: Runtime::new().unwrap(),
        }
    };
    let edge = runner(Role::Edge, &here);
    let worker = runner(Role::Worker, &there);
    common::publish(&edge.config, "chat/index.html", "chat");
    common::publish(&edge.config, "chat/handler.wasm", HANDLER);
    catalog::update_meta(&edge.config, "chat", |meta| {
        meta.ports = mappings.iter().map(|m| m.socket).collect();
        Ok(())
    })
    .await
    .unwrap();
    assert!(
        ports::listen(worker.config.clone(), worker.runtime.clone())
            .await
            .unwrap()
            .is_empty()
    );
    drop(reserved);
    let guard = streams::listen_worker(worker.clone(), address).await.unwrap();
    let registry = worker.config.stores.runner.as_ref().unwrap();
    registry.register(&database.postgres.pool).await.unwrap();
    let app = build_router(worker.config.clone(), worker.runtime.clone());
    let service = tokio::spawn(async move {
        axum::serve(http, app.into_make_service_with_connect_info::<SocketAddr>())
            .await
            .unwrap();
    });
    drop((tcp, udp));
    ports::listen(edge.config.clone(), edge.runtime.clone()).await.unwrap();

    let mut device = BufReader::new(TcpStream::connect(t).await.unwrap());
    let mut line = String::new();
    timeout(Duration::from_secs(90), device.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    assert!(line.starts_with("id:"), "{line}");
    line.clear();
    device.get_mut().write_all(b"remote\n").await.unwrap();
    timeout(Duration::from_secs(5), device.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(line.trim(), device.get_ref().local_addr().unwrap().to_string());
    // Only the edge has a one-connection IP ceiling.
    let mut second = TcpStream::connect(t).await.unwrap();
    let result = timeout(Duration::from_secs(2), second.read(&mut [0; 64]))
        .await
        .unwrap();
    assert!(matches!(result, Ok(0) | Err(_)));
    drop(device);
    timeout(Duration::from_secs(5), async {
        while edge.config.connections.open("chat") != 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();

    // Refresh after a potentially slow Wasm compile on a debug runner.
    registry.beat(&database.postgres.pool).await.unwrap();
    let client = UdpSocket::bind(local).await.unwrap();
    client.connect(u).await.unwrap();
    client.send(b"remote\n").await.unwrap();
    assert!(next_datagram(&client).await.starts_with("id:"));
    assert_eq!(
        next_datagram(&client).await,
        format!("{}\n", client.local_addr().unwrap())
    );
    // Start a fresh rate window after tunnel establishment.
    tokio::time::sleep(Duration::from_millis(1050)).await;
    client.send(b"within rate").await.unwrap();
    client.send(b"past rate").await.unwrap();
    assert_eq!(next_datagram(&client).await, "within rate");
    assert!(
        timeout(Duration::from_millis(150), client.recv(&mut [0; 128]))
            .await
            .is_err()
    );
    edge.config.stores.cluster.as_ref().unwrap().drain();
    guard.drain().await;
    registry.leave(&database.postgres.pool).await;
    service.abort();
    database.drop().await;
}
