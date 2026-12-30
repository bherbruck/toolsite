//! Best-effort runner events. A socket belongs to one runner. Directed
//! operations wait for that holder's result, while topic delivery returns
//! the local count immediately. A timeout never causes an operation to be
//! sent a second time. The file backend keeps using the in-process Hub.
mod redis;
use super::{Backend, pg::Postgres};
use crate::{
    Config,
    content::slug::random_token,
    runtime::connections::{Hub, Message},
    seal,
};
use data_encoding::HEXLOWER;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak, mpsc as sync},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{broadcast, mpsc},
    time::{sleep, timeout},
};
use tokio_postgres::{AsyncMessage, Client};

// Keep the literal LISTEN statement below in sync with this notification channel.
const CHANNEL: &str = "toolsite_bus_v1";
const WAIT: Duration = Duration::from_secs(5);
const QUEUE: usize = 128;
const MAX_AGE: u64 = 30;
type ResultValue = Result<Option<String>, String>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Operation {
    Send(Message),
    Close,
    Subscribe(String),
    Unsubscribe(String),
    Remote,
    Get(String),
    Set(String, Option<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Event {
    AppChanged {
        app: String,
        generation: Option<u64>,
        hidden: bool,
        removed: bool,
        stop: bool,
    },
    JobsChanged {
        app: String,
    },
    TopicPublish {
        app: String,
        topic: String,
        message: Message,
    },
    ConnectionOp {
        app: String,
        conn: String,
        request: String,
        op: Operation,
    },
    Reply {
        target: String,
        request: String,
        result: ResultValue,
    },
}

pub struct Bus {
    pub(crate) id: String,
    events: broadcast::Sender<Event>,
    outgoing: Option<mpsc::Sender<Event>>,
    pending: Mutex<HashMap<String, sync::SyncSender<ResultValue>>>,
}

impl Bus {
    pub fn memory() -> Self {
        Self {
            id: random_token(12),
            events: broadcast::channel(QUEUE).0,
            outgoing: None,
            pending: Mutex::new(HashMap::new()),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// The initiating hub already applied the event locally. Each runner
    /// ignores its own notifications, avoiding duplicate delivery.
    pub fn publish(&self, event: Event) -> Result<(), String> {
        if self.events.receiver_count() > 0 {
            let _ = self.events.send(event.clone());
        }
        if let Some(tx) = &self.outgoing {
            // Keep room for app retractions and replies even when socket
            // traffic alone would fill the whole queue.
            let permit = tx
                .try_reserve()
                .map_err(|_| "runner event queue unavailable")?;
            if tx.capacity() < 16
                && matches!(
                    &event,
                    Event::TopicPublish { .. } | Event::ConnectionOp { .. }
                )
            {
                return Err("runner event queue busy".into());
            }
            permit.send(event);
        }
        Ok(())
    }

    pub(crate) fn invalidate(&self, event: Event) {
        if let Err(why) = self.publish(event) {
            tracing::warn!(%why, "runner invalidation not sent");
        }
    }

    /// Connection calls originate on blocking Wasm host threads. Never wait
    /// with the hub or pending-map mutex held, including on a timeout.
    pub(crate) fn call(&self, app: &str, conn: &str, op: Operation) -> ResultValue {
        let request = random_token(32);
        let (tx, rx) = sync::sync_channel(1);
        {
            let mut pending = self.pending.lock().unwrap();
            if pending.len() >= QUEUE {
                return Err("too many outstanding connection requests".into());
            }
            pending.insert(request.clone(), tx);
        }
        let result = self
            .publish(Event::ConnectionOp {
                app: app.into(),
                conn: conn.into(),
                request: request.clone(),
                op,
            })
            .and_then(|()| {
                rx.recv_timeout(WAIT)
                    .map_err(|_| "connection runner unavailable".to_string())?
            });
        self.pending.lock().unwrap().remove(&request);
        result
    }

    fn receive(&self, site: &Config, source: &str, event: Event) {
        if self.events.receiver_count() > 0 {
            let _ = self.events.send(event.clone());
        }
        let hub = &site.connections;
        match event {
            Event::AppChanged {
                app,
                hidden,
                removed,
                stop,
                ..
            } => {
                if hidden || removed {
                    hub.close_app_local(&app);
                }
                if hidden || removed || stop {
                    site.residents.stop(&app);
                }
            }
            Event::JobsChanged { .. } => site.jobs.changed(),
            Event::TopicPublish {
                app,
                topic,
                message,
            } => {
                let _ = hub.publish_local(&app, &topic, message, None);
            }
            Event::ConnectionOp {
                app,
                conn,
                request,
                op,
            } => {
                if !conn
                    .split_once('.')
                    .is_some_and(|(runner, _)| runner == self.id)
                {
                    return;
                }
                let result = apply(hub, &app, &conn, op);
                let _ = self.publish(Event::Reply {
                    target: source.into(),
                    request,
                    result,
                });
            }
            Event::Reply {
                target,
                request,
                result,
            } => {
                if target == self.id
                    && let Some(reply) = self.pending.lock().unwrap().remove(&request)
                {
                    let _ = reply.try_send(result);
                }
            }
        }
    }
}

fn apply(hub: &Hub, app: &str, id: &str, op: Operation) -> ResultValue {
    match op {
        Operation::Send(message) => hub.send(app, id, message, None)?,
        Operation::Close => hub.close(app, id, None)?,
        Operation::Subscribe(topic) => hub.subscribe(app, id, &topic)?,
        Operation::Unsubscribe(topic) => hub.unsubscribe(app, id, &topic)?,
        Operation::Remote => return Ok(hub.remote(app, id)),
        Operation::Get(key) => return Ok(hub.state_get(app, id, &key)),
        Operation::Set(key, value) => hub.state_set(app, id, &key, value)?,
    }
    Ok(None)
}

pub fn jobs_changed(config: &Config, app: &str) {
    if let Some(bus) = config.connections.bus.get() {
        bus.invalidate(Event::JobsChanged { app: app.into() });
    }
}

pub fn app_changed(config: &Config, app: &str, generation: Option<u64>, stop: bool) {
    if let Some(bus) = config.connections.bus.get() {
        bus.invalidate(Event::AppChanged {
            app: app.into(),
            generation,
            hidden: false,
            removed: false,
            stop,
        });
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Database roles can listen to or notify any channel. Encrypt both inline
// and spilled events, then authenticate the entire envelope before issuing
// a spill lookup. The signed digest binds the exact spilled ciphertext.
struct Keys {
    auth: [u8; 32],
    encryption: [u8; 32],
}

impl Keys {
    fn new(key: &[u8; 32]) -> Self {
        Self {
            auth: seal::derive(key, "notification authentication"),
            encryption: seal::derive(key, "notification encryption"),
        }
    }

    fn mac(&self, body: &str) -> Hmac<Sha256> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.auth).unwrap();
        mac.update(body.as_bytes());
        mac
    }

    fn sign(&self, id: &str, sequence: u64, payload: &str) -> String {
        let body = format!("{id}:{sequence}:{}:{payload}", now());
        let signature = HEXLOWER.encode(&self.mac(&body).finalize().into_bytes());
        format!("{signature}:{body}")
    }

    fn verify<'a>(&self, text: &'a str) -> Option<(&'a str, u64, &'a str)> {
        let (signature, body) = text.split_once(':')?;
        let tag = HEXLOWER.decode(signature.as_bytes()).ok()?;
        self.mac(body).verify_slice(&tag).ok()?;
        let mut fields = body.splitn(4, ':');
        let id = fields.next()?;
        let sequence = fields.next()?.parse().ok()?;
        if now().abs_diff(fields.next()?.parse().ok()?) > MAX_AGE {
            return None;
        }
        Some((id, sequence, fields.next()?))
    }

    async fn send(
        &self,
        pg: &Postgres,
        id: &str,
        sequence: u64,
        event: Event,
        redis: Option<&redis::Redis>,
        publisher: &mut redis::Publisher,
    ) -> Result<(), String> {
        let json = serde_json::to_string(&event).map_err(|_| "serialization failed")?;
        let sealed = seal::seal_with(&self.encryption, &json)?;
        if let Some(redis) = redis {
            return publisher
                .send(redis, &self.sign(id, sequence, &sealed))
                .await
                .map_err(|_| "Redis publish failed".to_string());
        }
        let client = pg.pool.get().await.map_err(|_| "no database connection")?;
        let packet = if sealed.len() > 6000 {
            let digest = HEXLOWER.encode(&Sha256::digest(sealed.as_bytes()));
            client
                .execute(
                    "INSERT INTO state.bus_spill(id,payload) VALUES($1,$2)",
                    &[&digest, &sealed.as_bytes()],
                )
                .await
                .map_err(|_| "spill write failed")?;
            self.sign(id, sequence, &format!("!{digest}"))
        } else {
            self.sign(id, sequence, &sealed)
        };
        client
            .execute("SELECT pg_notify($1,$2)", &[&CHANNEL, &packet])
            .await
            .map_err(|_| "notification failed")?;
        Ok(())
    }

    async fn decode(&self, pg: &Postgres, payload: &str) -> Option<Event> {
        let spilled;
        let encrypted = if let Some(digest) = payload.strip_prefix('!') {
            let client = pg.pool.get().await.ok()?;
            let row = client
                .query_opt(
                    "SELECT payload FROM state.bus_spill WHERE id=$1 AND expires_at > now()",
                    &[&digest],
                )
                .await
                .ok()??;
            spilled = row.get::<_, Vec<u8>>(0);
            if HEXLOWER.encode(&Sha256::digest(&spilled)) != digest {
                return None;
            }
            std::str::from_utf8(&spilled).ok()?
        } else {
            payload
        };
        serde_json::from_str(&seal::open_with(&self.encryption, encrypted)?).ok()
    }
}

struct Listener {
    client: Option<Client>,
    notifications: mpsc::Receiver<String>,
}

async fn listen(pg: &Postgres, redis: Option<&redis::Redis>) -> Result<Listener, String> {
    if let Some(redis) = redis {
        let notifications = redis
            .subscribe()
            .await
            .map_err(|_| "could not subscribe to Redis runner channel")?;
        return Ok(Listener {
            client: None,
            notifications,
        });
    }
    let (config, tls) = &pg.listener;
    let (client, mut connection) = config
        .connect(tls.clone())
        .await
        .map_err(|_| "could not connect runner bus")?;
    let (tx, notifications) = mpsc::channel(QUEUE);
    tokio::spawn(async move {
        while let Some(Ok(message)) = std::future::poll_fn(|cx| connection.poll_message(cx)).await {
            if let AsyncMessage::Notification(note) = message
                && note.channel() == CHANNEL
                && tx.send(note.payload().to_owned()).await.is_err()
            {
                break;
            }
        }
    });
    client
        .batch_execute("LISTEN toolsite_bus_v1")
        .await
        .map_err(|_| "could not listen on runner bus")?;
    Ok(Listener {
        client: Some(client),
        notifications,
    })
}

async fn follow(
    site: Weak<Config>,
    pg: Arc<Postgres>,
    keys: Arc<Keys>,
    redis: Option<Arc<redis::Redis>>,
    mut listener: Listener,
) {
    let mut seen = HashMap::<String, (u64, u64)>::new();
    let mut maintenance = tokio::time::interval(Duration::from_secs(15));
    loop {
        let packet = tokio::select! {
            packet = listener.notifications.recv() => packet,
            _ = maintenance.tick() => {
                if site.strong_count() == 0 { return; }
                seen.retain(|_, (_, at)| now().saturating_sub(*at) <= MAX_AGE * 2);
                let Some(client) = &listener.client else { continue };
                let clean = client.execute("DELETE FROM state.bus_spill WHERE expires_at <= now()", &[]);
                if matches!(timeout(WAIT, clean).await, Ok(Ok(_))) { continue; }
                None
            }
        };
        let Some(packet) = packet else {
            tracing::warn!("runner listener disconnected; reconnecting");
            if let Some(config) = site.upgrade() {
                config.connections.disconnect_all();
            }
            drop(listener);
            loop {
                if site.strong_count() == 0 {
                    return;
                }
                sleep(Duration::from_secs(1)).await;
                if let Ok(Ok(new)) = timeout(WAIT, listen(&pg, redis.as_deref())).await {
                    listener = new;
                    break;
                }
            }
            // A gap may have hidden an app. Do not keep sockets whose
            // retraction we could have missed. Refresh scheduler plans too.
            if let Some(config) = site.upgrade() {
                config.connections.disconnect_all();
                config.jobs.changed();
            }
            continue;
        };
        let Some(config) = site.upgrade() else { return };
        let Some(bus) = config.connections.bus.get() else {
            return;
        };
        let Some((source, sequence, payload)) = keys.verify(&packet) else {
            tracing::warn!("invalid runner notification ignored");
            continue;
        };
        // One ordered writer per runner; repeated or stale notifications
        // must not repeat a send or overwrite newer connection state.
        if source == bus.id || seen.get(source).is_some_and(|(last, _)| sequence <= *last) {
            continue;
        }
        seen.insert(source.to_string(), (sequence, now()));
        match timeout(WAIT, keys.decode(&pg, payload)).await {
            Ok(Some(event)) => bus.receive(&config, source, event),
            _ => tracing::warn!("undecodable runner notification ignored"),
        }
    }
}

/// Establish the subscription before advertising this runner. The connection driver
/// runs independently of the ordered sender and never takes a pool slot.
pub async fn start(site: &Arc<Config>) -> Result<(), String> {
    let Backend::Postgres(pg) = &site.stores.backend else {
        return Ok(());
    };
    let Some(runner) = &site.stores.runner else {
        return Ok(());
    };
    let keys = Arc::new(Keys::new(
        site.stores
            .bus_key
            .as_ref()
            .ok_or("missing runner event key")?,
    ));
    let redis = match std::env::var("REDIS_URL") {
        Err(std::env::VarError::NotPresent) => None,
        Ok(value) if value.trim().is_empty() => None,
        Ok(value) => Some(Arc::new(
            redis::Redis::parse(value.trim(), &keys.auth).map_err(
                |_| "REDIS_URL must be a redis:// or rediss:// URL without a query or fragment",
            )?,
        )),
        Err(_) => return Err("REDIS_URL must be a valid URL".into()),
    };
    let listener = timeout(Duration::from_secs(15), listen(pg, redis.as_deref()))
        .await
        .map_err(|_| "runner bus startup timed out")??;
    let (tx, mut rx) = mpsc::channel(QUEUE);
    let id = runner.id.clone();
    let bus = Bus {
        id: id.clone(),
        outgoing: Some(tx),
        ..Bus::memory()
    };
    site.connections
        .bus
        .set(bus)
        .map_err(|_| "runner bus already started")?;
    tokio::spawn(follow(
        Arc::downgrade(site),
        pg.clone(),
        keys.clone(),
        redis.clone(),
        listener,
    ));
    let pg = pg.clone();
    tokio::spawn(async move {
        let mut sequence = 0;
        let mut publisher = redis::Publisher::default();
        while let Some(event) = rx.recv().await {
            sequence += 1;
            if !matches!(
                timeout(
                    WAIT,
                    keys.send(&pg, &id, sequence, event, redis.as_deref(), &mut publisher)
                )
                .await,
                Ok(Ok(()))
            ) {
                tracing::warn!("runner notification failed");
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authentication_covers_origin_order_and_payload() {
        let keys = Keys::new(&[42; 32]);
        let packet = keys.sign("runner", 5, "!digest");
        assert_eq!(keys.verify(&packet), Some(("runner", 5, "!digest")));
        assert!(keys.verify(&packet.replace("runner", "another")).is_none());
        assert!(keys.verify(&packet.replace(":5:", ":4:")).is_none());
        assert!(keys.verify(&packet.replace("!digest", "!other")).is_none());
        assert!(Keys::new(&[7; 32]).verify(&packet).is_none());
        assert!(keys.verify("unsigned").is_none());
    }

    #[test]
    fn socket_backpressure_leaves_space_for_app_retraction() {
        let (tx, _rx) = mpsc::channel(16);
        let bus = Bus {
            outgoing: Some(tx),
            ..Bus::memory()
        };
        assert!(
            bus.publish(Event::TopicPublish {
                app: "board".into(),
                topic: "items".into(),
                message: Message::Text("busy".into()),
            })
            .is_err()
        );
        bus.publish(Event::AppChanged {
            app: "board".into(),
            generation: None,
            hidden: true,
            removed: false,
            stop: false,
        })
        .unwrap();
    }

    #[tokio::test]
    async fn memory_subscribers_see_one_event_each() {
        let bus = Bus::memory();
        let mut first = bus.subscribe();
        let mut second = bus.subscribe();
        bus.publish(Event::JobsChanged { app: "jobs".into() })
            .unwrap();
        for subscriber in [&mut first, &mut second] {
            assert!(
                matches!(subscriber.try_recv(), Ok(Event::JobsChanged { app }) if app == "jobs")
            );
            assert!(subscriber.try_recv().is_err());
        }
    }
}
