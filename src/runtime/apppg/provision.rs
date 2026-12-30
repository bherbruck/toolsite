//! One dedicated app database. The provisioning login never runs guest SQL.
//! App connections authenticate directly as separate, unprivileged logins.
use crate::{runtime::db::Identity, seal, state};
use data_encoding::HEXLOWER;
use deadpool_postgres::{Manager, Pool, Runtime};
use std::time::Duration;
use tokio_postgres::{CancelToken, Client, Config};
use tokio_postgres_rustls::MakeRustlsConnect;

const ADMIN_ERROR: &str = "could not connect to the dedicated Toolsite apps database";
const DEDICATED: &str = "TOOLSITE_APPS_DATABASE_URL requires a dedicated, initially empty Postgres 15+ database owned by the provisioning login with CREATEROLE";

#[derive(Clone)]
pub struct Provisioner {
    admin: Pool,
    config: Config,
    tls: MakeRustlsConnect,
    key: [u8; 32],
    namespace: String,
    database: String,
}

#[derive(Clone)]
pub struct App {
    pub schema: String,
    pub scoped_role: String,
    pub owner: Pool,
    pub scoped: Pool,
    admin: Pool,
    tls: MakeRustlsConnect,
}

fn pool(config: Config, tls: MakeRustlsConnect, size: usize) -> Result<Pool,String> {
    Pool::builder(Manager::new(config,tls))
        .max_size(size)
        .runtime(Runtime::Tokio1)
        .create_timeout(Some(Duration::from_secs(15)))
        .wait_timeout(Some(Duration::from_secs(15)))
        .build()
        .map_err(|_| ADMIN_ERROR.into())
}

// Never return SQL text, database credentials or server error details to apps.
fn error(e: tokio_postgres::Error) -> String {
    let code = e.code().map_or("connection", |c| c.code());
    format!("Toolsite apps database provisioning failed ({code})")
}

impl App {
    /// The private mapping is set by the host for this physical connection.
    /// The nonce protects against PID reuse. Changing it cannot select another
    /// identity, since the accessor also checks PID and the authenticated user.
    pub async fn bind(&self, client: &Client, identity: Option<&Identity>) -> Result<(),String> {
        let nonce = HEXLOWER.encode(&rand::random::<[u8; 32]>());
        let row = client.query_one(
            "SELECT pg_catalog.pg_backend_pid(), session_user::text,
                    pg_catalog.set_config('toolsite.connection_nonce',$1,false)", &[&nonce]
        ).await.map_err(error)?;
        let pid: i32 = row.get(0);
        let login: &str = row.get(1);
        if login != self.schema && login != self.scoped_role {
            return Err("unexpected app database login".into());
        }
        let admin = self.admin.get().await.map_err(|_| ADMIN_ERROR)?;
        admin.execute(
            "INSERT INTO toolsite.identities(pid,login,nonce,user_id,email,role)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (pid) DO UPDATE SET login=EXCLUDED.login, nonce=EXCLUDED.nonce,
             user_id=EXCLUDED.user_id, email=EXCLUDED.email, role=EXCLUDED.role",
            &[&pid, &login, &nonce, &identity.map(|i|i.user_id.as_str()),
              &identity.map(|i|i.email.as_str()), &identity.and_then(|i|i.role.as_deref())]
        ).await.map_err(error)?;
        // Reap rows left by disconnected clients or an interrupted host.
        if rand::random::<u8>() == 0 {
            let _ = admin.execute("DELETE FROM toolsite.identities i WHERE NOT EXISTS
                (SELECT FROM pg_stat_activity s WHERE s.pid=i.pid AND s.usename=i.login)", &[]).await;
        }
        Ok(())
    }

    pub async fn unbind(&self, client: &Client) {
        let _ = tokio::time::timeout(Duration::from_secs(1),async {
            let row = client.query_one("SELECT pg_catalog.pg_backend_pid(), session_user::pg_catalog.text", &[]).await.ok()?;
            let pid: i32 = row.get(0);
            let login: &str = row.get(1);
            if login != self.schema && login != self.scoped_role {
                return None;
            }
            let admin = self.admin.get().await.ok()?;
            admin.execute("DELETE FROM toolsite.identities WHERE pid=$1 AND login=$2", &[&pid,&login]).await.ok()
        }).await;
    }

    pub async fn cancel(&self, token: CancelToken) {
        let _ = tokio::time::timeout(Duration::from_secs(2), token.cancel_query(self.tls.clone())).await;
    }
}
