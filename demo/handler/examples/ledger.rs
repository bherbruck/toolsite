const KIND: &str = "ledger";
const TEAMMATES: &[(i64, &str)] = &[];
include!("../src/work.rs");

// The immutable journal is the only source of truth. Rebuild invoice balances
// from it so two payments cannot spend the same remaining receivable.
fn valid_extra(doc: &Value, old: &Value, _: &[Value]) -> bool {
    use std::collections::{HashMap, HashSet};
    struct Bill<'a> {
        paid: i64,
        total: i64,
        last: &'a str,
        void: bool,
    }
    let mut numbers = HashSet::new();
    let mut invoices = HashMap::new();
    let rows = doc["rows"].as_array().unwrap();
    for (i, r) in rows.iter().enumerate() {
        // Basic fields and reversal pairs were validated by work.rs.
        let amount = r["amount"].as_i64().unwrap();
        let date_str = r["date"].as_str().unwrap();
        let reversal = !r["reverse"].is_null();
        let original = if reversal {
            if !r["invoice"].is_null() || !r["payment"].is_null() {
                return false;
            }
            rows[..i].iter().find(|p| p["id"] == r["reverse"]).unwrap()
        } else {
            r
        };
        let bill = &original["invoice"];
        if !bill.is_null() && !reversal {
            let Some(lines) = bill["items"].as_array() else {
                return false;
            };
            if r["debit"] != 1
                || r["credit"] != 5
                || !r["payment"].is_null()
                || !num(&bill["number"], 1, 999_999)
                || !numbers.insert(bill["number"].as_i64().unwrap())
                || !text(&bill["customer"], 80)
                || !text(&bill["seller"], 80)
                || !date(&bill["due"])
                || bill["due"].as_str().unwrap() < date_str
                || !(1..=20).contains(&lines.len())
                || !lines.iter().all(|l| {
                    text(&l["name"], 80)
                        && num(&l["quantity"], 1, 100_000)
                        && num(&l["price"], 1, 1_000_000_000)
                })
                || lines
                    .iter()
                    .map(|l| l["quantity"].as_i64().unwrap() * l["price"].as_i64().unwrap())
                    .sum::<i64>()
                    != amount
            {
                return false;
            }
            invoices.insert(
                r["id"].as_str().unwrap(),
                Bill {
                    paid: 0,
                    total: amount,
                    last: date_str,
                    void: false,
                },
            );
            continue;
        }
        let target = if !bill.is_null() {
            &original["id"]
        } else if !original["payment"].is_null() {
            if original["debit"] != 0 || original["credit"] != 1 {
                return false;
            }
            &original["payment"]
        } else {
            continue; // Includes all pre-invoice journals.
        };
        let Some(b) = target.as_str().and_then(|k| invoices.get_mut(k)) else {
            return false;
        };
        // Chronological posting preserves the balance at every reporting cutoff.
        if b.void || b.last > date_str {
            return false;
        }
        b.last = date_str;
        if !bill.is_null() {
            if b.paid != 0 {
                return false;
            }
            b.void = true;
        } else {
            b.paid += if reversal { -amount } else { amount };
            if b.paid > b.total || b.paid < 0 {
                return false;
            }
        }
    }
    valid_statements(doc, old, rows)
}

#[cfg(test)]
mod invoicing {
    use super::*;

