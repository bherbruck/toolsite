const KIND: &str = "stockroom";
const TEAMMATES: &[(i64, &str)] = &[];
include!("../src/work.rs");

// Every change is a journal entry. Older openings and adjustments have no
// "kind". Orders reserve inbound quantities without changing physical stock.
fn valid_extra(doc: &Value, old: &Value, _: &[Value]) -> bool {
    use std::collections::{HashMap, HashSet};
    let Some(rows) = doc["rows"].as_array() else {
        return false;
    };
    let prior = old["rows"].as_array().map_or(&[][..], Vec::as_slice);
    if rows.len() <= prior.len() || !rows.starts_with(prior) {
        return false;
    }
    let mut ids = HashSet::new();
    let mut stock = HashMap::<&str, i64>::new();
    let mut orders = HashMap::new();
    let mut remaining = HashMap::new();
    for (idx, r) in rows.iter().enumerate() {
        if !text(&r["id"], 48)
            || !ids.insert(r["id"].as_str())
            || !date(&r["date"])
            || !text(&r["sku"], 24)
            || !num(&r["qty"], -1_000_000, 1_000_000)
        {
            return false;
        }
        let sku = r["sku"].as_str().unwrap();
        let qty = r["qty"].as_i64().unwrap();
        let Some(balance) = stock.get_mut(sku) else {
            if !r["kind"].is_null()
                || qty < 0
                || !text(&r["name"], 60)
                || !text(&r["bin"], 24)
                || !num(&r["min"], 0, 1_000_000)
                || !num(&r["cost"], 0, 10_000_000)
            {
                return false;
            }
            stock.insert(sku, qty);
            continue;
        };
        *balance += qty;
        if !(0..=1_000_000).contains(balance) || !r["name"].is_null() || !text(&r["memo"], 80) {
            return false;
        }
        let po = r["po"].as_str().unwrap_or_default();
        let ok = match r["kind"].as_str() {
            None => r["kind"].is_null() && qty != 0,
            Some("move") => qty == 0 && text(&r["bin"], 24),
            Some("count") => r["count"].as_i64() == Some(*balance),
            Some("order") => {
                // A multi-line order has one supplier and delivery date, and
                // cannot be extended by a subsequent save.
                let terms = (&r["supplier"], &r["due"], idx < prior.len());
                qty == 0
                    && text(&r["po"], 24)
                    && text(&r["supplier"], 60)
                    && num(&r["ordered"], 1, 1_000_000)
                    && date(&r["due"])
                    && r["due"].as_str() >= r["date"].as_str()
                    && *orders.entry(po).or_insert(terms) == terms
                    && remaining
                        .insert((po, sku), r["ordered"].as_i64().unwrap())
                        .is_none()
            }
            Some("receipt" | "cancel") => {
                let Some(open) = remaining.get_mut(&(po, sku)) else {
                    return false;
                };
                if *open == 0 {
                    return false;
                }
                if r["kind"] == "cancel" {
                    *open = 0;
                    qty == 0
                } else {
                    *open -= qty;
                    qty > 0 && *open >= 0
                }
            }
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod inventory_tests {
    use super::*;
    fn line(id: &str, sku: &str, qty: i64) -> Value {
        json!({"id":id,"date":"2026-01-01","sku":sku,"qty":qty,"memo":"Test"})
    }
    fn opening(sku: &str) -> Value {
        let mut row = line(sku, sku, 10);
        row["name"] = json!("Wire");
        row["bin"] = json!("B");
        row["min"] = json!(4);
        row["cost"] = json!(35);
        row
    }
    #[test]
    fn moving_bins_never_changes_stock() {
        let mut row = line("m", "A", 0);
        row["kind"] = json!("move");
        row["bin"] = json!("C-05");
        let ok = |row: &Value| valid(&json!({"rows":[opening("A"), row]}), &Value::Null, &[]);
        assert!(ok(&row));
        row["qty"] = json!(1);
        assert!(!ok(&row));
        row["qty"] = json!(0);
        row["bin"] = Value::Null;
        assert!(!ok(&row));
    }
    fn order(id: &str, sku: &str) -> Value {
        let mut row = line(id, sku, 0);
        row["kind"] = json!("order");
        row["po"] = json!("PO-1");
        row["due"] = json!("2026-02-01");
        row["supplier"] = json!("ABC");
        row["ordered"] = json!(5);
        row
    }
    #[test]
    fn reconcile_partial_receipts_by_line_and_close_balance() {
        let mut old = json!({"rows":[opening("A"),opening("B")]});
        let mut doc = old.clone();
        doc["rows"]
            .as_array_mut()
            .unwrap()
            .extend([order("1", "A"), order("2", "B")]);
        assert!(valid(&doc, &old, &[]));
        old = doc.clone();
        let mut entry = line("3", "A", 3);
        entry["kind"] = json!("receipt");
        entry["po"] = json!("PO-1");
        doc["rows"].as_array_mut().unwrap().push(entry.clone());
        assert!(valid(&doc, &old, &[]));
        old = doc.clone();
        entry["id"] = json!("4");
        doc["rows"].as_array_mut().unwrap().push(entry.clone());
        assert!(!valid(&doc, &old, &[]));
        doc["rows"][5]["sku"] = json!("B");
        assert!(valid(&doc, &old, &[]));
        doc["rows"][5]["kind"] = json!("cancel");
        doc["rows"][5]["qty"] = json!(0);
        assert!(valid(&doc, &old, &[]));
        old = doc.clone();
        entry["id"] = json!("5");
        entry["sku"] = json!("B");
        doc["rows"].as_array_mut().unwrap().push(entry);
        assert!(!valid(&doc, &old, &[]));
    }
    #[test]
    fn counts_are_atomic_and_match_journal() {
        let old = json!({"rows":[opening("A"),opening("B")]});
        let mut doc = old.clone();
        for sku in ["A", "B"] {
            let mut r = line(&format!("count{sku}"), sku, -2);
            r["kind"] = json!("count");
            r["count"] = json!(8);
            doc["rows"].as_array_mut().unwrap().push(r);
        }
        assert!(valid(&doc, &old, &[]));
        doc["rows"][3]["count"] = json!(9);
        assert!(!valid(&doc, &old, &[]));
        doc["rows"][3]["count"] = json!(8);
        doc["rows"][0]["bin"] = json!("Rewritten");
        assert!(!valid(&doc, &old, &[]));
    }
}
