use std::{
    error::Error,
    fmt::{self, Write},
};

use bytes::BytesMut;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use futures_util::TryStreamExt;
use serde_json::Value;
use tokio_postgres::{
    Client, Transaction,
    error::SqlState,
    types::{Format, FromSql, IsNull, Kind, ToSql, Type, to_sql_checked},
};

use crate::runtime::db::{SCOPED_MAX_SQL_BYTES, SCOPED_MAX_VALUE_BYTES, SqlOutcome, Statement};

fn describe(e: tokio_postgres::Error) -> String {
    match e.as_db_error() {
        Some(d) if d.code() == &SqlState::INSUFFICIENT_PRIVILEGE => {
            format!("not authorized: {}", d.message())
        }
        Some(d) => d.message().to_owned(),
        None => e.to_string(),
    }
}

// PostgreSQL infers the type at prepare time. Bind in text format so a
// timestamp, UUID or integer goes through its own PostgreSQL input
// function without interpolating a value into the SQL.
struct Param<'a>(&'a Value);

impl fmt::Debug for Param<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Param")
    }
}

type SqlError = Box<dyn Error + Send + Sync>;

impl ToSql for Param<'_> {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, SqlError> {
        match self.0 {
            Value::Null => return Ok(IsNull::Yes),
            Value::String(s) => out.extend_from_slice(s.as_bytes()),
            other => out.extend_from_slice(other.to_string().as_bytes()),
        }
        Ok(IsNull::No)
    }
    fn encode_format(&self, _: &Type) -> Format {
        Format::Text
    }
    fn accepts(_: &Type) -> bool {
        true
    }
    to_sql_checked!();
}

// NUMERIC uses base-10000 digits with the radix point after weight + 1
// groups. Preserve decimal precision and scale as text.
fn decimal(raw: &[u8]) -> Result<String, SqlError> {
    let mut groups = raw
        .chunks_exact(2)
        .map(|d| u16::from_be_bytes([d[0], d[1]]));
    let count = groups.next().ok_or("invalid numeric")? as usize;
    let weight = groups.next().ok_or("invalid numeric")? as i16 as i32;
    let sign = groups.next().ok_or("invalid numeric")?;
    let scale = groups.next().ok_or("invalid numeric")? as usize;
    let mut s = match sign {
        0 => String::new(),
        0x4000 => "-".into(),
        0xc000 => return Ok("NaN".into()),
        0xd000 => return Ok("Infinity".into()),
        0xf000 => return Ok("-Infinity".into()),
        _ => return Err("invalid numeric".into()),
    };
    if groups.len() != count || raw.len() != 8 + count * 2 {
        return Err("invalid numeric".into());
    }
    for power in (-(scale.div_ceil(4) as i32)..=weight.max(0)).rev() {
        if power == -1 {
            s.push('.');
        }
        let digit = if power > weight {
            0
        } else {
            groups.next().unwrap_or(0)
        };
        if power == weight.max(0) {
            write!(s, "{digit}")?;
        } else {
            write!(s, "{digit:04}")?;
        }
    }
    s.truncate(s.len() - (4 - scale % 4) % 4);
    Ok(s)
}

struct Cell(Value);

