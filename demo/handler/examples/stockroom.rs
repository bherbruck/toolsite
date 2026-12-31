const KIND: &str = "stockroom";
const TEAMMATES: &[(i64, &str)] = &[];
#[cfg(test)]
const SCHEMA: &str = include_str!("../../business/migrations/stockroom/002_records.sql");
const TABLES: &[&str] = &["movements", "order_lines", "purchase_orders", "products"];
include!("../src/work.rs");

const STALE: Problem = (
    409,
    "Stock or that order changed. Check the quantities and try again.",
);

// changes: {rows: {put: [movement]}}. Rows only add. An opening row brings a
// product with it, and order rows bring a purchase order.
fn apply(ws: i64, rev: i64, _: i64, changes: &Value) -> ResultOf<()> {
    let put = records(&changes["rows"]["put"])?.ok_or(INVALID)?;
    let (ws, rev) = (Integer(ws), Integer(rev));
    none("SELECT 1 FROM json_each(?) WHERE value->>'kind'='opening' OR (value->>'name' IS NOT NULL AND value->>'kind' IS NOT NULL)",
        std::slice::from_ref(&put), INVALID)?;
    query("INSERT INTO products(workspace,sku,name,bin,reorder_point,cost)
        SELECT ?1,value->>'sku',value->>'name',value->>'bin',value->>'min',value->>'cost' FROM json_each(?2) WHERE value->>'name' IS NOT NULL",
        &[ws.clone(), put.clone()])?;
    // Distinct terms for one number would insert it twice, which the key refuses.
    query("INSERT INTO purchase_orders(workspace,po,supplier,ordered_on,due)
        SELECT DISTINCT ?1,value->>'po',value->>'supplier',value->>'date',value->>'due' FROM json_each(?2) WHERE value->>'kind'='order'",
        &[ws.clone(), put.clone()])?;
    query("INSERT INTO order_lines(workspace,po,sku,ordered)
        SELECT ?1,value->>'po',value->>'sku',value->>'ordered' FROM json_each(?2) WHERE value->>'kind'='order'",
        &[ws.clone(), put.clone()])?;
    query("INSERT INTO movements(workspace,id,date,sku,kind,qty,memo,bin,counted,po,rev)
        SELECT ?1,value->>'id',value->>'date',value->>'sku',
            iif(value->>'name' IS NOT NULL,'opening',coalesce(value->>'kind','adjust')),
            value->>'qty',value->>'memo',value->>'bin',value->>'count',value->>'po',?3 FROM json_each(?2) ORDER BY key",
        &[ws.clone(), put, rev.clone()])?;
    // Replay each product touched. Stock never drops below zero, and a count
    // equals the units on hand once it is applied.
    none("WITH run AS (
        SELECT kind,counted,rev,sum(qty) OVER w AS stock,row_number() OVER w AS n FROM movements
        WHERE workspace=?1 AND sku IN (SELECT sku FROM movements WHERE workspace=?1 AND rev=?2)
        WINDOW w AS (PARTITION BY sku ORDER BY seq))
        SELECT 1 FROM run WHERE rev=?2 AND (stock NOT BETWEEN 0 AND 1000000 OR counted<>stock OR (kind='opening')<>(n=1)) LIMIT 1",
        &[ws.clone(), rev.clone()], STALE)?;
    // Replay each order line touched. Nothing arrives beyond what is open.
    none("WITH run AS (
        SELECT m.kind,m.rev,l.ordered,sum(qty) OVER w AS received,sum(kind='cancel') OVER w AS canceled,row_number() OVER w AS n
        FROM movements m JOIN order_lines l ON l.workspace=m.workspace AND l.po=m.po AND l.sku=m.sku
        WHERE m.workspace=?1 AND m.po IN (SELECT po FROM movements WHERE workspace=?1 AND rev=?2)
        WINDOW w AS (PARTITION BY m.po,m.sku ORDER BY seq))
        SELECT 1 FROM run WHERE rev=?2 AND (received>ordered OR (kind='order')<>(n=1)
            OR canceled>1 OR (canceled=1 AND (kind<>'cancel' OR received=ordered))) LIMIT 1",
        &[ws.clone(), rev.clone()], STALE)?;
    query("UPDATE products AS p SET bin=(SELECT bin FROM movements m WHERE m.workspace=p.workspace AND m.sku=p.sku AND kind='move' ORDER BY seq DESC LIMIT 1)
        WHERE workspace=?1 AND sku IN (SELECT sku FROM movements WHERE workspace=?1 AND rev=?2 AND kind='move')",
        &[ws, rev])?;
    Ok(())
}

