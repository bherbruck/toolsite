//! Realise an app's access manifest as PostgreSQL 15+ grants and row policies.
//! The caller holds a transaction on the app owner connection. Rebuild the
//! entire grant set there so removing a declaration also withdraws access.

use super::provision::App;
use crate::content::store::{PageMeta, Policy};
use crate::runtime::access::{self, Regenerated};
use tokio_postgres::Client;

fn error(err: tokio_postgres::Error) -> String {
    match err.as_db_error() {
        Some(e) => format!("access: {}", e.message()),
        None => format!("access: {err}"),
    }
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn identifier(name: &str) -> Result<(), String> {
    // PostgreSQL truncates longer names, which could select a different table.
    if !access::valid_identifier(name) || name.len() > 63 {
        return Err(format!("access: {name:?} is not a valid PostgreSQL identifier"));
    }
    Ok(())
}

fn view_name(name: &str) -> Result<(), String> {
    identifier(name)?;
    if name.to_ascii_lowercase().starts_with("ts_") {
        return Err(format!(
            "access: view names beginning with ts_ are reserved; rename {name}"
        ));
    }
    Ok(())
}

async fn kind(client: &Client, schema: &str, name: &str) -> Result<Option<String>, String> {
    let row = client
        .query_opt(
            "SELECT c.relkind::text, c.relrowsecurity OR c.relforcerowsecurity
                 OR EXISTS (SELECT FROM pg_catalog.pg_policy p WHERE p.polrelid = c.oid)
             FROM pg_catalog.pg_class c
             JOIN pg_catalog.pg_namespace n ON c.relnamespace = n.oid
             WHERE n.nspname::text = $1 AND c.relname::text = $2",
            &[&schema, &name],
        )
        .await
        .map_err(error)?;
    if row.as_ref().is_some_and(|r| r.get::<_, bool>(1)) {
        return Err(format!("access: {name} has its own row security configuration"));
    }
    Ok(row.map(|r| r.get(0)))
}

// Use the catalog so a renamed object or stale metadata cannot retain grants.
// Only drop views marked as generated. A colliding app-created view must cause
// CREATE VIEW to fail, and nothing is dropped with CASCADE.
async fn reset(client: &Client, app: &App) -> Result<(), String> {
    let schema = quote(&app.schema);
    let scoped = quote(&app.scoped_role);
    let clear_grants = format!(
        "REVOKE ALL ON ALL TABLES IN SCHEMA {schema} FROM {scoped}, PUBLIC;
             REVOKE ALL ON ALL SEQUENCES IN SCHEMA {schema} FROM {scoped}, PUBLIC;
             REVOKE EXECUTE ON ALL ROUTINES IN SCHEMA {schema} FROM {scoped}, PUBLIC;"
    );
    client.batch_execute(&clear_grants).await.map_err(error)?;
    let views = client
        .query(
            "SELECT c.relname::text FROM pg_catalog.pg_class c
             JOIN pg_catalog.pg_namespace n ON c.relnamespace = n.oid
             WHERE n.nspname::text = $1 AND c.relkind = 'v'
               AND pg_catalog.obj_description(c.oid, 'pg_class') = 'toolsite:policy-view:v1'",
            &[&app.schema],
        )
        .await
        .map_err(error)?;
    for row in views {
        let view = quote(row.get(0));
        let drop_view = format!("DROP VIEW {schema}.{view}");
        client.batch_execute(&drop_view).await.map_err(error)?;
    }
    let tables = client
        .query(
            "SELECT c.relname::text, EXISTS (
                 SELECT FROM pg_catalog.pg_policy other WHERE other.polrelid = c.oid
                   AND other.polname NOT IN ('ts_toolsite_owner','ts_toolsite_filter','ts_toolsite_grant')
             ) FROM pg_catalog.pg_class c
             JOIN pg_catalog.pg_namespace n ON c.relnamespace = n.oid
             JOIN pg_catalog.pg_policy p ON p.polrelid = c.oid
             WHERE n.nspname::text = $1 AND p.polname = 'ts_toolsite_owner'
               AND pg_catalog.obj_description(p.oid, 'pg_policy') = 'toolsite:policy:v1'",
            &[&app.schema],
        )
        .await
        .map_err(error)?;
    for row in tables {
        let table = format!("{schema}.{}", quote(row.get(0)));
        if row.get::<_, bool>(1) {
            return Err(format!("access: {table} mixes Toolsite and custom row policies"));
        }
        let drop_policy = format!(
            "DROP POLICY ts_toolsite_owner ON {table};
                 DROP POLICY IF EXISTS ts_toolsite_grant ON {table};
                 DROP POLICY IF EXISTS ts_toolsite_filter ON {table};
                 DROP TRIGGER IF EXISTS ts_toolsite_fill_owner ON {table};
                 ALTER TABLE {table} NO FORCE ROW LEVEL SECURITY;
                 ALTER TABLE {table} DISABLE ROW LEVEL SECURITY;"
        );
        client.batch_execute(&drop_policy).await.map_err(error)?;
    }
    Ok(())
}