impl<'a> FromSql<'a> for Cell {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, SqlError> {
        let value = match *ty {
            Type::BOOL => bool::from_sql(ty, raw)?.into(),
            Type::INT2 => i16::from_sql(ty, raw)?.into(),
            Type::INT4 => i32::from_sql(ty, raw)?.into(),
            Type::INT8 => i64::from_sql(ty, raw)?.into(),
            Type::OID => u32::from_sql(ty, raw)?.into(),
            Type::FLOAT4 => f32::from_sql(ty, raw)?.into(),
            Type::FLOAT8 => f64::from_sql(ty, raw)?.into(),
            Type::NUMERIC => decimal(raw)?.into(),
            Type::DATE => NaiveDate::from_sql(ty, raw)?.to_string().into(),
            Type::TIME => NaiveTime::from_sql(ty, raw)?.to_string().into(),
            Type::TIMESTAMP => NaiveDateTime::from_sql(ty, raw)?.to_string().into(),
            Type::TIMESTAMPTZ => DateTime::<Utc>::from_sql(ty, raw)?.to_rfc3339().into(),
            Type::BYTEA => format!("<{} byte blob>", raw.len()).into(),
            Type::UUID => {
                let n = u128::from_be_bytes(raw.try_into()?);
                format!(
                    "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
                    n >> 96,
                    (n >> 80) as u16,
                    (n >> 64) as u16,
                    (n >> 48) as u16,
                    n & 0xffffffffffff
                )
                .into()
            }
            Type::JSONB => {
                std::str::from_utf8(raw.strip_prefix(&[1]).ok_or("invalid jsonb")?)?.into()
            }
            Type::JSON
            | Type::XML
            | Type::TEXT
            | Type::NAME
            | Type::BPCHAR
            | Type::VARCHAR
            | Type::UNKNOWN => std::str::from_utf8(raw)?.into(),
            _ => match ty.kind() {
                Kind::Domain(base) => return Self::from_sql(base, raw),
                Kind::Enum(_) => std::str::from_utf8(raw)?.into(),
                _ => return Err("unsupported PostgreSQL result type".into()),
            },
        };
        Ok(Cell(value))
    }
    fn from_sql_null(_: &Type) -> Result<Self, SqlError> {
        Ok(Cell(Value::Null))
    }
    fn accepts(_: &Type) -> bool {
        true
    }
}

struct Query {
    sql: String,
    changes: bool,
    schema_change: bool,
}

fn word_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 128
}

fn quoted_end(bytes: &[u8], start: usize, escaped: bool) -> Result<usize, String> {
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == quote {
            if bytes.get(i + 1) != Some(&quote) {
                return Ok(i + 1);
            }
            i += 1;
        } else if escaped && bytes[i] == b'\\' {
            i += 1;
        }
        i += 1;
    }
    Err("unterminated SQL quote".into())
}

fn comment_end(bytes: &[u8], start: usize) -> Result<usize, String> {
    let mut depth = 1;
    let mut i = start + 2;
    while i + 1 < bytes.len() {
        match &bytes[i..i + 2] {
            b"/*" => {
                depth += 1;
                i += 2;
            }
            b"*/" => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return Ok(i);
                }
            }
            _ => i += 1,
        }
    }
    Err("unterminated SQL comment".into())
}

fn dollar_end(sql: &str, start: usize) -> Result<usize, String> {
    let b = sql.as_bytes();
    let mut end = start + 1;
    while end < b.len() && (word_start(b[end]) || b[end].is_ascii_digit()) {
        end += 1;
    }
    if b.get(end) != Some(&b'$') {
        return Ok(start + 1);
    }
    let tag = &sql[start..=end];
    let len = sql[end + 1..]
        .find(tag)
        .ok_or("unterminated dollar quote")?;
    Ok(end + 1 + len + tag.len())
}

fn command(first: &str, second: &str) -> Result<(), String> {
    match first {
        "SELECT" | "TABLE" | "WITH" | "VALUES" | "INSERT" | "UPDATE" | "DELETE" | "MERGE"
        | "TRUNCATE" => Ok(()),
        "CREATE" | "ALTER" | "DROP"
            if matches!(
                second,
                "TABLE"
                    | "SEQUENCE"
                    | "VIEW"
                    | "MATERIALIZED"
                    | "INDEX"
                    | "UNIQUE"
                    | "TYPE"
                    | "DOMAIN"
                    | "FUNCTION"
                    | "TRIGGER"
                    | "POLICY"
                    | "RULE"
                    | "UNLOGGED"
                    | "OR"
            ) =>
        {
            Ok(())
        }
        _ => Err("not authorized: unsupported app SQL command".into()),
    }
}

