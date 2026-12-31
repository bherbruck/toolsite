const KIND: &str = "ledger";
const TEAMMATES: &[(i64, &str)] = &[];
#[cfg(test)]
const SCHEMA: &str = include_str!("../../business/migrations/ledger/002_records.sql");
const TABLES: &[&str] = &[
    "statement_entries",
    "statements",
    "invoice_lines",
    "invoices",
    "entries",
];
include!("../src/work.rs");

const STALE: Problem = (
    409,
    "That invoice or entry changed. Check its balance and try again.",
);

// changes: {rows: {put: [entry]}, statements: [statement]}. Both only add.
fn apply(ws: i64, rev: i64, _: i64, changes: &Value) -> ResultOf<()> {
    if let Some(put) = records(&changes["rows"]["put"])? {
        post(ws, rev, put)?;
    }
    for s in changes["statements"].as_array().into_iter().flatten() {
        close(ws, rev, s)?;
    }
    Ok(())
}
fn post(ws: i64, rev: i64, put: db::Value) -> ResultOf<()> {
    let (ws, rev) = (Integer(ws), Integer(rev));
    query("INSERT INTO entries(workspace,id,date,memo,debit,credit,amount,reverses,pays,rev)
        SELECT ?1,value->>'id',value->>'date',value->>'memo',value->>'debit',value->>'credit',value->>'amount',
            value->>'reverse',value->>'payment',?3 FROM json_each(?2) ORDER BY key",
        &[ws.clone(), put.clone(), rev.clone()])?;
    query("INSERT INTO invoices(workspace,entry,number,customer,seller,due)
        SELECT ?1,value->>'id',value->>'$.invoice.number',value->>'$.invoice.customer',value->>'$.invoice.seller',value->>'$.invoice.due'
        FROM json_each(?2) WHERE value->>'invoice' IS NOT NULL",
        &[ws.clone(), put.clone()])?;
    query("INSERT INTO invoice_lines(workspace,entry,position,name,quantity,price)
        SELECT ?1,e.value->>'id',i.key,i.value->>'name',i.value->>'quantity',i.value->>'price'
        FROM json_each(?2) e, json_each(e.value,'$.invoice.items') i",
        &[ws.clone(), put])?;
    // An invoice is a sale on credit whose lines add up to its entry.
    none("SELECT 1 FROM entries e JOIN invoices i ON i.workspace=e.workspace AND i.entry=e.id
        WHERE e.workspace=?1 AND e.rev=?2 AND (e.debit<>1 OR e.credit<>5 OR e.reverses IS NOT NULL OR e.pays IS NOT NULL OR i.due<e.date
        OR e.amount IS NOT (SELECT sum(quantity*price) FROM invoice_lines l WHERE l.workspace=e.workspace AND l.entry=e.id))",
        &[ws.clone(), rev.clone()], INVALID)?;
    // A correction mirrors one earlier entry, which is not a correction itself.
    none("SELECT 1 FROM entries r JOIN entries o ON o.workspace=r.workspace AND o.id=r.reverses
        WHERE r.workspace=?1 AND r.rev=?2 AND (o.seq>=r.seq OR o.reverses IS NOT NULL
        OR o.debit<>r.credit OR o.credit<>r.debit OR o.amount<>r.amount)",
        &[ws.clone(), rev.clone()], INVALID)?;
    none("SELECT 1 FROM entries p WHERE workspace=?1 AND rev=?2 AND pays IS NOT NULL
        AND NOT EXISTS (SELECT 1 FROM invoices i WHERE i.workspace=p.workspace AND i.entry=p.pays)",
        &[ws.clone(), rev.clone()], INVALID)?;
    // Replay each invoice these entries touch. Payments never exceed what is
    // open, dates never go back, and nothing follows a void.
    none("WITH run AS (
        SELECT invoice,date,void,lag(date) OVER w AS before,sum(paid) OVER w AS paid,sum(void) OVER w AS voids
        FROM invoice_events WHERE workspace=?1 AND invoice IN
            (SELECT invoice FROM invoice_events WHERE workspace=?1 AND rev=?2)
        WINDOW w AS (PARTITION BY invoice ORDER BY seq))
        SELECT 1 FROM run JOIN entries i ON i.workspace=?1 AND i.id=run.invoice
        WHERE run.date<before OR paid<0 OR paid>i.amount OR (voids>0 AND (void=0 OR paid<>0)) LIMIT 1",
        &[ws, rev], STALE)
}
// Match cash entries to a bank statement, to the cent. The closing balance
// opens the next one, and unmatched entries wait for a later statement.
fn close(ws: i64, rev: i64, s: &Value) -> ResultOf<()> {
    let ws = Integer(ws);
    let end = txt(s["date"].as_str().ok_or(INVALID)?);
    let ids = records(&s["ids"])?.ok_or(INVALID)?;
    let balance = Integer(s["balance"].as_i64().ok_or(INVALID)?);
    none("SELECT 1 FROM statements WHERE workspace=? AND date>=?", &[ws.clone(), end.clone()], CONFLICT)?;
    none("SELECT 1 FROM json_each(?2) j LEFT JOIN entries e ON e.workspace=?1 AND e.id=j.value
        WHERE e.id IS NULL OR e.date>?3 OR (e.debit<>0 AND e.credit<>0)",
        &[ws.clone(), ids.clone(), end.clone()], INVALID)?;
    none("SELECT 1 WHERE ?4<>coalesce((SELECT balance FROM statements WHERE workspace=?1 AND date<?3 ORDER BY date DESC LIMIT 1),0)
        +(SELECT sum(iif(debit=0,amount,-amount)) FROM entries WHERE workspace=?1 AND id IN (SELECT value FROM json_each(?2)))",
        &[ws.clone(), ids.clone(), end.clone(), balance.clone()], INVALID)?;
    query("INSERT INTO statements(workspace,date,balance,rev) VALUES(?,?,?,?)",
        &[ws.clone(), end.clone(), balance, Integer(rev)])?;
    query("INSERT INTO statement_entries(workspace,statement,entry) SELECT ?1,?3,value FROM json_each(?2)",
        &[ws, ids, end])?;
    Ok(())
}