// Give INSERT access to serial/identity defaults on this table alone.
async fn grant_sequences(client: &Client, app: &App, table: &str) -> Result<(), String> {
    let sequences = client
        .query(
            "SELECT s.relname::text FROM pg_catalog.pg_class s
             JOIN pg_catalog.pg_depend d ON d.objid = s.oid
             JOIN pg_catalog.pg_class t ON d.refobjid = t.oid
             JOIN pg_catalog.pg_namespace n ON n.oid = t.relnamespace
             WHERE n.nspname::text = $1 AND t.relname::text = $2
               AND s.relnamespace = t.relnamespace AND s.relkind = 'S'
               AND d.classid = 'pg_catalog.pg_class'::regclass
               AND d.refclassid = 'pg_catalog.pg_class'::regclass
               AND d.deptype IN ('a','i')",
            &[&app.schema, &table],
        )
        .await
        .map_err(error)?;
    for seq in sequences {
        let sequence_grant = format!(
            "GRANT USAGE ON SEQUENCE {}.{} TO {}",
            quote(&app.schema),
            quote(seq.get(0)),
            quote(&app.scoped_role)
        );
        client.batch_execute(&sequence_grant).await.map_err(error)?;
    }
    Ok(())
}

fn predicate(sql: &str) -> Result<String, String> {
    match sql.trim() {
        "" => Err("missing where expression".to_string()),
        "1" => Ok("true".to_string()),
        "0" => Ok("false".to_string()),
        sql if sql.contains(';') => Err("where expression may not contain ';'".to_string()),
        sql => super::sql::expression(sql),
    }
}

async fn install(client: &Client, app: &App, policy: &Policy) -> Result<(), String> {
    let schema = quote(&app.schema);
    let scoped = quote(&app.scoped_role);
    let table = format!("{schema}.{}", quote(&policy.table));
    let view = format!("{schema}.{}", quote(&policy.view));
    let command = if policy.write { "ALL" } else { "SELECT" };
    let grant = if policy.write {
        "SELECT, INSERT, UPDATE, DELETE"
    } else {
        "SELECT"
    };
    let predicate = predicate(&policy.where_).map_err(|e| format!("access for {}: {e}", policy.table))?;
    if let Some(column) = &policy.owner {
        identifier(column)?;
        let validate_column = format!("SELECT {} FROM {table} LIMIT 0", quote(column));
        client.prepare(&validate_column).await.map_err(error)?;
    }

    // FORCE applies even to the owner. Give trusted app code its own policy.
    // The restrictive filter also applies if another grant is later added.
    let create_policy = format!(
        "ALTER TABLE {table} ENABLE ROW LEVEL SECURITY;
             ALTER TABLE {table} FORCE ROW LEVEL SECURITY;
             CREATE POLICY ts_toolsite_owner ON {table} FOR ALL TO {schema} USING (true);
             COMMENT ON POLICY ts_toolsite_owner ON {table} IS 'toolsite:policy:v1';
             CREATE POLICY ts_toolsite_grant ON {table} FOR {command} TO {scoped} USING (true);"
    );
    client.batch_execute(&create_policy).await.map_err(error)?;

    // Extended protocol accepts exactly one statement. For ALL, PostgreSQL
    // applies USING to both existing and new rows when WITH CHECK is omitted.
    let row_filter = format!(
        "CREATE POLICY ts_toolsite_filter ON {table} AS RESTRICTIVE FOR ALL TO {scoped} USING (\n{predicate}\n)"
    );
    client.execute(&row_filter, &[]).await.map_err(error)?;
    if policy.write {
        grant_sequences(client, app, &policy.table).await?;
        if let Some(column) = &policy.owner {
            // Fill a missing owner before the WITH CHECK test. An explicit
            // non-null owner still has to satisfy the same row policy.
            identifier(&app.scoped_role)?;
            let owner_trigger = format!(
                "CREATE OR REPLACE FUNCTION {schema}.ts_toolsite_fill_owner() RETURNS trigger
                     LANGUAGE plpgsql SECURITY INVOKER SET search_path = pg_catalog, pg_temp AS $body$
                     BEGIN
                         NEW := jsonb_populate_record(NEW, jsonb_build_object(TG_ARGV[0], toolsite.user_id()));
                         RETURN NEW;
                     END;
                     $body$;
                     REVOKE EXECUTE ON FUNCTION {schema}.ts_toolsite_fill_owner() FROM PUBLIC, {scoped};
                     CREATE TRIGGER ts_toolsite_fill_owner BEFORE INSERT ON {table}
                     FOR EACH ROW WHEN (NEW.{} IS NULL AND CURRENT_USER = '{}')
                     EXECUTE FUNCTION {schema}.ts_toolsite_fill_owner('{column}');",
                quote(column),
                app.scoped_role
            );
            client.batch_execute(&owner_trigger).await.map_err(error)?;
        }
    }

    // An invoker view requires the same grants on its underlying table.
    // RLS enforces the identical predicate whichever name the query uses.
    let grant_view = format!(
        "CREATE VIEW {view} WITH (security_invoker = true, security_barrier = true)
             AS SELECT * FROM {table};
             COMMENT ON VIEW {view} IS 'toolsite:policy-view:v1';
             GRANT {grant} ON {table}, {view} TO {scoped};"
    );
    client.batch_execute(&grant_view).await.map_err(error)
}