// Split scripts and adapt SQLite-style placeholders outside quoted text.
// This lexer is not the SQL parser. We require a literal allowed command
// at the start of each chunk, and prepare each chunk separately so the
// server enforces one statement per Parse even if it tokenizes differently.
fn parse(sql: &str, bind: bool) -> Result<Vec<Query>, String> {
    let b = sql.as_bytes();
    if b.contains(&0) {
        return Err("SQL cannot contain NUL".into());
    }
    let mut queries = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let mut words = Vec::new();
        let mut changes = None;
        let mut depth = 0i32;
        let mut native = false;
        let mut edits = Vec::new();
        let mut arg = 0usize;
        while i < b.len() && b[i] != b';' {
            if matches!(b[i], b' ' | b'\t' | b'\r' | b'\n' | 12) {
                i += 1;
                continue;
            }
            if b[i..].starts_with(b"--") {
                while i < b.len() && !matches!(b[i], b'\r' | b'\n') {
                    i += 1;
                }
                continue;
            }
            if b[i..].starts_with(b"/*") {
                i = comment_end(b, i)?;
                continue;
            }
            if words.is_empty() && !word_start(b[i]) {
                return Err("not authorized: expected app SQL command".into());
            }
            if word_start(b[i]) {
                let from = i;
                i += 1;
                while i < b.len() && (word_start(b[i]) || b[i].is_ascii_digit() || b[i] == b'$') {
                    i += 1;
                }
                let word = sql[from..i].to_ascii_uppercase();
                if words.len() < 2 {
                    words.push(word.clone());
                }
                if depth == 0 && changes.is_none() {
                    changes = match word.as_str() {
                        "INSERT" | "UPDATE" | "DELETE" | "MERGE" => Some(true),
                        "SELECT" | "TABLE" | "VALUES" | "CREATE" | "ALTER" | "DROP"
                        | "TRUNCATE" => Some(false),
                        _ => None,
                    };
                }
                if word == "E" && b.get(i) == Some(&b'\'') {
                    i = quoted_end(b, i, true)?;
                } else if sql[i..].trim_ascii_start().starts_with('(') {
                    let name = match word.as_str() {
                        "CURRENT_USER" => Some("toolsite.user_id"),
                        "CURRENT_EMAIL" => Some("toolsite.email"),
                        "CURRENT_ROLE" => Some("toolsite.role"),
                        _ => None,
                    };
                    if let Some(name) = name {
                        edits.push((from, i, name.to_owned()));
                    }
                }
                continue;
            }
            match b[i] {
                b'\'' | b'"' => i = quoted_end(b, i, false)?,
                b'$' if b.get(i + 1).is_some_and(u8::is_ascii_digit) => {
                    native = true;
                    i += 1;
                }
                b'$' => i = dollar_end(sql, i)?,
                b'?' if bind
                    && b.get(i - 1) != Some(&b'@')
                    && !matches!(b.get(i + 1), Some(b'|' | b'&')) =>
                {
                    let from = i;
                    i += 1;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                    let n = if i == from + 1 {
                        arg + 1
                    } else {
                        sql[from + 1..i]
                            .parse::<u16>()
                            .map_err(|_| "invalid parameter number")?
                            as usize
                    };
                    arg = arg.max(n);
                    edits.push((from, i, format!("${n}")));
                }
                b'(' => {
                    depth += 1;
                    i += 1;
                }
                b')' => {
                    depth -= 1;
                    i += 1;
                }
                _ => i += 1,
            }
        }
        if !words.is_empty() {
            command(&words[0], words.get(1).map(String::as_str).unwrap_or(""))?;
            let mut text = String::new();
            let mut pos = start;
            for (from, to, replacement) in edits {
                if native && b[from] == b'?' {
                    continue;
                }
                text.push_str(&sql[pos..from]);
                text.push_str(&replacement);
                pos = to;
            }
            text.push_str(&sql[pos..i]);
            queries.push(Query {
                sql: text,
                changes: changes.unwrap_or_default(),
                schema_change: matches!(
                    words[0].as_str(),
                    "CREATE" | "ALTER" | "DROP" | "TRUNCATE"
                ),
            });
        }
        i += 1;
    }
    Ok(queries)
}

pub(super) fn expression(input: &str) -> Result<String, String> {
    let mut queries = parse(&format!("SELECT ({input})"), false)?;
    if queries.len() != 1 {
        return Err("expected a single policy expression".into());
    }
    let sql = queries.remove(0).sql;
    let s = sql
        .strip_prefix("SELECT (")
        .and_then(|s| s.strip_suffix(')'))
        .ok_or("invalid policy expression")?;
    Ok(s.into())
}