// Optional fields that are not set are left out.
const ENTRY: &str = "json_patch('{}',json_object('id',id,'date',e.date,'memo',memo,'debit',debit,'credit',credit,'amount',amount,
    'reverse',reverses,'payment',pays,'invoice',iif(i.entry IS NULL,NULL,json_object('number',number,'customer',customer,'seller',seller,'due',due,
    'items',json((SELECT json_group_array(json_object('name',name,'quantity',quantity,'price',price) ORDER BY position)
    FROM invoice_lines l WHERE l.workspace=e.workspace AND l.entry=e.id))))))";
fn statement_list(ws: i64, since: i64) -> ResultOf<String> {
    one("SELECT json_group_array(json_object('date',date,'balance',balance,'ids',
        json((SELECT json_group_array(entry) FROM statement_entries m WHERE m.workspace=s.workspace AND m.statement=s.date)))
        ORDER BY date) FROM statements s WHERE workspace=? AND rev>?",
        &[Integer(ws), Integer(since)])
}
fn export(ws: i64, since: i64) -> ResultOf<String> {
    let rows = one(&format!("SELECT json_group_array(json({ENTRY}) ORDER BY seq) FROM entries e
        LEFT JOIN invoices i ON i.workspace=e.workspace AND i.entry=e.id WHERE e.workspace=? AND e.rev>?"),
        &[Integer(ws), Integer(since)])?;
    Ok(format!("{{\"rows\":{rows},\"statements\":{}}}", statement_list(ws, since)?))
}
// Balances and open invoices cover the whole journal. The entries themselves
// are the latest 200 in the chosen dates.
fn report(ws: i64, args: &Value) -> ResultOf<String> {
    let date = |name: &str, other: &str| txt(args[name].as_str().unwrap_or(other));
    let accounts = one("SELECT json_group_array(json_object('account',a.id,'name',a.name,'balance',
        (SELECT coalesce(sum(amount),0) FROM entries WHERE workspace=?1 AND debit=a.id)
        -(SELECT coalesce(sum(amount),0) FROM entries WHERE workspace=?1 AND credit=a.id)) ORDER BY a.id) FROM accounts a",
        &[Integer(ws)])?;
    let open = one("SELECT json_group_array(json_object('id',id,'number',number,'customer',customer,'issued',issued,'due',due,'amount',amount,'open',amount-paid) ORDER BY due)
        FROM (SELECT e.id,i.number,i.customer,e.date AS issued,i.due,e.amount,sum(v.paid) AS paid,sum(v.void) AS voids
            FROM invoices i JOIN entries e ON e.workspace=i.workspace AND e.id=i.entry
            JOIN invoice_events v ON v.workspace=i.workspace AND v.invoice=i.entry
            WHERE i.workspace=? GROUP BY e.id) WHERE voids=0 AND paid<amount",
        &[Integer(ws)])?;
    let range = [Integer(ws), date("from", "0"), date("to", "9")];
    let found = one("SELECT json(count(*)) FROM entries WHERE workspace=? AND date BETWEEN ? AND ?", &range)?;
    let entries = one(&format!("SELECT json_group_array(json(row) ORDER BY seq) FROM (SELECT seq,{ENTRY} AS row FROM entries e
        LEFT JOIN invoices i ON i.workspace=e.workspace AND i.entry=e.id
        WHERE e.workspace=? AND e.date BETWEEN ? AND ? ORDER BY e.date DESC,seq DESC LIMIT 200)"), &range)?;
    Ok(format!(
        "\"accounts\":{accounts},\"open_invoices\":{open},\"statements\":{},\"entries_found\":{found},\"entries\":{entries}",
        statement_list(ws, 0)?
    ))
}

