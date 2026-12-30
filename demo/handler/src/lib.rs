//! Stateless models shared by the app screens and their read-only MCP tools.
wit_bindgen::generate!({path: "../../wit", world: "app"});
use serde_json::{json, Value};
struct Scenario;
export!(Scenario);

impl Guest for Scenario {
    fn handle(req: Request) -> Response {
        let bad = json!({"error":"Use the declared scenario inputs and ranges."});
        let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
        let args = &body["arguments"];
        let result = if req.method == "POST" && args.is_object() {
            match req.path.as_str() {
                "/api/tools/plan_route" => route(args),
                "/api/tools/schedule_shift" => production(args),
                "/api/tools/forecast_cash" => cash(args),
                _ => None,
            }
        } else {
            None
        };
        Response {
            status: if result.is_some() { 200 } else { 400 },
            headers: vec![
                ("content-type".into(), "application/json".into()),
                ("cache-control".into(), "no-store".into()),
            ],
            body: result.unwrap_or(bad).to_string().into_bytes(),
        }
    }
}
fn number(a: &Value, key: &str, default: i64, min: i64, max: i64) -> Option<i64> {
    let n = match a.get(key) {
        None => default,
        Some(v) => v.as_i64()?,
    };
    (min..=max).contains(&n).then_some(n)
}

// Map units are 25 metres. Roads follow a grid, with two river crossings.
const STOPS: [(&str, i64, i64, i64, i64); 7] = [
    ("East Yard", 524, 324, 0, 0),
    ("Orchard", 116, 82, 600, 9),
    ("Museum", 423, 66, 575, 7),
    ("West Pier", 232, 306, 590, 12),
    ("Canal Market", 374, 203, 570, 8),
    ("Hillcrest", 172, 184, 635, 8),
    ("Foundry", 557, 156, 555, 10),
];
fn leg(from: usize, to: usize, closed: bool) -> (i64, i64) {
    let (_, x, y, _, _) = STOPS[from];
    let (_, u, v, _, _) = STOPS[to];
    if (x < 320) == (u < 320) {
        return ((x - u).abs() + (y - v).abs(), 0);
    }
    let via = |h: i64| (x - u).abs() + (y - h).abs() + (v - h).abs();
    if !closed && via(100) < via(300) {
        (via(100), 100)
    } else {
        (via(300), 300)
    }
}
fn drive(
    order: &[usize],
    start: i64,
    traffic: i64,
    closed: bool,
    mut rows: Option<&mut Vec<Value>>,
) -> (i64, i64, i64, i64) {
    let (mut prev, mut clock, mut dist, mut late, mut delay) = (0, start, 0, 0, 0);
    for &id in order.iter().chain([0].iter()) {
        let (units, bridge) = leg(prev, id, closed);
        let (name, x, y, due, service) = STOPS[id];
        clock += (units * traffic + 1599) / 1600;
        dist += units;
        let behind = if id > 0 { (clock - due).max(0) } else { 0 };
        if behind > 0 {
            late += 1;
            delay += behind;
        }
        if let Some(ref mut out) = rows {
            out.push(json!({"id":id,"name":name,"x":x,"y":y,"bridge":bridge,
            "arrival":clock,"due":due,"service":service,"late":behind}));
        }
        clock += service;
        prev = id;
    }
    (late, delay, clock, dist)
}
fn permutations(p: &mut [usize], n: usize, f: &mut impl FnMut(&[usize])) {
    if n == p.len() {
        f(p);
        return;
    }
    for i in n..p.len() {
        p.swap(n, i);
        permutations(p, n + 1, f);
        p.swap(n, i);
    }
}
fn route(a: &Value) -> Option<Value> {
    let start = number(a, "depart", 480, 450, 540)?;
    let traffic = number(a, "traffic", 100, 80, 180)?;
    let closed = a.get("closure").unwrap_or(&Value::Bool(false)).as_bool()?;
    let mut order = [1, 2, 3, 4, 5, 6];
    if let Some(val) = a.get("order") {
        if val.as_array()?.len() != 6 {
            return None;
        }
        for (i, id) in order.iter_mut().enumerate() {
            *id = val[i].as_u64()?.try_into().ok()?;
        }
        let mut check = order;
        check.sort();
        if check != [1, 2, 3, 4, 5, 6] {
            return None;
        }
    }
    if a.get("optimize").unwrap_or(&Value::Bool(true)).as_bool()? {
        let mut best = drive(&order, start, traffic, closed, None);
        permutations(&mut order.clone(), 0, &mut |p| {
            let score = drive(p, start, traffic, closed, None);
            if score < best {
                best = score;
                order.copy_from_slice(p);
            }
        });
    }
    let mut stops = vec![];
    let (late, delay, end, dist) = drive(&order, start, traffic, closed, Some(&mut stops));
    Some(
        json!({"order":order,"stops":stops,"late":late,"delayMinutes":delay,"finish":end,
        "distanceKm":dist as f64/40.0,"timeUnit":"Minutes from midnight, local time","sample":true}),
    )
}

