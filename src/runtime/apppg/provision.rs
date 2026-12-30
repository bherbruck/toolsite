//! One dedicated app database. The provisioning login never runs guest SQL.
//! App connections authenticate directly as separate, unprivileged logins.
use crate::{runtime::db::Identity, seal, state};
use data_encoding::HEXLOWER;
use deadpool_postgres::{Manager, Pool, Runtime};
use std::{sync::Arc, time::Duration};
use tokio::sync::{Semaphore, SemaphorePermit};
use tokio_postgres::{CancelToken, Client, Config};
use tokio_postgres_rustls::MakeRustlsConnect;

const ADMIN_ERROR: &str = "could not connect to the dedicated Toolsite apps database";
const DEDICATED: &str = "TOOLSITE_APPS_DATABASE_URL requires a dedicated, initially empty Postgres 15+ database owned by the provisioning login with CREATEROLE";

#[derive(Clone)]
pub struct Provisioner {
    admin: Pool,
    sessions: Arc<Semaphore>,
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

fn pool(config: Config, tls: MakeRustlsConnect, size: usize) -> Result<Pool, String> {
    Pool::builder(Manager::new(config, tls))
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
    pub async fn bind(&self, client: &Client, identity: Option<&Identity>) -> Result<(), String> {
        let nonce = HEXLOWER.encode(&rand::random::<[u8; 32]>());
        let row = client
            .query_one(
                "SELECT pg_catalog.pg_backend_pid(), session_user::text,
                    pg_catalog.set_config('toolsite.connection_nonce',$1,false)",
                &[&nonce],
            )
            .await
            .map_err(error)?;
        let pid: i32 = row.get(0);
        let login: &str = row.get(1);
        if login != self.schema && login != self.scoped_role {
            return Err("unexpected app database login".into());
        }
        let admin = self.admin.get().await.map_err(|_| ADMIN_ERROR)?;
        admin
            .execute(
                "INSERT INTO toolsite.identities(pid,login,nonce,user_id,email,role)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (pid) DO UPDATE SET login=EXCLUDED.login, nonce=EXCLUDED.nonce,
             user_id=EXCLUDED.user_id, email=EXCLUDED.email, role=EXCLUDED.role",
                &[
                    &pid,
                    &login,
                    &nonce,
                    &identity.map(|i| i.user_id.as_str()),
                    &identity.map(|i| i.email.as_str()),
                    &identity.and_then(|i| i.role.as_deref()),
                ],
            )
            .await
            .map_err(error)?;
        // Reap rows left by disconnected clients or an interrupted host.
        if rand::random::<u8>() == 0 {
            let _ = admin
                .execute(
                    "DELETE FROM toolsite.identities i WHERE NOT EXISTS
                (SELECT FROM pg_stat_activity s WHERE s.pid=i.pid AND s.usename=i.login)",
                    &[],
                )
                .await;
        }
        Ok(())
    }

    pub async fn unbind(&self, client: &Client) {
        let _ = tokio::time::timeout(Duration::from_secs(1), async {
            let row = client
                .query_one(
                    "SELECT pg_catalog.pg_backend_pid(), session_user::pg_catalog.text",
                    &[],
                )
                .await
                .ok()?;
            let pid: i32 = row.get(0);
            let login: &str = row.get(1);
            if login != self.schema && login != self.scoped_role {
                return None;
            }
            let admin = self.admin.get().await.ok()?;
            admin
                .execute(
                    "DELETE FROM toolsite.identities WHERE pid=$1 AND login=$2",
                    &[&pid, &login],
                )
                .await
                .ok()
        })
        .await;
    }

    pub async fn cancel(&self, token: CancelToken) {
        let _ = tokio::time::timeout(Duration::from_secs(2), token.cancel_query(self.tls.clone()))
            .await;
    }
}

impl Provisioner {
    /// Detaching a fresh connection from deadpool releases its pool slot.
    /// Bound total guest sessions separately and reserve the admin pool for
    /// provisioning, identity binding and cleanup.
    pub async fn permit(&self) -> Result<SemaphorePermit<'_>, String> {
        self.sessions
            .acquire()
            .await
            .map_err(|_| ADMIN_ERROR.into())
    }