#[cfg(test)]
fn entry(id: &str, date: &str, debit: i64, credit: i64, amount: i64, extra: Value) -> Value {
    let mut row = json!({"id":id,"date":date,"memo":id,"debit":debit,"credit":credit,"amount":amount});
    for (k, v) in extra.as_object().into_iter().flatten() {
        row[k] = v.clone();
    }
    row
}
#[cfg(test)]
fn invoice(id: &str, number: i64) -> Value {
    entry(id, "2026-03-04", 1, 5, 3000, json!({"invoice":{"customer":"Buyer","seller":"Maker","number":number,
        "due":"2026-04-01","items":[{"name":"Books","quantity":2,"price":1500}]}}))
}
#[cfg(test)]
fn sample() -> Value {
    json!({"rows":{"put":[
            entry("a", "2026-03-01", 0, 5, 3000, Value::Null),
            entry("b", "2026-03-04", 7, 0, 250, Value::Null),
            entry("c", "2026-03-04", 7, 3, 250, Value::Null),
            invoice("i", 1)]},
        "statements":[{"date":"2026-03-03","balance":3000,"ids":["a"]}]})
}

#[cfg(test)]
mod bookkeeping {
    use super::{harness::*, *};
    // Whether the sample books accept these entries, posted one at a time.
    fn posted(rows: &[Value]) -> bool {
        let mut s = seed("ann", sample()).unwrap();
        for row in rows {
            match save("ann", &s, json!({"rows":{"put":[row]}})) {
                Ok(next) => s = next,
                Err(why) => {
                    assert!([400, 409].contains(&why.0), "{why:?}");
                    return false;
                }
            }
        }
        true
    }

    #[test]
    fn entries_and_invoices_survive_the_round_trip_through_their_tables() {
        let s = seed("ann", sample()).unwrap();
        assert_eq!(s["data"]["rows"], sample()["rows"]["put"]);
        assert_eq!(s["data"]["statements"], sample()["statements"]);
        assert_eq!((count("entries"), count("invoices"), count("invoice_lines")), (4, 1, 1));
    }