    #[test]
    fn invoice_controls() {
        let invoice = json!({"id":"i","debit":1,"credit":5,"amount":3000,"date":"2026-03-04","memo":"Order",
            "invoice":{"customer":"Buyer","seller":"Maker","number":1,"due":"2026-04-01",
            "items":[{"name":"Books","quantity":2,"price":1500}]}});
        let payment = json!({"id":"p","payment":"i","debit":0,"credit":1,"amount":2000,"date":"2026-03-05","memo":"Check"});
        let reverse = json!({"id":"r","reverse":"p","debit":1,"credit":0,"amount":2000,"date":"2026-03-06","memo":"Correction"});
        let void = json!({"id":"v","reverse":"i","debit":5,"credit":1,"amount":3000,"date":"2026-03-07","memo":"Void"});
        let ok = |rows: Value| valid(&json!({"rows":rows}), &Value::Null, &[]);
        assert!(ok(json!([invoice, payment])));
        assert!(!ok(json!([invoice, payment, void])));
        assert!(ok(json!([invoice, payment, reverse, void])));
        let mut other = payment.clone();
        other["id"] = json!("other");
        assert!(!ok(json!([invoice, payment, other])));
        other["amount"] = json!(1000);
        assert!(ok(json!([invoice, payment, other])));
        assert!(!ok(json!([invoice, void, other])));
        other["date"] = json!("2026-03-02");
        assert!(!ok(json!([invoice, other])));
        let mut duplicate = invoice.clone();
        duplicate["id"] = json!("duplicate");
        assert!(!ok(json!([invoice, duplicate])));
        duplicate["amount"] = json!(1000);
        assert!(!ok(json!([duplicate])));
    }
}

// Reconcile in cents. Each closing balance carries into the next statement,
// while unselected cash entries remain available regardless of posting date.
fn valid_statements(doc: &Value, old: &Value, rows: &[Value]) -> bool {
    if doc["statements"] == old["statements"] {
        return true;
    }
    let Some(statements) = doc["statements"].as_array() else {
        return false;
    };
    let prior = old["statements"].as_array().map_or(&[][..], Vec::as_slice);
    // A new workspace may start with closed statements. After that, close one at a time.
    if !old.is_null()
        && (!statements.starts_with(prior)
            || statements.len() != prior.len() + 1
            || old["rows"] != doc["rows"])
    {
        return false;
    }
    let mut cash = std::collections::HashMap::new();
    for row in rows {
        if row["debit"] == 0 || row["credit"] == 0 {
            cash.insert(row["id"].as_str().unwrap(), row);
        }
    }
    let mut balance = 0;
    let mut last = "";
    for s in statements {
        let Some(ids) = s["ids"].as_array() else {
            return false;
        };
        let end = s["date"].as_str().unwrap_or("");
        if !date(&s["date"]) || end <= last || ids.is_empty() {
            return false;
        }
        last = end;
        for id in ids {
            let Some(row) = id.as_str().and_then(|k| cash.remove(k)) else {
                return false;
            };
            if row["date"].as_str().unwrap() > end {
                return false;
            }
            let amount = row["amount"].as_i64().unwrap();
            balance += if row["debit"] == 0 { amount } else { -amount };
        }
        if s["balance"] != balance {
            return false;
        }
    }
    true
}

#[test]
fn closed_statements_are_immutable_and_balance_in_cents() {
    let old = json!({"rows":[
     {"id":"a","date":"2026-03-01","memo":"Deposit","debit":0,"credit":5,"amount":3000},
     {"id":"b","date":"2026-03-04","memo":"Expense","debit":7,"credit":0,"amount":250},
     {"id":"c","date":"2026-03-04","memo":"Bill","debit":7,"credit":3,"amount":250}
    ]});
    let mut doc = old.clone();
    let first = json!({"date":"2026-03-03","balance":3000,"ids":["a"]});
    doc["statements"] = json!([first]);
    assert!(valid(&doc, &old, &[]));
    assert!(!valid(&old, &doc, &[]));
    let second = json!({"date":"2026-04-03","balance":2750,"ids":["b"]});
    let mut next = doc.clone();
    next["statements"] = json!([first, second]);
    assert!(valid(&next, &doc, &[]));
    next["statements"][1]["ids"] = json!(["c"]);
    assert!(!valid(&next, &doc, &[]));
    next["statements"][1]["ids"] = json!(["a"]);
    next["statements"][1]["balance"] = json!(6000);
    assert!(!valid(&next, &doc, &[]));
    doc["statements"][0]["balance"] = json!(2999);
    assert!(!valid(&doc, &old, &[]));
    doc["statements"][0]["ids"] = json!(["a", "b"]);
    doc["statements"][0]["balance"] = json!(2750);
    assert!(!valid(&doc, &old, &[]));
}