async fn prepare(
    client: &Client,
    query: &Query,
    params: &[Value],
) -> Result<tokio_postgres::Statement, String> {
    let stmt = client.prepare(&query.sql).await.map_err(describe)?;
    if stmt.params().len() != params.len() {
        return Err(format!(
            "expected {} parameters, got {}",
            stmt.params().len(),
            params.len()
        ));
    }
    Ok(stmt)
}

async fn discard(client: &Client, query: &Query, params: &[Value]) -> Result<u64, String> {
    let stmt = prepare(client, query, params).await?;
    let args: Vec<_> = params.iter().map(Param).collect();
    let count = client
        .execute_raw(&stmt, args.iter())
        .await
        .map_err(describe)?;
    Ok(if query.changes { count } else { 0 })
}

async fn run_script(client: &Client, queries: &[Query]) -> Result<usize, String> {
    let mut total = 0usize;
    for query in queries {
        total = total.saturating_add(discard(client, query, &[]).await? as usize);
    }
    Ok(total)
}

pub async fn script(client: &Client, sql: &str) -> Result<(), String> {
    run_script(client, &parse(sql, false)?).await.map(|_| ())
}

fn app_statements(sql: &str, params: &[Value], scoped: bool) -> Result<Vec<Query>, String> {
    if scoped && sql.len() > SCOPED_MAX_SQL_BYTES as usize {
        return Err("scoped SQL exceeds length limit".into());
    }
    for param in params {
        match param {
            Value::Array(_) | Value::Object(_) => return Err("parameters must be scalars".into()),
            Value::String(s) if scoped && s.len() > SCOPED_MAX_VALUE_BYTES as usize => {
                return Err("scoped parameter exceeds length limit".into());
            }
            _ => (),
        }
    }
    let queries = parse(sql, !params.is_empty())?;
    if scoped && queries.iter().any(|q| q.schema_change) {
        return Err("not authorized: scoped SQL may only read and write rows".into());
    }
    Ok(queries)
}

pub async fn batch(
    client: &Client,
    statements: &[Statement],
    scoped: bool,
) -> Result<Vec<u64>, String> {
    let mut counts = Vec::with_capacity(statements.len());
    for (i, s) in statements.iter().enumerate() {
        let err = |why: String| format!("statement {}: {why}", i + 1);
        let queries = app_statements(&s.sql, &s.params, scoped).map_err(err)?;
        let [query] = &queries[..] else {
            return Err(err("pass one statement at a time".into()));
        };
        counts.push(discard(client, query, &s.params).await.map_err(err)?);
    }
    Ok(counts)
}