    #[test]
    fn payments_never_exceed_an_invoice_and_only_an_unpaid_one_is_voided() {
        let pay = |id: &str, date: &str, amount| entry(id, date, 0, 1, amount, json!({"payment":"i"}));
        let first = pay("p", "2026-03-05", 2000);
        let undo = entry("r", "2026-03-06", 1, 0, 2000, json!({"reverse":"p"}));
        let void = entry("v", "2026-03-07", 5, 1, 3000, json!({"reverse":"i"}));
        assert!(posted(&[first.clone(), pay("q", "2026-03-05", 1000)]));
        assert!(!posted(&[first.clone(), pay("q", "2026-03-05", 1001)]));
        assert!(!posted(&[first.clone(), void.clone()]));
        assert!(posted(&[first.clone(), undo.clone(), void.clone()]));
        assert!(!posted(&[void.clone(), pay("q", "2026-03-08", 1)]));
        assert!(!posted(&[pay("q", "2026-03-02", 1)]));
        assert!(!posted(&[first.clone(), undo.clone(), entry("r2", "2026-03-06", 1, 0, 2000, json!({"reverse":"p"}))]));
        assert!(!posted(&[first.clone(), undo, entry("r3", "2026-03-06", 0, 1, 2000, json!({"reverse":"r"}))]));
        assert!(!posted(&[entry("q", "2026-03-05", 0, 1, 10, json!({"payment":"a"}))]));
        assert!(!posted(&[entry("q", "2026-03-05", 0, 5, 10, json!({"payment":"i"}))]));
    }

    #[test]
    fn bad_entries_are_refused() {
        assert!(!posted(&[invoice("j", 1)]), "a number is used once");
        let mut short = invoice("j", 2);
        short["amount"] = json!(1000);
        assert!(!posted(&[short]), "lines must add up");
        let mut empty = invoice("j", 2);
        empty["invoice"]["items"] = json!([]);
        assert!(!posted(&[empty]));
        for bad in [
            entry("a", "2026-03-05", 0, 5, 10, Value::Null),
            entry("z", "2026-03-05", 0, 0, 10, Value::Null),
            entry("z", "2026-03-05", 0, 12, 10, Value::Null),
            entry("z", "2026-03-05", 0, 5, 0, Value::Null),
            entry("z", "2026-13-05", 0, 5, 10, Value::Null),
            entry("z", "2026-03-05", 0, 5, 10, json!({"amount":10.5})),
            entry("z", "2026-03-05", 0, 5, 10, json!({"memo":""})),
            entry("z", "2026-03-05", 5, 0, 3000, json!({"reverse":"missing"})),
            entry("z", "2026-03-05", 5, 0, 2999, json!({"reverse":"a"})),
        ] {
            assert!(!posted(&[bad.clone()]), "{bad}");
        }
    }

    #[test]
    fn closed_statements_are_permanent_and_balance_in_cents() {
        let s = seed("ann", sample()).unwrap();
        let close = |date: &str, balance: i64, ids: Value| {
            save("ann", &s, json!({"statements":[{"date":date,"balance":balance,"ids":ids}]}))
        };
        assert!(close("2026-04-03", 2749, json!(["b"])).is_err());
        assert!(close("2026-04-03", 6000, json!(["a"])).is_err(), "an entry clears once");
        assert!(close("2026-04-03", 2750, json!(["c"])).is_err(), "only cash clears");
        assert!(close("2026-04-03", 3000, json!([])).is_err());
        assert!(close("2026-03-03", 2750, json!(["b"])).is_err());
        let done = close("2026-04-03", 2750, json!(["b"])).unwrap();
        assert_eq!(done["data"]["statements"].as_array().unwrap().len(), 1);
        assert_eq!(state("ann")["data"]["statements"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn the_report_adds_up_the_whole_journal() {
        let s = seed("ann", sample()).unwrap();
        let pay = entry("p", "2026-03-05", 0, 1, 2000, json!({"payment":"i"}));
        save("ann", &s, json!({"rows":{"put":[pay]}})).unwrap();
        let r = call("ann", "/api/tools/read_ledger", json!({"arguments":{"from":"2026-03-04"}})).unwrap();
        assert_eq!(r["accounts"][0]["balance"], 3000 - 250 + 2000);
        assert_eq!(r["accounts"].as_array().unwrap().iter().map(|a| a["balance"].as_i64().unwrap()).sum::<i64>(), 0);
        assert_eq!(r["open_invoices"][0]["open"], 1000);
        assert_eq!((&r["entries_found"], r["entries"].as_array().unwrap().len()), (&json!(4), 4));
    }
}
