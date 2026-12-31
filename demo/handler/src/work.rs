wit_bindgen::generate!({path: "../../wit", world: "app-with-connections"});
use db::Value::{Integer, Text};
use serde_json::{json, Value};
use toolsite::app::{
    connections::{self, Message},
    db, identity,
};
type Problem = (u16, &'static str);
type ResultOf<T> = Result<T, Problem>;
const BUSY: Problem = (503, "The workspace is busy. Please retry.");
const INVALID: Problem = (400, "Check the fields and try again.");
const DENIED: Problem = (403, "Join this workspace with a valid invitation first.");
struct Work;
export!(Work);

fn txt(s: &str) -> db::Value {
    Text(s.to_string())
}
fn query(sql: &str, args: &[db::Value]) -> ResultOf<Vec<Vec<db::Value>>> {
    db::query(sql, args).map(|x| x.values).map_err(|_| BUSY)
}
fn string(v: &db::Value) -> ResultOf<&str> {
    if let Text(s) = v {
        Ok(s)
    } else {
        Err(BUSY)
    }
}
fn int(v: &db::Value) -> ResultOf<i64> {
    if let Integer(i) = v {
        Ok(*i)
    } else {
        Err(BUSY)
    }
}
fn setup() -> ResultOf<()> {
    query("CREATE TABLE IF NOT EXISTS spaces(id INTEGER PRIMARY KEY,owner TEXT UNIQUE NOT NULL,rev INTEGER NOT NULL DEFAULT 0,doc TEXT NOT NULL DEFAULT 'null',invite TEXT UNIQUE,expires INTEGER)",&[])?;
    query("CREATE TABLE IF NOT EXISTS people(id INTEGER PRIMARY KEY,space INTEGER NOT NULL,account TEXT NOT NULL,alias TEXT NOT NULL,UNIQUE(space,account))",&[])?;
    query(
        "CREATE INDEX IF NOT EXISTS member_boards ON people(account,space)",
        &[],
    )?;
    query("CREATE TABLE IF NOT EXISTS versions(id INTEGER PRIMARY KEY,space INTEGER NOT NULL,at INTEGER NOT NULL DEFAULT (unixepoch()),doc TEXT NOT NULL)",&[])?;
    Ok(())
}
fn boards(uid: &str) -> ResultOf<Vec<Vec<db::Value>>> {
    query("SELECT s.id,s.owner=?,p.id,o.alias FROM people p JOIN spaces s ON s.id=p.space JOIN people o ON o.space=s.id AND o.account=s.owner WHERE p.account=? ORDER BY s.owner=? DESC,s.id LIMIT 13",&[txt(uid),txt(uid),txt(uid)])
}
fn members(id: i64) -> ResultOf<Vec<Value>> {
    query(
        "SELECT id,alias FROM people WHERE space=? ORDER BY id",
        &[Integer(id)],
    )?
    .iter()
    .map(|r| Ok(json!({"id":int(&r[0])?,"name":string(&r[1])?})))
    .chain(TEAMMATES.iter().map(|&(id, name)| Ok(json!({"id":id,"name":name,"sample":true}))))
    .collect()
}
fn kept(id: i64) -> ResultOf<Vec<Value>> {
    query(
        "SELECT id,at FROM versions WHERE space=? ORDER BY id DESC",
        &[Integer(id)],
    )?
    .iter()
    .map(|r| Ok(json!({"id":int(&r[0])?,"at":int(&r[1])?})))
    .collect()
}
// Resetting swaps the document, so the one it replaces is kept to go back to.
const KEPT: i64 = 5;
fn replace(id: i64, rev: i64, old: &Value, doc: &Value) -> ResultOf<bool> {
    let saved = query(
        "UPDATE spaces SET rev=rev+1,doc=? WHERE id=? AND rev=? RETURNING rev",
        &[txt(&doc.to_string()), Integer(id), Integer(rev)],
    )?;
    if saved.is_empty() {
        return Ok(false);
    }
    query(
        "INSERT INTO versions(space,doc) VALUES(?,?)",
        &[Integer(id), txt(&old.to_string())],
    )?;
    query("DELETE FROM versions WHERE space=? AND id NOT IN (SELECT id FROM versions WHERE space=? ORDER BY id DESC LIMIT ?)",&[Integer(id),Integer(id),Integer(KEPT)])?;
    Ok(true)
}
fn text(v: &Value, n: usize) -> bool {
    v.as_str()
        .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= n)
}
fn num(v: &Value, min: i64, max: i64) -> bool {
    v.as_i64().is_some_and(|n| n >= min && n <= max)
}
fn date(v: &Value) -> bool {
    let d = v.as_str().unwrap_or("");
    d.len() == 10
        && d.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
        && ("2000-01-01"..="2100-12-31").contains(&d)
        && (1..=12).contains(&d[5..7].parse().unwrap_or(0))
        && {
            let y: u32 = d[..4].parse().unwrap_or(0);
            let days = match &d[5..7] {
                "04" | "06" | "09" | "11" => 30,
                "02" if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
                "02" => 28,
                _ => 31,
            };
            (1..=days).contains(&d[8..].parse().unwrap_or(0))
        }
}
fn valid(doc: &Value, old: &Value, people: &[Value]) -> bool {
    let Some(rows) = doc["rows"].as_array() else {
        return false;
    };
    if rows.len() > 500 || doc.to_string().len() > 131072 {
        return false;
    }
    // Stockroom also accepts purchasing records alongside movements.
    if KIND == "stockroom" {
        return valid_extra(doc, old, people);
    }
    if KIND == "planner" && !doc["order"].is_null() {
        let Some(order) = doc["order"].as_array() else {
            return false;
        };
        if order.len() != 4 || !(0..4).all(|n| order.contains(&json!(n))) {
            return false;
        }
    }
    if KIND != "planner" {
        if let Some(prior) = old["rows"].as_array() {
            let statement = KIND == "ledger" && doc["statements"] != old["statements"];
            if !rows.starts_with(prior) || rows.len() != prior.len() + usize::from(!statement) {
                return false;
            }
        }
    }
    let mut ids = std::collections::HashSet::new();
    let mut reversed = std::collections::HashSet::new();
    for (i, r) in rows.iter().enumerate() {
        if !text(&r["id"], 48) || !ids.insert(r["id"].as_str().unwrap()) || !date(&r["date"]) {
            return false;
        }
        let ok = match KIND {
            "planner" => {
                text(&r["title"], 100)
                    && text(&doc["name"], 60)
                    && num(&r["lane"], 0, 3)
                    && num(&r["priority"], 0, 2)
                    && date(&r["end"])
                    && r["date"].as_str() <= r["end"].as_str()
                    && r["note"].as_str().is_some_and(|s| s.chars().count() <= 500)
                    && (r["owner"].is_null() || people.iter().any(|p| p["id"] == r["owner"]))
            }
            "ledger" => {
                text(&r["memo"], 90)
                    && num(&r["debit"], 0, 11)
                    && num(&r["credit"], 0, 11)
                    && r["debit"] != r["credit"]
                    && num(&r["amount"], 1, 1_000_000_000)
                    && (r["reverse"].is_null()
                        || rows[..i].iter().any(|p| {
                            p["id"] == r["reverse"]
                                && p["reverse"].is_null()
                                && p["debit"] == r["credit"]
                                && p["credit"] == r["debit"]
                                && p["amount"] == r["amount"]
                                && reversed.insert(p["id"].as_str().unwrap())
                        }))
            }
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    (KIND != "planner" || text(&doc["name"], 60)) && valid_extra(doc, old, people)
}

fn handle(req: Request) -> ResultOf<Value> {
    let u = identity::current_user().ok_or((401, "Sign in to continue."))?;
    let uid = &u.id;
    let alias = u.email.strip_suffix("@demo.invalid").unwrap_or("Member");
    let tool = req.path == format!("/api/tools/read_{KIND}") && req.method == "POST";
    let get = req.path == "/api/state" && req.method == "GET";
    if !get
        && !tool
        && !(req.method == "POST"
            && req.headers.iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("content-type")
                    && v.split(';').next() == Some("application/json")
            }))
    {
        return Err(INVALID);
    }
    if req.body.len() > 140000 {
        return Err((413, "This demo workspace is full."));
    }
    let b: Value = serde_json::from_slice(&req.body).unwrap_or_default();
    setup()?;
    let mut list = boards(uid)?;
    if list.is_empty() {
        if tool {
            return Ok(json!({"message":"Open the app to start your sample workspace."}));
        }
        query("INSERT OR IGNORE INTO spaces(owner) VALUES(?)", &[txt(uid)])?;
        query("INSERT OR IGNORE INTO people(space,account,alias) SELECT id,owner,? FROM spaces WHERE owner=?",&[txt(alias),txt(uid)])?;
        list = boards(uid)?;
    }
    if req.path == "/api/join" {
        if list.len() >= 13 {
            return Err((409, "You already belong to 12 shared boards."));
        }
        let code = b["code"].as_str().ok_or(INVALID)?;
        let joined=query("INSERT OR IGNORE INTO people(space,account,alias) SELECT id,?,? FROM spaces WHERE invite=? AND expires>unixepoch() AND (SELECT count(*) FROM people WHERE space=spaces.id)<20 RETURNING space",&[txt(uid),txt(alias),txt(code)])?;
        let row=joined.first().ok_or((409,"Check the invite code. It may have expired, the workspace may be full, or you may already be a member."))?;
        let id = int(&row[0])?;
        notify(id);
        return Ok(json!({"board":id}));
    }
    let requested = if get {
        req.query
            .strip_prefix("board=")
            .and_then(|n| n.parse::<i64>().ok())
    } else if tool {
        b["arguments"]["board"].as_i64()
    } else {
        b["board"].as_i64()
    };
    let row = list
        .iter()
        .find(|r| requested.is_none() || int(&r[0]).ok() == requested)
        .ok_or(DENIED)?;
    let id = int(&row[0])?;
    let owner = int(&row[1])? == 1;
    if owner && req.path == "/api/invite" {
        let rows=query("UPDATE spaces SET invite=lower(hex(randomblob(12))),expires=unixepoch()+3600 WHERE id=? AND owner=? RETURNING invite",&[Integer(id),txt(uid)])?;
        return Ok(json!({"code":string(&rows.first().ok_or(DENIED)?[0])?}));
    }
    let data = query("SELECT rev,doc FROM spaces WHERE id=?", &[Integer(id)])?;
    let data = data.first().ok_or(BUSY)?;
    let rev = int(&data[0])?;
    let old: Value = serde_json::from_str(string(&data[1])?).map_err(|_| BUSY)?;
    let people = members(id)?;
    if tool || get {
        let options = list
            .iter()
            .map(|r| Ok(json!({"id":int(&r[0])?,"name":string(&r[3])?,"mine":int(&r[1])?==1})))
            .collect::<ResultOf<Vec<_>>>()?;
        return Ok(
            json!({"kept":kept(id)?,"board":id,"mine":owner,"me":int(&row[2])?,"people":people,"boards":options,"rev":rev,"doc":old}),
        );
    }
    let swap = matches!(req.path.as_str(), "/api/reset" | "/api/restore");
    if !(swap || req.path == "/api/save") || requested != Some(id) {
        return Err(INVALID);
    }
    if swap && !owner {
        return Err((403, "Only the workspace owner can replace its data."));
    }
    let conflict = (409, "Another edit arrived first. Refresh and try again.");
    if b["rev"] != rev {
        return Err(conflict);
    }
    if swap {
        let doc = if req.path == "/api/reset" {
            // A reset starts over, so there are no earlier entries to extend.
            if !valid(&b["doc"], &Value::Null, &people) {
                return Err(INVALID);
            }
            b["doc"].clone()
        } else {
            let version = b["version"].as_i64().ok_or(INVALID)?;
            let found = query(
                "SELECT doc FROM versions WHERE id=? AND space=?",
                &[Integer(version), Integer(id)],
            )?;
            let row = found
                .first()
                .ok_or((404, "That earlier version is no longer kept."))?;
            serde_json::from_str(string(&row[0])?).map_err(|_| BUSY)?
        };
        if !replace(id, rev, &old, &doc)? {
            return Err(conflict);
        }
        notify(id);
        return Ok(json!({"rev":rev+1}));
    }
    if !valid(&b["doc"], &old, &people) {
        return Err((
            400,
            "Invalid entry or demo limit reached. Check your values.",
        ));
    }
    let saved = query(
        "UPDATE spaces SET rev=rev+1,doc=? WHERE id=? AND rev=? RETURNING rev",
        &[txt(&b["doc"].to_string()), Integer(id), Integer(rev)],
    )?;
    if saved.is_empty() {
        return Err(conflict);
    }
    notify(id);
    Ok(json!({"rev":rev+1}))
}
fn notify(id: i64) {
    let _ = connections::publish(&format!("board-{id}"), &Message::Text("refresh".into()));
}
impl Guest for Work {
    fn handle(req: Request) -> Response {
        let (status, v) = match handle(req) {
            Ok(v) => (200, v),
            Err((n, m)) => (n, json!({"error":m})),
        };
        Response {
            status,
            headers: vec![
                ("content-type".into(), "application/json".into()),
                ("cache-control".into(), "no-store".into()),
            ],
            body: v.to_string().into_bytes(),
        }
    }
    fn on_connection(conn: String, event: Event) -> Result<(), String> {
        if let Event::Connect(info) = event {
            let u = identity::current_user().ok_or("Sign in")?;
            let id = info
                .query
                .strip_prefix("board=")
                .and_then(|s| s.parse::<i64>().ok())
                .ok_or("Board required")?;
            if !boards(&u.id)
                .map_err(|_| "Unavailable")?
                .iter()
                .any(|r| int(&r[0]) == Ok(id))
            {
                return Err("Join first".into());
            }
            connections::subscribe(&conn, &format!("board-{id}"))?;
            connections::send(&conn, &Message::Text("refresh".into()))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_records_before_writing() {
        let first = json!({"id":"one","date":"2026-02-28","sku":"M-1","bin":"A","name":"Bag",
            "cost":50,"min":2,"qty":3,"amount":2000,"debit":1,"credit":3,"memo":"Delivery",
            "title":"Review","note":"","priority":1,"lane":1,"end":"2026-03-01","owner":42});
        let mut doc = json!({"name":"Team","rows":[first]});
        let members = [json!({"id":42})];
        assert!(date(&json!("2024-02-29")));
        assert!(!date(&json!("2026-02-29")));
        assert!(valid(&doc, &Value::Null, &members));
        let old = doc.clone();
        match KIND {
            "planner" => {
                assert!(!valid(&doc, &old, &[]));
                doc["rows"][0]["end"] = json!("2026-01-01");
                assert!(!valid(&doc, &old, &members));
            }
            "ledger" => {
                doc["rows"].as_array_mut().unwrap().push(json!({"id":"two","date":"2026-03-01","amount":2000,"debit":3,"credit":1,"memo":"Cancel","reverse":"one"}));
                assert!(valid(&doc, &old, &members));
                doc["rows"][1]["amount"] = json!(1000);
                assert!(!valid(&doc, &old, &members));
                doc["rows"][1]["debit"] = json!(1);
                assert!(!valid(&doc, &Value::Null, &members));
            }
            "stockroom" => {
                doc["rows"].as_array_mut().unwrap().push(
                    json!({"id":"two","date":"2026-03-01","sku":"M-1","qty":-3,"memo":"Sent"}),
                );
                assert!(valid(&doc, &old, &members));
                doc["rows"][1]["qty"] = json!(-4);
                assert!(!valid(&doc, &old, &members));
            }
            _ => unreachable!(),
        }
    }
}