// Optional fields that are not set are left out.
const MOVEMENT: &str = "json_patch('{}',json_object('id',m.id,'date',m.date,'sku',m.sku,'qty',m.qty,'memo',m.memo,
    'kind',iif(m.kind IN ('opening','adjust'),NULL,m.kind),'bin',m.bin,'count',m.counted,'po',m.po,
    'name',iif(m.kind='opening',p.name,NULL),'min',iif(m.kind='opening',p.reorder_point,NULL),'cost',iif(m.kind='opening',p.cost,NULL),
    'supplier',iif(m.kind='order',o.supplier,NULL),'due',iif(m.kind='order',o.due,NULL),'ordered',iif(m.kind='order',l.ordered,NULL)))";
const MOVEMENTS: &str = "movements m JOIN products p ON p.workspace=m.workspace AND p.sku=m.sku
    LEFT JOIN purchase_orders o ON o.workspace=m.workspace AND o.po=m.po
    LEFT JOIN order_lines l ON l.workspace=m.workspace AND l.po=m.po AND l.sku=m.sku";
fn export(ws: i64, since: i64) -> ResultOf<String> {
    let rows = one(&format!("SELECT json_group_array(json({MOVEMENT}) ORDER BY m.seq) FROM {MOVEMENTS} WHERE m.workspace=? AND m.rev>?"),
        &[Integer(ws), Integer(since)])?;
    Ok(format!("{{\"rows\":{rows}}}"))
}
// Stock and open orders cover everything. Movements are the latest 200.
fn report(ws: i64, args: &Value) -> ResultOf<String> {
    let sku = args["sku"].as_str().map_or(db::Value::Null, txt);
    let products = one("SELECT json_group_array(json_object('sku',sku,'name',name,'bin',bin,'reorder_point',reorder_point,'cost',cost,'on_hand',
        (SELECT sum(qty) FROM movements m WHERE m.workspace=p.workspace AND m.sku=p.sku),
        'issued_last_28_days',(SELECT -coalesce(sum(qty),0) FROM movements m WHERE m.workspace=p.workspace AND m.sku=p.sku
            AND kind='adjust' AND qty<0 AND date>date('now','-28 days'))) ORDER BY sku)
        FROM products p WHERE workspace=?1 AND (?2 IS NULL OR sku=?2)",
        &[Integer(ws), sku.clone()])?;
    let orders = one("SELECT json_group_array(json_object('po',po,'supplier',supplier,'due',due,'sku',sku,'ordered',ordered,'received',received,'open',ordered-received) ORDER BY due,po,sku)
        FROM (SELECT l.po,o.supplier,o.due,l.sku,l.ordered,sum(m.qty) AS received,sum(m.kind='cancel') AS canceled
            FROM order_lines l JOIN purchase_orders o ON o.workspace=l.workspace AND o.po=l.po
            JOIN movements m ON m.workspace=l.workspace AND m.po=l.po AND m.sku=l.sku
            WHERE l.workspace=?1 AND (?2 IS NULL OR l.sku=?2) GROUP BY l.po,l.sku) WHERE canceled=0 AND received<ordered",
        &[Integer(ws), sku.clone()])?;
    let latest = one(&format!("SELECT json_group_array(json(row) ORDER BY seq) FROM (SELECT m.seq,{MOVEMENT} AS row FROM {MOVEMENTS}
        WHERE m.workspace=?1 AND (?2 IS NULL OR m.sku=?2) ORDER BY m.seq DESC LIMIT 200)"),
        &[Integer(ws), sku])?;
    Ok(format!("\"products\":{products},\"open_orders\":{orders},\"latest_movements\":{latest}"))
}

#[cfg(test)]
fn line(id: &str, sku: &str, qty: i64, extra: Value) -> Value {
    let mut row = json!({"id":id,"date":"2026-01-01","sku":sku,"qty":qty,"memo":"Test"});
    for (k, v) in extra.as_object().into_iter().flatten() {
        row[k] = v.clone();
    }
    row
}
#[cfg(test)]
fn sample() -> Value {
    let opening = |sku: &str| line(sku, sku, 10, json!({"name":"Wire","bin":"B","min":4,"cost":35}));
    json!({"rows":{"put":[opening("A"), opening("B")]}})
}

#[cfg(test)]
mod inventory {
    use super::{harness::*, *};
    fn add(seen: &Value, rows: Value) -> ResultOf<Value> {
        save("ann", seen, json!({"rows":{"put":rows}}))
    }
    fn order(id: &str, sku: &str) -> Value {
        line(id, sku, 0, json!({"kind":"order","po":"PO-1","supplier":"ABC","due":"2026-02-01","ordered":5}))
    }
    fn receipt(id: &str, sku: &str, qty: i64) -> Value {
        line(id, sku, qty, json!({"kind":"receipt","po":"PO-1"}))
    }