pub async fn regenerate(client: &Client, app: &App, meta: &PageMeta) -> Result<Regenerated, String> {
    let salt = meta.access_salt.clone().unwrap_or_else(access::new_salt);
    let mut generated = Vec::new();
    let mut notes = Vec::new();
    reset(client, app).await?;
    let mut tables = std::collections::HashSet::new();
    for policy in &meta.policies {
        identifier(&policy.table)?;
        view_name(&policy.view)?;
        if policy.view.eq_ignore_ascii_case(&policy.table) {
            return Err(format!("access: the view for {} needs a name of its own", policy.table));
        }
        if !tables.insert(&policy.table) {
            return Err(format!(
                "access: PostgreSQL supports one Toolsite policy per table ({})",
                policy.table
            ));
        }
        match kind(client, &app.schema, &policy.table).await?.as_deref() {
            None => {
                notes.push(format!(
                    "access for {}: waiting for the table to exist; apply the migrations",
                    policy.table
                ));
                continue;
            }
            Some("r") => install(client, app, policy).await?,
            _ => {
                return Err(format!("access: {} must be an ordinary PostgreSQL table", policy.table));
            }
        }
        // Scope::of uses these metadata entries to distinguish active views
        // from pending declarations. PostgreSQL does not need an inner view.
        generated.push(policy.view.clone());
        generated.push(access::inner_name(&salt, &policy.view));
    }
    for view in &meta.queryable {
        view_name(view)?;
        match kind(client, &app.schema, view).await?.as_deref() {
            None => {
                notes.push(format!(
                    "access for {view}: waiting for the view to exist; apply the migrations"
                ));
                continue;
            }
            Some("v") => (),
            _ => return Err(format!("access: {view} must be a PostgreSQL view")),
        }
        let relation = format!("{}.{}", quote(&app.schema), quote(view));
        let secure_view = format!(
            "ALTER VIEW {relation} SET (security_invoker = true, security_barrier = true);
                 GRANT SELECT ON {relation} TO {};",
            quote(&app.scoped_role)
        );
        client.batch_execute(&secure_view).await.map_err(error)?;
        generated.push(access::inner_name(&salt, view));
    }
    Ok(Regenerated { generated, notes, salt })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_identifiers_do_not_alias_truncated_or_reserved_views() {
        assert!(identifier(&"a".repeat(63)).is_ok());
        assert!(identifier(&"a".repeat(64)).is_err());
        assert!(view_name("TS_internal").is_err());
        assert!(view_name("my_notes").is_ok());
    }

    #[test]
    fn postgres_predicates_match_identity_calls_but_preserve_literals() {
        assert_eq!(
            predicate("owner_id = current_user() AND label = 'current_user()'").unwrap(),
            "owner_id = toolsite.user_id() AND label = 'current_user()'"
        );
        assert_eq!(predicate(" 1 ").unwrap(), "true");
        assert_eq!(predicate("0").unwrap(), "false");
        assert!(predicate("").is_err());
        assert!(predicate("true; false").is_err());
    }
}
