//! Optional Redis Pub/Sub transport. Only the RESP2 shapes used by AUTH,
//! SUBSCRIBE, PING and PUBLISH are accepted. Bound every frame and avoid
//! logging connection strings, credentials, payloads or server responses.
use super::{QUEUE, WAIT};
use std::{
    io::{Error, ErrorKind, Result},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
    sync::mpsc,
    time::timeout,
};
use tokio_postgres::tls::{MakeTlsConnect, TlsConnect};
use tokio_postgres_rustls::MakeRustlsConnect;
use url::Url;

trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<S: AsyncRead + AsyncWrite + Send + Unpin> Stream for S {}
type Connection = BufReader<Box<dyn Stream>>;

pub(super) struct Redis {
    host: String,
    port: u16,
    auth: Option<(String, String)>,
    tls: Option<MakeRustlsConnect>,
    channel: String,
}

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidData, "unexpected Redis response")
}

impl Redis {
    pub(super) fn parse(raw: &str, key: &[u8; 32]) -> Result<Self> {
        let url = Url::parse(raw).map_err(|_| invalid())?;
        // Pub/Sub is not scoped by logical database number. Use a distinct
        // channel for each site even when several installations share Redis.
        let db = url.path().trim_start_matches('/');
        if (!db.is_empty() && db.parse::<u32>().is_err())
            || Url::query(&url).is_some()
            || url.fragment().is_some()
        {
            return Err(invalid());
        }
        let tls = match url.scheme() {
            "redis" => None,
            "rediss" => {
                let roots = rustls::RootCertStore::from_iter(
                    webpki_roots::TLS_SERVER_ROOTS.iter().cloned(),
                );
                let cfg = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
                    rustls::crypto::ring::default_provider(),
                ))
                .with_safe_default_protocol_versions()
                .map_err(|_| invalid())?
                .with_root_certificates(roots)
                .with_no_client_auth();
                Some(MakeRustlsConnect::new(cfg))
            }
            _ => return Err(invalid()),
        };
        let decode = |s: &str| {
            urlencoding::decode(s)
                .map(|v| v.into_owned())
                .map_err(|_| invalid())
        };
        let auth = match url.password() {
            Some(password) => Some((decode(url.username())?, decode(password)?)),
            None if url.username().is_empty() => None,
            None => return Err(invalid()),
        };
        Ok(Self {
            host: url
                .host()
                .ok_or_else(invalid)?
                .to_string()
                .trim_matches(['[', ']'])
                .to_owned(),
            port: url.port().unwrap_or(6379),
            auth,
            tls,
            channel: format!(
                "toolsite:{}",
                data_encoding::HEXLOWER
                    .encode(&crate::seal::derive(key, "redis runner channel")[..16])
            ),
        })
    }

    async fn connect(&self) -> Result<Connection> {
        let socket = TcpStream::connect((self.host.as_str(), self.port)).await?;
        socket.set_nodelay(true)?;
        let stream: Box<dyn Stream> = if let Some(mut tls) = self.tls.clone() {
            // This adapter is a generic tokio-rustls connector. It does
            // only a TLS handshake, with no database protocol negotiation.
            let connector =
                MakeTlsConnect::<TcpStream>::make_tls_connect(&mut tls, &self.host).unwrap();
            Box::new(connector.connect(socket).await?)
        } else {
            Box::new(socket)
        };
        let mut conn = BufReader::new(stream);
        if let Some((user, pass)) = &self.auth {
            if user.is_empty() {
                command(&mut conn, &["AUTH", pass]).await?;
            } else {
                command(&mut conn, &["AUTH", user, pass]).await?;
            }
            if line(&mut conn).await? != "+OK" {
                return Err(invalid());
            }
        }
        Ok(conn)
    }

    pub(super) async fn subscribe(&self) -> Result<mpsc::Receiver<String>> {
        let mut conn = self.connect().await?;
        command(&mut conn, &["SUBSCRIBE", &self.channel]).await?;
        if line(&mut conn).await? != "*3"
            || bulk(&mut conn).await? != "subscribe"
            || bulk(&mut conn).await? != self.channel
            || line(&mut conn).await? != ":1"
        {
            return Err(invalid());
        }
        let channel = self.channel.clone();
        let (tx, rx) = mpsc::channel(QUEUE);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = tx.closed() => break,
                    packet = next(&mut conn, &channel) => match packet {
                        Ok(Some(packet)) => if tx.send(packet).await.is_err() { break; },
                        Ok(None) => (),
                        Err(_) => break,
                    }
                }
            }
        });
        Ok(rx)
    }
}