    #[test]
    fn a_move_changes_the_bin_and_never_the_stock() {
        let s = seed("ann", sample()).unwrap();
        assert_eq!(s["data"]["rows"], sample()["rows"]["put"]);
        assert!(add(&s, json!([line("m", "A", 1, json!({"kind":"move","bin":"C-05"}))])).is_err());
        assert!(add(&s, json!([line("m", "A", 0, json!({"kind":"move"}))])).is_err());
        add(&s, json!([line("m", "A", 0, json!({"kind":"move","bin":"C-05"}))])).unwrap();
        let r = call("ann", "/api/tools/read_stockroom", json!({"arguments":{"sku":"A"}})).unwrap();
        assert_eq!((&r["products"][0]["bin"], &r["products"][0]["on_hand"]), (&json!("C-05"), &json!(10)));
        // The journal still says where the product started.
        assert_eq!(state("ann")["data"]["rows"][0]["bin"], "B");
    }

    #[test]
    fn stock_never_drops_below_zero() {
        let s = seed("ann", sample()).unwrap();
        assert!(add(&s, json!([line("x", "A", -11, Value::Null)])).is_err());
        assert!(add(&s, json!([line("x", "A", -8, Value::Null), line("y", "A", -3, Value::Null)])).is_err());
        assert!(add(&s, json!([line("x", "A", 0, Value::Null)])).is_err());
        assert!(add(&s, json!([line("x", "missing", 1, Value::Null)])).is_err());
        add(&s, json!([line("x", "A", -10, Value::Null)])).unwrap();
        // Another tab still showing ten units cannot issue them again.
        assert_eq!(add(&s, json!([line("y", "A", -1, Value::Null)])).unwrap_err(), STALE);
    }

    #[test]
    fn receipts_close_each_order_line_and_never_exceed_it() {
        let s = seed("ann", sample()).unwrap();
        assert!(add(&s, json!([receipt("0", "A", 1)])).is_err());
        let mut other = order("2", "B");
        other["supplier"] = json!("DEF");
        assert!(add(&s, json!([order("1", "A"), other])).is_err(), "one order has one supplier");
        let s = add(&s, json!([order("1", "A"), order("2", "B")])).unwrap();
        assert!(add(&s, json!([order("9", "A")])).is_err());
        let s = add(&s, json!([receipt("3", "A", 3)])).unwrap();
        assert!(add(&s, json!([receipt("4", "A", 3)])).is_err());
        let s = add(&s, json!([receipt("4", "B", 5)])).unwrap();
        let r = call("ann", "/api/tools/read_stockroom", json!({"arguments":{}})).unwrap();
        assert_eq!(r["open_orders"].as_array().unwrap().len(), 1);
        assert_eq!(r["open_orders"][0]["open"], 2);
        let cancel = |id: &str, sku: &str| line(id, sku, 0, json!({"kind":"cancel","po":"PO-1"}));
        assert!(add(&s, json!([cancel("5", "B")])).is_err(), "nothing left to cancel");
        let s = add(&s, json!([cancel("5", "A")])).unwrap();
        assert!(add(&s, json!([receipt("6", "A", 1)])).is_err());
        assert!(add(&s, json!([cancel("6", "A")])).is_err());
    }

    #[test]
    fn a_shelf_count_is_saved_whole_or_not_at_all() {
        let s = seed("ann", sample()).unwrap();
        let count = |sku: &str, units: i64| line(&format!("count{sku}"), sku, -2, json!({"kind":"count","count":units}));
        assert!(add(&s, json!([count("A", 8), count("B", 9)])).is_err());
        assert_eq!(state("ann")["data"], s["data"]);
        add(&s, json!([count("A", 8), count("B", 8)])).unwrap();
    }

    #[test]
    fn ten_thousand_movements_fit_and_an_edit_still_returns_one() {
        let s = seed("ann", sample()).unwrap();
        let rows: Vec<_> = (0..10_000).map(|n| line(&format!("n{n}"), "A", if n % 2 == 0 { 1 } else { -1 }, Value::Null)).collect();
        let mut seen = s;
        for part in rows.chunks(2_000) {
            seen = add(&seen, json!(part)).unwrap();
        }
        let last = add(&seen, json!([line("last", "A", 1, Value::Null)])).unwrap();
        assert_eq!(last["data"]["rows"].as_array().unwrap().len(), 1);
        assert_eq!(state("ann")["data"]["rows"].as_array().unwrap().len(), 10_003);
    }
}
