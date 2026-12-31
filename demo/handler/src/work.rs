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
const CONFLICT: Problem = (
    409,
    "Someone else just changed this. The latest version is loading, so try again.",
);
const FULL: Problem = (507, "Storage is full until tonight's reset.");
const DENIED: Problem = (403, "Join this workspace with a valid invitation first.");
struct Work;
export!(Work);

// Each app supplies its tables and these functions:
//   TABLES                  its tables, with dependent ones first
//   apply(ws, rev, base, changes)  write records and check the rules between them
//   export(ws, since)       records changed after a revision, as JSON fields
//   report(ws, arguments)   the answer for its MCP tool

fn txt(s: &str) -> db::Value {
    Text(s.to_string())
}
#[cfg(not(test))]
fn run(sql: &str, args: &[db::Value]) -> Result<Vec<Vec<db::Value>>, String> {
    db::query(sql, args)
        .map(|r| r.values)
        .map_err(|e| match e {
            db::Error::Failed(why) | db::Error::Denied(why) => why,
        })
}
fn query(sql: &str, args: &[db::Value]) -> ResultOf<Vec<Vec<db::Value>>> {
    run(sql, args).map_err(|why| {
        if why.contains("invoices.number") {
            (409, "That invoice number was just used. Choose the next one.")
        } else if why.contains("products.sku") {
            (409, "That SKU already exists.")
        } else if why.contains("purchase_orders.po") {
            (409, "That purchase order number was just used. Try again.")
        } else if why.contains("project_name") || why.contains("projects.name") {
            (409, "Choose a unique project name.")
        } else if why.contains("constraint") || why.contains("cannot store") || why.contains("malformed JSON") {
            INVALID
        } else if why.contains("is full") {
            FULL
        } else {
            BUSY
        }
    })
}
// A rule between records. The query finds rows that break it.
fn none(sql: &str, args: &[db::Value], problem: Problem) -> ResultOf<()> {
    match query(sql, args)?.is_empty() {
        true => Ok(()),
        false => Err(problem),
    }
}
fn one(sql: &str, args: &[db::Value]) -> ResultOf<String> {
    let rows = query(sql, args)?;
    string(rows.first().and_then(|r| r.first()).ok_or(BUSY)?).map(str::to_string)
}
// Nothing is kept unless the whole edit is valid.
fn transaction<T>(work: impl FnOnce() -> ResultOf<T>) -> ResultOf<T> {
    query("begin immediate", &[])?;
    let result = work().and_then(|v| query("commit", &[]).map(|_| v));
    if result.is_err() {
        let _ = query("rollback", &[]);
    }
    result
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
// A list of changes, as text for SQLite's json_each to read.
fn records(list: &Value) -> ResultOf<Option<db::Value>> {
    match list.as_array() {
        Some(a) if a.is_empty() => Ok(None),
        Some(_) => Ok(Some(Text(list.to_string()))),
        None if list.is_null() => Ok(None),
        None => Err(INVALID),
    }
}
fn boards(uid: &str) -> ResultOf<Vec<Vec<db::Value>>> {
    query("SELECT w.id,w.owner=?1,m.id,o.alias FROM members m JOIN workspaces w ON w.id=m.workspace JOIN members o ON o.workspace=w.id AND o.account=w.owner WHERE m.account=?1 ORDER BY w.owner=?1 DESC,w.id",&[txt(uid)])
}
fn members(id: i64) -> ResultOf<Vec<Value>> {
    query(
        "SELECT id,alias FROM members WHERE workspace=? ORDER BY id",
        &[Integer(id)],
    )?
    .iter()
    .map(|r| Ok(json!({"id":int(&r[0])?,"name":string(&r[1])?})))
    .chain(TEAMMATES.iter().map(|&(id, name)| Ok(json!({"id":id,"name":name,"sample":true}))))
    .collect()
}
struct Workspace {
    id: i64,
    owner: bool,
    me: i64,
    rev: i64,
    epoch: i64,
    seeded: bool,
}
impl Workspace {
    fn load(row: &[db::Value]) -> ResultOf<Self> {
        let id = int(&row[0])?;
        let now = query(
            "SELECT rev,epoch,seeded FROM workspaces WHERE id=?",
            &[Integer(id)],
        )?;
        let now = now.first().ok_or(BUSY)?;
        Ok(Self {
            id,
            owner: int(&row[1])? == 1,
            me: int(&row[2])?,
            rev: int(&now[0])?,
            epoch: int(&now[1])?,
            seeded: int(&now[2])? == 1,
        })
    }
    // Everything the browser lacks: all records the first time, then only
    // those changed since the revision it already has.
    fn reply(&self, list: &[Vec<db::Value>], since: i64, epoch: i64) -> ResultOf<String> {
        let full = epoch != self.epoch || since <= 0;
        let boards = list
            .iter()
            .map(|r| Ok(json!({"id":int(&r[0])?,"name":string(&r[3])?,"mine":int(&r[1])?==1})))
            .collect::<ResultOf<Vec<_>>>()?;
        let info = json!({"board":self.id,"mine":self.owner,"me":self.me,"people":members(self.id)?,
            "boards":boards,"rev":self.rev,"epoch":self.epoch,"seeded":self.seeded,"full":full});
        let info = info.to_string();
        let data = export(self.id, if full { 0 } else { since })?;
        Ok(format!("{},\"data\":{data}}}", &info[..info.len() - 1]))
    }
    fn advance(&mut self) -> ResultOf<()> {
        self.rev += 1;
        self.seeded = true;
        query(
            "UPDATE workspaces SET rev=?,epoch=?,seeded=1 WHERE id=?",
            &[Integer(self.rev), Integer(self.epoch), Integer(self.id)],
        )?;
        Ok(())
    }
}
// Return every workspace to its samples. The browser writes a new set, dated
// around that day, the next time someone opens the app.
fn reset_all() -> ResultOf<String> {
    let ids = transaction(|| {
        for table in TABLES {
            query(&format!("DELETE FROM {table}"), &[])?;
        }
        let mut ids: Vec<i64> = vec![];
        // A query returns a limited number of rows, so read them in pages.
        loop {
            let page = query(
                "SELECT id FROM workspaces WHERE seeded=1 AND id>? ORDER BY id LIMIT 500",
                &[Integer(ids.last().copied().unwrap_or(0))],
            )?;
            if page.is_empty() {
                break;
            }
            for row in &page {
                ids.push(int(&row[0])?);
            }
        }
        query("UPDATE workspaces SET rev=rev+1,epoch=epoch+1,seeded=0", &[])?;
        Ok(ids)
    })?;
    for id in &ids {
        notify(*id);
    }
    Ok(json!({"reset":ids.len()}).to_string())
}

fn handle(req: Request) -> ResultOf<String> {
    // The host sets this header for a job and strips it from visitors.
    if req.path == "/api/nightly" {
        if !req.headers.iter().any(|(k, _)| k == "x-toolsite-scheduled") {
            return Err((404, "Not found."));
        }
        return reset_all();
    }
    let u = identity::current_user().ok_or((401, "Sign in to continue."))?;
    let alias = u.email.strip_suffix("@demo.invalid").unwrap_or("Member");
    serve(&req, &u.id, alias)
}
fn serve(req: &Request, uid: &str, alias: &str) -> ResultOf<String> {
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
    // Bounds one edit. A workspace itself has no limit.
    if req.body.len() > 1_000_000 {
        return Err((413, "That edit is too large. Save it in smaller parts."));
    }
    let b: Value = serde_json::from_slice(&req.body).unwrap_or_default();
    let mut list = boards(uid)?;
    if list.is_empty() {
        if tool {
            return Ok(json!({"message":"Open the app to start your sample workspace."}).to_string());
        }
        transaction(|| {
            query("INSERT OR IGNORE INTO workspaces(owner) VALUES(?)", &[txt(uid)])?;
            query("INSERT OR IGNORE INTO members(workspace,account,alias) SELECT id,owner,? FROM workspaces WHERE owner=?",&[txt(alias),txt(uid)])
        })?;
        list = boards(uid)?;
    }
    if req.path == "/api/join" {
        let code = b["code"].as_str().ok_or(INVALID)?;
        let joined=query("INSERT OR IGNORE INTO members(workspace,account,alias) SELECT id,?,? FROM workspaces WHERE invite=? AND expires>unixepoch() RETURNING workspace",&[txt(uid),txt(alias),txt(code)])?;
        let row = joined.first().ok_or((
            409,
            "Check the invite code. It may have expired, or you may already be a member.",
        ))?;
        let id = int(&row[0])?;
        notify(id);
        return Ok(json!({"board":id}).to_string());
    }
    let field = |name: &str| {
        req.query
            .split('&')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| *k == name)
            .and_then(|(_, v)| v.parse::<i64>().ok())
    };
    let requested = if get {
        field("board")
    } else if tool {
        b["arguments"]["board"].as_i64()
    } else {
        b["board"].as_i64()
    };
    let row = list
        .iter()
        .find(|r| requested.is_none() || int(&r[0]).ok() == requested)
        .ok_or(DENIED)?;
    if tool {
        let ws = Workspace::load(row)?;
        if !ws.seeded {
            return Ok(json!({"message":"This workspace was reset. Open the app to load fresh samples."}).to_string());
        }
        let boards = list
            .iter()
            .map(|r| Ok(json!({"id":int(&r[0])?,"name":string(&r[3])?,"mine":int(&r[1])?==1})))
            .collect::<ResultOf<Vec<_>>>()?;
        let info = json!({"board":ws.id,"me":ws.me,"people":members(ws.id)?,"boards":boards});
        let info = info.to_string();
        return Ok(format!(
            "{},{}}}",
            &info[..info.len() - 1],
            report(ws.id, &b["arguments"])?
        ));
    }
    if get {
        // One transaction, so the revision matches the records sent with it.
        query("begin", &[])?;
        let reply = Workspace::load(row).and_then(|ws| {
            ws.reply(&list, field("since").unwrap_or(0), field("epoch").unwrap_or(0))
        });
        query("commit", &[])?;
        return reply;
    }
    if requested.is_none() {
        return Err(INVALID);
    }
    if req.path == "/api/invite" && int(&row[1])? == 1 {
        let code = one("UPDATE workspaces SET invite=lower(hex(randomblob(12))),expires=unixepoch()+3600 WHERE id=? AND owner=? RETURNING invite",&[row[0].clone(),txt(uid)])?;
        return Ok(json!({"code":code}).to_string());
    }
    let (id, reply) = transaction(|| {
        let mut ws = Workspace::load(row)?;
        let base = b["rev"].as_i64().ok_or(INVALID)?;
        match req.path.as_str() {
            "/api/save" => {
                if b["epoch"] != ws.epoch || !ws.seeded || base > ws.rev {
                    return Err((409, "This workspace was reset. Loading the new samples."));
                }
                ws.advance()?;
                apply(ws.id, ws.rev, base, &b["changes"])?;
                Ok((ws.id, ws.reply(&list, base, ws.epoch)?))
            }
            "/api/seed" => {
                // Anyone may fill an empty workspace. Only its owner may start over.
                if ws.seeded && b["replace"] != true {
                    return Err(CONFLICT);
                }
                if ws.seeded && !ws.owner {
                    return Err((403, "Only the workspace owner can replace its data."));
                }
                for table in TABLES.iter() {
                    query(
                        &format!("DELETE FROM {table} WHERE workspace=?"),
                        &[Integer(ws.id)],
                    )?;
                }
                ws.epoch += 1;
                ws.advance()?;
                apply(ws.id, ws.rev, ws.rev, &b["changes"])?;
                Ok((ws.id, ws.reply(&list, 0, 0)?))
            }
            _ => Err(INVALID),
        }
    })?;
    notify(id);
    Ok(reply)
}
#[cfg(not(test))]
fn notify(id: i64) {
    let _ = connections::publish(&format!("board-{id}"), &Message::Text("refresh".into()));
}
#[cfg(test)]
fn notify(_: i64) {}
impl Guest for Work {
    fn handle(req: Request) -> Response {
        let (status, v) = match handle(req) {
            Ok(v) => (200, v),
            Err((n, m)) => (n, json!({"error":m}).to_string()),
        };
        Response {
            status,
            headers: vec![
                ("content-type".into(), "application/json".into()),
                ("cache-control".into(), "no-store".into()),
            ],
            body: v.into_bytes(),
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

// The tests run the same SQL against a real SQLite database.
#[cfg(test)]
thread_local! {
    static DB: rusqlite::Connection = {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.pragma_update(None, "foreign_keys", "ON").unwrap();
        migrate(&db);
        db
    };
}
#[cfg(test)]
fn migrate(db: &rusqlite::Connection) {
    let shared = include_str!("../../business/migrations/shared/001_workspaces.sql");
    db.execute_batch(shared).unwrap();
    db.execute_batch(SCHEMA).unwrap();
}
#[cfg(test)]
fn run(sql: &str, args: &[db::Value]) -> Result<Vec<Vec<db::Value>>, String> {
    use rusqlite::types::Value as V;
    DB.with(|db| {
        let args = args.iter().map(|a| match a {
            db::Value::Null => V::Null,
            Integer(n) => V::Integer(*n),
            db::Value::Real(n) => V::Real(*n),
            Text(s) => V::Text(s.clone()),
        });
        let mut statement = db.prepare(sql).map_err(|e| e.to_string())?;
        let width = statement.column_count();
        let rows = statement
            .query_map(rusqlite::params_from_iter(args), |row| {
                (0..width)
                    .map(|i| {
                        Ok(match row.get(i)? {
                            V::Null => db::Value::Null,
                            V::Integer(n) => Integer(n),
                            V::Real(n) => db::Value::Real(n),
                            V::Text(s) => Text(s),
                            V::Blob(_) => unreachable!(),
                        })
                    })
                    .collect()
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    })
}
#[cfg(test)]
mod harness {
    use super::*;
    pub fn call(user: &str, path: &str, body: Value) -> ResultOf<Value> {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let get = path == "/api/state";
        let req = Request {
            method: if get { "GET" } else { "POST" }.into(),
            path: path.into(),
            query: query.into(),
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.to_string().into_bytes(),
        };
        serve(&req, user, user).map(|s| serde_json::from_str(&s).unwrap())
    }
    pub fn seed(user: &str, changes: Value) -> ResultOf<Value> {
        let s = call(user, "/api/state", Value::Null)?;
        call(user, "/api/seed", json!({"board":s["board"],"rev":s["rev"],"replace":true,"changes":changes}))
    }
    pub fn save(user: &str, seen: &Value, changes: Value) -> ResultOf<Value> {
        call(user, "/api/save", json!({"board":seen["board"],"rev":seen["rev"],"epoch":seen["epoch"],"changes":changes}))
    }
    pub fn state(user: &str) -> Value {
        call(user, "/api/state", Value::Null).unwrap()
    }
    pub fn count(table: &str) -> i64 {
        int(&query(&format!("SELECT count(*) FROM {table}"), &[]).unwrap()[0][0]).unwrap()
    }
}
#[cfg(test)]
mod workspace {
    use super::{harness::*, *};

    #[test]
    fn a_stranger_cannot_read_or_write_another_workspace() {
        let mine = seed("ann", sample()).unwrap();
        state("eve");
        let path = format!("/api/state?board={}", mine["board"]);
        assert_eq!(call("eve", &path, Value::Null).unwrap_err(), DENIED);
        assert_eq!(save("eve", &mine, sample()).unwrap_err(), DENIED);
        let theirs = state("eve");
        assert_eq!(theirs["data"]["rows"], json!([]));
    }

    #[test]
    fn a_member_can_edit_but_only_the_owner_starts_over() {
        let mine = seed("ann", sample()).unwrap();
        let invite = call("ann", "/api/invite", json!({"board":mine["board"]})).unwrap();
        call("bob", "/api/join", json!({"code":invite["code"]})).unwrap();
        let path = format!("/api/state?board={}", mine["board"]);
        assert_eq!(call("bob", &path, Value::Null).unwrap()["data"], mine["data"]);
        let again = json!({"board":mine["board"],"rev":mine["rev"],"replace":true,"changes":sample()});
        assert_eq!(call("bob", "/api/seed", again.clone()).unwrap_err().0, 403);
        assert_eq!(call("ann", "/api/seed", again).unwrap()["data"], mine["data"]);
    }

    #[test]
    fn the_nightly_reset_empties_every_workspace_and_only_the_host_can_start_it() {
        let ann = seed("ann", sample()).unwrap();
        seed("bob", sample()).unwrap();
        let visit = |headers: Vec<(String, String)>| {
            handle(Request {
                method: "GET".into(),
                path: "/api/nightly".into(),
                query: String::new(),
                headers,
                body: vec![],
            })
        };
        assert_eq!(visit(vec![]).unwrap_err().0, 404);
        assert!(count(TABLES[0]) + count(TABLES[TABLES.len() - 1]) > 0);
        visit(vec![("x-toolsite-scheduled".into(), "nightly".into())]).unwrap();
        for table in TABLES {
            assert_eq!(count(table), 0, "{table}");
        }
        // An edit from a tab opened before the reset must not mix into the samples.
        assert_eq!(save("ann", &ann, sample()).unwrap_err().0, 409);
        assert_eq!(state("ann")["seeded"], false);
        assert_eq!(seed("ann", sample()).unwrap()["data"], ann["data"]);
    }

    #[test]
    fn members_survive_the_move_from_text_blocks_to_tables() {
        let old = rusqlite::Connection::open_in_memory().unwrap();
        old.execute_batch(
            "CREATE TABLE spaces(id INTEGER PRIMARY KEY,owner TEXT,rev INTEGER,doc TEXT);
             CREATE TABLE people(id INTEGER PRIMARY KEY,space INTEGER,account TEXT,alias TEXT);
             CREATE TABLE versions(id INTEGER PRIMARY KEY,space INTEGER,doc TEXT);
             INSERT INTO spaces VALUES(7,'ann',40,'{}');
             INSERT INTO people VALUES(1,7,'ann','ann'),(2,7,'bob','bob');",
        )
        .unwrap();
        migrate(&old);
        let found: (i64, i64, i64) = old
            .query_row(
                "SELECT w.id,m.id,seeded FROM workspaces w JOIN members m ON m.workspace=w.id WHERE owner='ann' AND account='bob'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(found, (7, 2, 0));
    }

    #[test]
    fn a_failed_edit_leaves_nothing_behind() {
        let mine = seed("ann", sample()).unwrap();
        let mut bad = sample();
        for row in bad["rows"]["put"].as_array_mut().unwrap() {
            row["id"] = json!(format!("new-{}", row["id"].as_str().unwrap()));
        }
        bad["rows"]["put"].as_array_mut().unwrap().push(json!({"id":"broken"}));
        assert!(save("ann", &mine, bad).is_err());
        let now = state("ann");
        assert_eq!((&now["rev"], &now["data"]), (&mine["rev"], &mine["data"]));
    }
}