// Nine orders on three parallel presses. Durations include setup.
// All times in minutes since the start of the 08:00 shift.
fn production(a: &Value) -> Option<Value> {
    let down = number(a, "downtime", 75, 0, 180)?;
    let pace = number(a, "speed", 100, 75, 125)?;
    let priority = number(a, "priority", 0, 0, 9)? as usize;
    let rule = a.get("rule").map_or(Some("due"), Value::as_str)?;
    let jobs = [
        ("Cedar", 130, 290),
        ("Ferry", 90, 155),
        ("Briar", 150, 350),
        ("Lake", 120, 180),
        ("Plaza", 70, 190),
        ("Vine", 110, 365),
        ("Beacon", 145, 440),
        ("South", 95, 480),
        ("Ridge", 135, 465),
    ];
    let mut order: Vec<_> = (0..jobs.len()).collect();
    match rule {
        "due" => order.sort_by_key(|&i| jobs[i].2),
        "short" => order.sort_by_key(|&i| jobs[i].1),
        "queue" => {}
        _ => return None,
    }
    if priority > 0 {
        order.retain(|i| i + 1 != priority);
        order.insert(0, priority - 1);
    }
    let mut lines = [0, 0, 0];
    let mut busy = 0;
    let mut late = 0;
    let mut rows = vec![];
    for i in order {
        let (name, base, due) = jobs[i];
        let length = (base * 100 + pace - 1) / pace;
        let (start, line) = (0..3)
            .map(|l| {
                let t = lines[l];
                (
                    if l == 1 && down > 0 && t < 120 + down && t + length > 120 {
                        120 + down
                    } else {
                        t
                    },
                    l,
                )
            })
            .min()?;
        let end = start + length;
        lines[line] = end;
        busy += length;
        if end > due {
            late += 1;
        }
        rows.push(json!({"name":name,"id":i+1,"start":start,"end":end,"due":due,"line":line+1,"late":(end-due).max(0)}));
    }
    let finish = *lines.iter().max()?;
    Some(
        json!({"jobs":rows,"finish":finish,"late":late,"overtime":(finish-480).max(0),
        "loadPct":(busy*100)/(1440-down),"timeUnit":"Minutes since 08:00","sample":true}),
    )
}

// All inputs and outputs in whole USD except percentage changes.
fn cash(a: &Value) -> Option<Value> {
    let mut balance = number(a, "opening", 180000, 20000, 400000)?;
    let growth = number(a, "sales", 0, -30, 40)?;
    let expenses = number(a, "costs", 0, -20, 30)?;
    let delay = number(a, "delay", 0, 0, 3)? as usize;
    let spend = number(a, "purchase", 65000, 0, 150000)?;
    let timing = number(a, "week", 6, 1, 13)? as usize;
    let incoming = [
        42000, 53000, 37000, 68000, 50000, 42000, 55000, 67000, 41000, 56000, 51000, 75000, 61000,
    ];
    let mut weeks = vec![];
    let mut low = i64::MAX;
    let mut trough = 0;
    for w in 0..13 {
        let receipts = if w < delay {
            0
        } else {
            incoming[w - delay] * (100 + growth) / 100
        };
        let fixed = if w % 4 == 0 { 23000 } else { 0 };
        let payroll = if w % 2 == 1 { 38000 } else { 0 };
        let running = (23500 + fixed + payroll) * (100 + expenses) / 100;
        let capex = if w + 1 == timing { spend } else { 0 };
        balance += receipts - running - capex;
        if balance < low {
            low = balance;
            trough = w + 1;
        }
        weeks.push(json!({"week":w+1,"receipts":receipts,"operating":running,"purchase":capex,"balance":balance}));
    }
    Some(
        json!({"weeks":weeks,"low":low,"lowWeek":trough,"closing":balance,"currency":"USD","sample":true}),
    )
}