#[derive(Default)]
pub(super) struct Publisher(Option<Connection>);

impl Publisher {
    pub(super) async fn send(&mut self, redis: &Redis, packet: &str) -> Result<()> {
        // Discard the connection on error or cancellation, so no old
        // acknowledgement can be mistaken for a later publish.
        let mut conn = match self.0.take() {
            Some(conn) => conn,
            None => redis.connect().await?,
        };
        command(&mut conn, &["PUBLISH", &redis.channel, packet]).await?;
        line(&mut conn)
            .await?
            .strip_prefix(':')
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or_else(invalid)?;
        self.0 = Some(conn);
        Ok(())
    }
}

async fn command(conn: &mut Connection, args: &[&str]) -> Result<()> {
    let mut out = format!("*{}\r\n", args.len());
    for arg in args {
        out.push('$');
        out.push_str(&format!("{}\r\n{}\r\n", arg.len(), arg));
    }
    conn.write_all(out.as_bytes()).await?;
    conn.flush().await
}

async fn line(conn: &mut Connection) -> Result<String> {
    let mut bytes = Vec::new();
    for _ in 0..64 {
        let b = conn.read_u8().await?;
        if b == b'\r' {
            if conn.read_u8().await? != b'\n' {
                return Err(invalid());
            }
            return String::from_utf8(bytes).map_err(|_| invalid());
        }
        bytes.push(b);
    }
    Err(invalid())
}

async fn bulk(conn: &mut Connection) -> Result<String> {
    let n = line(conn)
        .await?
        .strip_prefix('$')
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&n| n <= 1_048_576)
        .ok_or_else(invalid)?;
    let mut bytes = vec![0; n];
    conn.read_exact(&mut bytes).await?;
    if conn.read_u16().await? != 0x0d0a {
        return Err(invalid());
    }
    String::from_utf8(bytes).map_err(|_| invalid())
}

async fn next(conn: &mut Connection, channel: &str) -> Result<Option<String>> {
    if timeout(Duration::from_secs(15), conn.fill_buf())
        .await
        .is_err()
    {
        timeout(WAIT, command(conn, &["PING"])).await??;
    }
    timeout(WAIT, async {
        match line(conn).await?.as_str() {
            "*2" if bulk(conn).await? == "pong" && bulk(conn).await?.is_empty() => Ok(None),
            "*3" if bulk(conn).await? == "message" && bulk(conn).await? == channel => {
                Ok(Some(bulk(conn).await?))
            }
            _ => Err(invalid()),
        }
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_redis_credentials_and_scope_channels_by_site() {
        let tls =
            Redis::parse("rediss://default:test%3Apass@example.org:6380/0", &[1; 32]).unwrap();
        assert!(tls.tls.is_some());
        assert_eq!(tls.port, 6380);
        assert_eq!(tls.auth.unwrap().1, "test:pass");
        let other = Redis::parse("redis://localhost", &[2; 32]).unwrap();
        assert_ne!(tls.channel, other.channel);
        assert!(Redis::parse("http://localhost", &[2; 32]).is_err());
    }

    #[tokio::test]
    #[ignore = "set TOOLSITE_TEST_REDIS_URL to a disposable Redis instance"]
    async fn redis_receives_exact_pubsub_frames() {
        let redis =
            Redis::parse(&std::env::var("TOOLSITE_TEST_REDIS_URL").unwrap(), &[1; 32]).unwrap();
        let mut rx = redis.subscribe().await.unwrap();
        let mut publisher = Publisher::default();
        for packet in ["hello".to_string(), "A".repeat(300_000)] {
            publisher.send(&redis, &packet).await.unwrap();
            assert_eq!(timeout(WAIT, rx.recv()).await.unwrap().unwrap(), packet);
        }
    }
}
