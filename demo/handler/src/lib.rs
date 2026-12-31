//! Stateless models shared by the app screens and their read-only MCP tools.
wit_bindgen::generate!({path: "../../wit", world: "app"});
use serde_json::{json, Value};
mod cash;
mod press;
mod routes;
struct Scenario;
export!(Scenario);

impl Guest for Scenario {
    fn handle(req: Request) -> Response {
        let bad = json!({"error":"Use the declared scenario inputs and ranges."});
        let body: Value = serde_json::from_slice(&req.body).unwrap_or_default();
        let args = &body["arguments"];
        let result = if req.method == "POST" && args.is_object() {
            match req.path.as_str() {
                "/api/tools/plan_route" => routes::plan(args),
                "/api/tools/schedule_shift" => press::schedule(args),
                "/api/tools/forecast_cash" => cash::forecast(args),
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

/// Deterministic, so the same inputs always give a visitor and their AI the same answer.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 20) as usize % n
    }
    /// Approximately normal with mean 0 and deviation 1.
    fn normal(&mut self) -> f64 {
        (0..12)
            .map(|_| (self.next() >> 32) as f64 / 4294967296.0)
            .sum::<f64>()
            - 6.0
    }
}
/// Reads a complete manual plan: every ID from 1 to `count` exactly once.
fn lanes(value: &Value, most: usize, count: usize) -> Option<Vec<Vec<usize>>> {
    let list = value.as_array()?;
    if list.is_empty() || list.len() > most {
        return None;
    }
    let mut seen = vec![false; count + 1];
    seen[0] = true;
    let mut out = vec![];
    for lane in list {
        let mut ids = vec![];
        for id in lane.as_array()? {
            let id = id.as_u64()? as usize;
            if *seen.get(id)? {
                return None;
            }
            seen[id] = true;
            ids.push(id);
        }
        out.push(ids);
    }
    seen.iter().all(|s| *s).then_some(out)
}
/// Improve lanes by moving or swapping items until nothing helps, restarting
/// from shaken copies of the best plan. `cost` scores one lane.
fn improve(
    start: Vec<Vec<usize>>,
    restarts: usize,
    cost: &impl Fn(usize, &[usize]) -> i64,
) -> Vec<Vec<usize>> {
    let total = |plan: &[Vec<usize>]| -> i64 {
        plan.iter().enumerate().map(|(i, lane)| cost(i, lane)).sum()
    };
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut best = start;
    let mut best_cost = total(&best);
    for round in 0..=restarts {
        let mut plan = best.clone();
        if round > 0 {
            for _ in 0..2 + round % 4 {
                let from = random.below(plan.len());
                if plan[from].is_empty() {
                    continue;
                }
                let at = random.below(plan[from].len());
                let item = plan[from].remove(at);
                let to = random.below(plan.len());
                let at = random.below(plan[to].len() + 1);
                plan[to].insert(at, item);
            }
        }
        let mut costs: Vec<i64> = plan.iter().enumerate().map(|(i, l)| cost(i, l)).collect();
        while step(&mut plan, &mut costs, cost) {}
        let score = costs.iter().sum();
        if score < best_cost {
            best_cost = score;
            best = plan;
        }
    }
    best
}
fn step(
    plan: &mut [Vec<usize>],
    costs: &mut [i64],
    cost: &impl Fn(usize, &[usize]) -> i64,
) -> bool {
    let mut improved = false;
    for a in 0..plan.len() {
        let mut i = 0;
        while i < plan[a].len() {
            let item = plan[a].remove(i);
            let without = cost(a, &plan[a]);
            let mut best = (costs[a], a, i);
            for b in 0..plan.len() {
                let rest = if a == b { 0 } else { without - costs[b] };
                for j in 0..=plan[b].len() {
                    plan[b].insert(j, item);
                    let score = cost(b, &plan[b]) + rest;
                    plan[b].remove(j);
                    if score < best.0 {
                        best = (score, b, j);
                    }
                }
            }
            plan[best.1].insert(best.2, item);
            if (best.1, best.2) != (a, i) {
                costs[a] = cost(a, &plan[a]);
                costs[best.1] = cost(best.1, &plan[best.1]);
                improved = true;
            }
            i += 1;
        }
        for b in a + 1..plan.len() {
            for i in 0..plan[a].len() {
                for j in 0..plan[b].len() {
                    let (x, y) = (plan[a][i], plan[b][j]);
                    (plan[a][i], plan[b][j]) = (y, x);
                    let next = (cost(a, &plan[a]), cost(b, &plan[b]));
                    if next.0 + next.1 < costs[a] + costs[b] {
                        (costs[a], costs[b]) = next;
                        improved = true;
                    } else {
                        (plan[a][i], plan[b][j]) = (x, y);
                    }
                }
            }
        }
    }
    improved
}