pub async fn execute(
    tx: &Transaction<'_>,
    sql: &str,
    params: &[Value],
    max_rows: usize,
    scripts: bool,
) -> Result<SqlOutcome, String> {
    let queries = app_statements(sql, params, !scripts)?;
    let mut out = SqlOutcome {
        columns: Vec::new(),
        rows: Vec::new(),
        truncated: false,
        rows_affected: 0,
    };
    let [query] = &queries[..] else {
        if !params.is_empty() || !scripts {
            return Err("pass one statement at a time".into());
        }
        out.rows_affected = run_script(tx.client(), &queries).await?;
        return Ok(out);
    };
    let stmt = prepare(tx.client(), query, params).await?;
    let args: Vec<_> = params.iter().map(Param).collect();
    out.columns = stmt.columns().iter().map(|c| c.name().to_owned()).collect();

    // Portal suspension bounds reads on the server. Drain RETURNING rows
    // for writes to preserve the command's full affected count.
    let limit = if query.changes {
        0
    } else {
        i32::try_from(max_rows.saturating_add(1)).unwrap_or(i32::MAX)
    };
    let portal = tx.bind_raw(&stmt, args.iter()).await.map_err(describe)?;
    let stream = tx
        .query_portal_raw(&portal, limit)
        .await
        .map_err(describe)?;
    tokio::pin!(stream);
    while let Some(row) = stream.try_next().await.map_err(describe)? {
        if out.rows.len() >= max_rows {
            out.truncated = true;
            continue;
        }
        if !scripts && row.raw_size_bytes() > SCOPED_MAX_VALUE_BYTES as usize {
            return Err("scoped result row exceeds length limit".into());
        }
        let cells = row
            .columns()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                row.try_get::<_, Cell>(i).map(|v| v.0).map_err(|_| {
                    format!(
                        "could not decode {} ({}), cast it to text",
                        c.name(),
                        c.type_()
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        out.rows.push(cells);
    }
    if query.changes {
        out.rows_affected = stream.rows_affected().unwrap_or_default() as usize;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_respect_postgres_literals_and_comments() {
        let queries = parse(r#"select ?, '?'';', E'\';?', "?", $tag$;?$tag$, '?é', ?1, ? /* ? /* ; */ ? */; -- ? ;"#,true).unwrap();
        assert_eq!(queries.len(), 1);
        assert_eq!(
            queries[0].sql,
            r#"select $1, '?'';', E'\';?', "?", $tag$;?$tag$, '?é', $1, $2 /* ? /* ; */ ? */"#
        );
    }

    #[test]
    fn native_parameters_preserve_json_operators() {
        for sql in [
            "select data ? $1 from t",
            "select $1::jsonb ?| array['key']",
            "select data @? $1 from t",
        ] {
            assert_eq!(parse(sql, true).unwrap()[0].sql, sql);
        }
    }

    #[test]
    fn identity_aliases_keep_quoted_text_and_native_keywords() {
        assert_eq!(expression("owner = CURRENT_USER() and current_email () = 'current_role()' and current_role() = current_role").unwrap(),
            "owner = toolsite.user_id() and toolsite.email () = 'current_role()' and toolsite.role() = current_role");
        assert!(expression("1; select 2").is_err());
    }

    #[test]
    fn rejects_control_commands_and_unterminated_text() {
        for sql in [
            "begin",
            "select 1; end",
            "/* outer /* inner */ */ commit",
            "-- ignored\rABORT",
            "rollback",
            "start transaction",
            "prepare transaction 'x'",
            "release savepoint s",
            "set role test",
            "alter role test",
            "do $$begin end$$",
            "select 'unfinished",
            "select $$unfinished",
            "select /* unfinished",
            "select 1\0",
        ] {
            assert!(parse(sql, false).is_err(), "{sql}");
        }
    }

    #[test]
    fn scoped_queries_reject_ddl_and_apply_input_limits() {
        assert!(app_statements("create table t (id int)", &[], false).is_ok());
        assert!(app_statements("create table t (id int)", &[], true).is_err());
        assert!(app_statements("truncate t", &[], true).is_err());
        let long = format!("select 1{}", " ".repeat(SCOPED_MAX_SQL_BYTES as usize));
        assert!(app_statements(&long, &[], true).is_err());
        assert!(app_statements("select $1", &[Value::Array(vec![])], false).is_err());
    }

    #[test]
    fn scripts_classify_top_level_writes() {
        let queries = parse("create table t (id integer); with src as (select 1) insert into t select * from src; select * from t for update",false).unwrap();
        assert_eq!(queries.len(), 3);
        assert!(!queries[0].changes);
        assert!(queries[1].changes);
        assert!(!queries[2].changes);
    }

    #[test]
    fn numeric_values_preserve_sign_precision_and_scale() {
        let number = |words: &[u16]| {
            decimal(
                &words
                    .iter()
                    .flat_map(|w| w.to_be_bytes())
                    .collect::<Vec<_>>(),
            )
            .unwrap()
        };
        assert_eq!(number(&[3, 1, 0x4000, 2, 1, 5, 1200]), "-10005.12");
        assert_eq!(number(&[1, (-2i16) as u16, 0, 8, 99]), "0.00000099");
        assert_eq!(number(&[0, 0, 0, 2]), "0.00");
        assert_eq!(number(&[1, 2, 0, 0, 50]), "5000000000");
        assert_eq!(number(&[0, 0, 0xc000, 0]), "NaN");
        assert!(decimal(&[0]).is_err());
    }
}
