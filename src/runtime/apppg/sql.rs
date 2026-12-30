use std::{error::Error, fmt::{self,Write}};

use bytes::BytesMut;
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use futures_util::TryStreamExt;
use serde_json::Value;
use tokio_postgres::{
    Client, Transaction, error::SqlState,
    types::{Format, FromSql, IsNull, Kind, ToSql, Type, to_sql_checked},
};

use crate::runtime::db::{SqlOutcome, Statement};

fn describe(e: tokio_postgres::Error) -> String {
    match e.as_db_error() {
        Some(d) if d.code() == &SqlState::INSUFFICIENT_PRIVILEGE => format!("not authorized: {}", d.message()),
        Some(d) => d.message().to_owned(),
        None => e.to_string(),
    }
}

// PostgreSQL infers the type at prepare time. Bind in text format so a
// timestamp, UUID or integer goes through its own PostgreSQL input
// function without interpolating a value into the SQL.
struct Param<'a>(&'a Value);

impl fmt::Debug for Param<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("Param") }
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
    fn encode_format(&self, _: &Type) -> Format { Format::Text }
    fn accepts(_: &Type) -> bool { true }
    to_sql_checked!();
}

// NUMERIC uses base-10000 digits with the radix point after weight + 1
// groups. Preserve decimal precision and scale as text.
fn decimal(raw: &[u8]) -> Result<String, SqlError> {
    let mut groups = raw.chunks_exact(2).map(|d| u16::from_be_bytes([d[0],d[1]]));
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
        if power == -1 { s.push('.'); }
        let digit = if power > weight { 0 } else { groups.next().unwrap_or(0) };
        if power == weight.max(0) { write!(s, "{digit}")?; }
        else { write!(s, "{digit:04}")?; }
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
                format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",n>>96,(n>>80) as u16,(n>>64) as u16,(n>>48) as u16,n&0xffffffffffff).into()
            }
            Type::JSONB => std::str::from_utf8(raw.strip_prefix(&[1]).ok_or("invalid jsonb")?)?.into(),
            Type::JSON | Type::XML | Type::TEXT | Type::NAME | Type::BPCHAR | Type::VARCHAR | Type::UNKNOWN =>
                std::str::from_utf8(raw)?.into(),
            _ => match ty.kind() {
                Kind::Domain(base) => return Self::from_sql(base, raw),
                Kind::Enum(_) => std::str::from_utf8(raw)?.into(),
                _ => return Err("unsupported PostgreSQL result type".into()),
            },
        };
        Ok(Cell(value))
    }
    fn from_sql_null(_: &Type) -> Result<Self, SqlError> { Ok(Cell(Value::Null)) }
    fn accepts(_: &Type) -> bool { true }
}