    pub async fn new(url: &str, key: &str) -> Result<Self, String> {
        let key = state::strong_key(key)?;
        let (mut config, tls) = state::pg::app_connection(url)?;
        config.options("-c search_path=pg_catalog");
        let admin = pool(config.clone(), tls.clone(), 4)?;
        let mut conn = admin.get().await.map_err(|_| ADMIN_ERROR)?;
        let tx = conn.transaction().await.map_err(error)?;
        tx.batch_execute(
            "SET LOCAL search_path=pg_catalog; SET LOCAL lock_timeout='5s';
            SET LOCAL statement_timeout='15s'",
        )
        .await
        .map_err(error)?;
        tx.query_one(
            "SELECT pg_advisory_xact_lock($1::int4,0)",
            &[&crate::state::pg::LOCK_APPS_INIT],
        )
        .await
        .map_err(error)?;
        // Only an explicitly configured, dedicated database may have its
        // CONNECT, TEMP, public schema and large object privileges tightened.
        let row = tx.query_opt(
            "SELECT quote_ident(d.datname),
                    EXISTS (SELECT FROM pg_namespace WHERE nspname='toolsite' AND nspowner=d.datdba),
                    r.rolsuper OR r.rolcreaterole
             FROM pg_database d JOIN pg_roles r ON r.oid=d.datdba
             WHERE d.datname=current_database() AND NOT d.datistemplate
               AND d.datname NOT IN ('postgres','template0','template1')
               AND r.rolname=session_user
               AND current_setting('server_version_num')::integer >= 150000
               AND NOT EXISTS (SELECT FROM pg_namespace WHERE nspname IN ('state','platform','accounts','oauth'))",
            &[]
        ).await.map_err(error)?.ok_or(DEDICATED)?;
        let database: String = row.get(0);
        let fingerprint = seal::derive(&key, "toolsite app database site key v1");
        if !row.get::<_, bool>(1) {
            if !row.get::<_, bool>(2) {
                return Err(DEDICATED.into());
            }
            let empty: bool = tx
                .query_one(
                    "SELECT NOT EXISTS (SELECT FROM pg_namespace WHERE nspname !~ '^pg_'
                     AND nspname NOT IN ('information_schema','public'))
                    AND NOT EXISTS (SELECT FROM pg_class WHERE relnamespace='public'::regnamespace)
                    AND NOT EXISTS (SELECT FROM pg_proc WHERE pronamespace='public'::regnamespace)
                    AND NOT EXISTS (SELECT FROM pg_type WHERE typnamespace='public'::regnamespace)
                    AND NOT EXISTS (SELECT FROM pg_largeobject_metadata)",
                    &[],
                )
                .await
                .map_err(error)?
                .get(0);
            if !empty {
                return Err(DEDICATED.into());
            }
            let initialize_database = format!(
                "REVOKE ALL ON DATABASE {database} FROM PUBLIC;
                 REVOKE ALL ON SCHEMA public FROM PUBLIC;
                 REVOKE EXECUTE ON FUNCTION lo_create(oid),lo_creat(integer),lo_from_bytea(oid,bytea),
                     lo_import(text),lo_import(text,oid) FROM PUBLIC;
                 CREATE SCHEMA toolsite;
                 REVOKE ALL ON SCHEMA toolsite FROM PUBLIC;
                 CREATE TABLE toolsite.site(singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
                                            namespace text NOT NULL, fingerprint bytea NOT NULL);
                 CREATE TABLE toolsite.apps(schema_name text PRIMARY KEY, owner_id oid NOT NULL, scoped_id oid NOT NULL);
                 CREATE UNLOGGED TABLE toolsite.identities(pid integer PRIMARY KEY, login name NOT NULL,
                                         nonce text NOT NULL, user_id text, email text, role text);
                 REVOKE ALL ON ALL TABLES IN SCHEMA toolsite FROM PUBLIC;"
            );
            tx.batch_execute(&initialize_database)
                .await
                .map_err(error)?;
            let namespace = HEXLOWER.encode(&rand::random::<[u8; 16]>());
            tx.execute(
                "INSERT INTO toolsite.site(namespace,fingerprint) VALUES ($1,$2)",
                &[&namespace, &fingerprint.as_slice()],
            )
            .await
            .map_err(error)?;
            for column in ["user_id", "email", "role"] {
                let identity_function = format!(
                    "CREATE FUNCTION toolsite.{column}() RETURNS text LANGUAGE sql STABLE SECURITY DEFINER
                       SET search_path=pg_catalog,pg_temp AS $body$
                       SELECT i.{column} FROM toolsite.identities i
                       WHERE i.pid=pg_backend_pid() AND i.login=session_user
                         AND i.nonce=current_setting('toolsite.connection_nonce',true)
                       $body$;
                     REVOKE ALL ON FUNCTION toolsite.{column}() FROM PUBLIC;"
                );
                tx.batch_execute(&identity_function).await.map_err(error)?;
            }
        }
        let namespace = tx
            .query_opt(
                "SELECT namespace FROM toolsite.site WHERE fingerprint=$1",
                &[&fingerprint.as_slice()],
            )
            .await
            .map_err(error)?
            .ok_or("TOOLSITE_SECRET_KEY does not match this apps database")?
            .get(0);
        tx.commit().await.map_err(error)?;
        Ok(Self {
            admin,
            sessions: Arc::new(Semaphore::new(state::pg::DEFAULT_POOL_SIZE)),
            config,
            tls,
            key,
            namespace,
            database,
        })
    }

    /// A persisted ID must never silently acquire a new empty schema, even
    /// when the service is accidentally pointed at a different database.
    pub async fn app(&self, app: &str) -> Result<App, String> {
        self.resolve(app, false).await
    }

    pub(crate) async fn create(&self, app: &str) -> Result<App, String> {
        self.resolve(app, true).await
    }

    async fn resolve(&self, app: &str, create: bool) -> Result<App, String> {
        // The site salt keeps logins distinct across databases on one cluster.
        // No user-controlled names are interpolated into SQL.
        let id = seal::derive(
            &self.key,
            &format!("toolsite schema v1 {} {app}", self.namespace),
        );
        let schema = format!("ts_app_{}", HEXLOWER.encode(&id[..16]));
        let scoped_role = format!("{schema}_scoped");
        let password = |role: &str| {
            HEXLOWER.encode(&seal::derive(
                &self.key,
                &format!("toolsite login v1 {role}"),
            ))
        };
        let owner_password = password(&schema);
        let scoped_password = password(&scoped_role);
        let mut conn = self.admin.get().await.map_err(|_| ADMIN_ERROR)?;
        let tx = conn.transaction().await.map_err(error)?;
        tx.batch_execute(
            "SET LOCAL search_path=pg_catalog; SET LOCAL lock_timeout='5s';
            SET LOCAL statement_timeout='15s'",
        )
        .await
        .map_err(error)?;
        tx.query_one(
            "SELECT pg_advisory_xact_lock($1::int4,hashtext($2))",
            &[&crate::state::pg::LOCK_APP_SCHEMA, &schema],
        )
        .await
        .map_err(error)?;
        let existing = tx
            .query_opt(
                "SELECT owner_id=to_regrole($1)::oid AND scoped_id=to_regrole($2)::oid
             FROM toolsite.apps WHERE schema_name=$1",
                &[&schema, &scoped_role],
            )
            .await
            .map_err(error)?;
        if let Some(row) = existing {
            if row.get::<_, Option<bool>>(0) != Some(true) {
                return Err("registered app database logins do not match".into());
            }
        } else {
            if !create {
                return Err("app schema is missing from TOOLSITE_APPS_DATABASE_URL; verify database and restore before retrying".into());
            }
            // No IF NOT EXISTS here. Never adopt preexisting roles or schemas.
            let database = &self.database;
            for (role, secret) in [(&schema, &owner_password), (&scoped_role, &scoped_password)] {
                let verifier = postgres_protocol::password::scram_sha_256(secret.as_bytes());
                let create_login = format!(
                    "CREATE ROLE {role} LOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE
                         NOREPLICATION NOBYPASSRLS PASSWORD '{verifier}';
                     ALTER ROLE {role} IN DATABASE {database} SET search_path={schema};
                     ALTER ROLE {role} IN DATABASE {database} SET statement_timeout='10s';
                     ALTER ROLE {role} IN DATABASE {database} SET idle_in_transaction_session_timeout='30s';
                     GRANT CONNECT ON DATABASE {database} TO {role};
                     GRANT USAGE ON SCHEMA toolsite TO {role};
                     GRANT EXECUTE ON FUNCTION toolsite.user_id(),toolsite.email(),toolsite.role() TO {role};"
                );
                tx.batch_execute(&create_login).await.map_err(error)?;
            }
            let create_schema = format!(
                "CREATE SCHEMA {schema};
                 REVOKE ALL ON SCHEMA {schema} FROM PUBLIC;
                 GRANT USAGE,CREATE ON SCHEMA {schema} TO {schema};
                 GRANT USAGE ON SCHEMA {schema} TO {scoped_role};
                 ALTER DEFAULT PRIVILEGES FOR ROLE {schema} REVOKE EXECUTE ON FUNCTIONS FROM PUBLIC;"
            );
            tx.batch_execute(&create_schema).await.map_err(error)?;
            tx.execute(
                "INSERT INTO toolsite.apps(schema_name,owner_id,scoped_id)
                VALUES ($1,to_regrole($1)::oid,to_regrole($2)::oid)",
                &[&schema, &scoped_role],
            )
            .await
            .map_err(error)?;
        }
        let count:i64 = tx.query_one(
            "SELECT count(*) FROM pg_roles r WHERE r.rolname::text IN ($1,$2)
              AND r.rolcanlogin AND NOT (r.rolsuper OR r.rolcreaterole OR r.rolcreatedb OR r.rolreplication OR r.rolbypassrls)
              AND NOT EXISTS (SELECT FROM pg_auth_members WHERE member=r.oid)
              AND NOT has_database_privilege(r.oid,current_database(),'CREATE,TEMP')
              AND NOT has_schema_privilege(r.oid,'public','USAGE,CREATE')
              AND NOT has_schema_privilege(r.oid,'toolsite','CREATE')
              AND has_schema_privilege(r.oid,$1,'USAGE')
              AND has_schema_privilege(r.oid,$1,'CREATE')=(r.rolname::text=$1)
              AND NOT has_function_privilege(r.oid,'lo_create(oid)','EXECUTE')
              AND NOT has_function_privilege(r.oid,'lo_import(text)','EXECUTE')
              AND NOT has_function_privilege(r.oid,'lo_import(text,oid)','EXECUTE')
              AND NOT has_function_privilege(r.oid,'lo_creat(integer)','EXECUTE')
              AND NOT has_function_privilege(r.oid,'lo_from_bytea(oid,bytea)','EXECUTE')",
            &[&schema,&scoped_role]
        ).await.map_err(error)?.get(0);
        if count != 2 {
            return Err("unexpected app login privileges in the dedicated apps database".into());
        }
        tx.commit().await.map_err(error)?;
        let guest = |role: &str, password: &str| {
            let mut config = self.config.clone();
            config
                .user(role)
                .password(password)
                .options(format!("-c search_path={schema}"));
            pool(config, self.tls.clone(), 2)
        };
        let owner = guest(&schema, &owner_password)?;
        let scoped = guest(&scoped_role, &scoped_password)?;
        Ok(App {
            schema,
            scoped_role,
            owner,
            scoped,
            admin: self.admin.clone(),
            tls: self.tls.clone(),
        })
    }
}
