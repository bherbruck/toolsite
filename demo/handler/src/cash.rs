//! Thirteen weeks of cash, with a simulated range around the plan.
//! All amounts are whole USD.
use super::{number, Random};
use serde_json::{json, Value};

const WEEKS: usize = 13;
const INCOMING: [i64; WEEKS] = [
    42000, 53000, 37000, 68000, 50000, 42000, 55000, 67000, 41000, 56000, 51000, 75000, 61000,
];
const RUNS: usize = 600;
/// Loaded cost of one hire, paid with each biweekly payroll.
const HIRE: i64 = 3400;

pub fn forecast(a: &Value) -> Option<Value> {
    let opening = number(a, "opening", 180000, 20000, 400000)?;
    let growth = number(a, "sales", 0, -30, 40)?;
    let expenses = number(a, "costs", 0, -20, 30)?;
    let delay = number(a, "delay", 0, 0, 3)? as usize;
    let spend = number(a, "purchase", 65000, 0, 150000)?;
    let timing = number(a, "week", 6, 1, 13)? as usize;
    let hires = number(a, "hires", 0, 0, 8)?;
    let hire_week = number(a, "hireWeek", 4, 1, 13)? as usize;
    let floor = number(a, "floor", 50000, 0, 150000)?;
    let spread = number(a, "uncertainty", 15, 0, 40)? as f64 / 100.0;

    let mut receipts = [0; WEEKS];
    let mut operating = [0; WEEKS];
    let mut payroll = [0; WEEKS];
    for w in 0..WEEKS {
        if w >= delay {
            receipts[w] = INCOMING[w - delay] * (100 + growth) / 100;
        }
        let rent = if w % 4 == 0 { 23000 } else { 0 };
        operating[w] = (23500 + rent) * (100 + expenses) / 100;
        if w % 2 == 1 {
            let new = if w + 1 >= hire_week { hires * HIRE } else { 0 };
            payroll[w] = (38000 + new) * (100 + expenses) / 100;
        }
    }
    // Closing balances before the purchase answer both affordability questions.
    let mut before = [0; WEEKS];
    let mut balance = opening;
    for w in 0..WEEKS {
        balance += receipts[w] - operating[w] - payroll[w];
        before[w] = balance;
    }
    let lowest_from = |w: usize| *before[w..].iter().min().unwrap();
    let healthy = before[..timing - 1].iter().all(|b| *b >= floor);
    let affordable = if healthy {
        (lowest_from(timing - 1) - floor).max(0)
    } else {
        0
    };
    let earliest = (0..WEEKS)
        .find(|&w| lowest_from(w) - spend >= floor && before[..w].iter().all(|b| *b >= floor))
        .map(|w| w + 1);

    // Each run gets one demand shock for the quarter plus independent weekly
    // noise. Costs vary far less than receipts.
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut paths = vec![Vec::with_capacity(RUNS); WEEKS];
    let mut breaches = 0;
    let mut overdrawn = 0;
    for _ in 0..RUNS {
        let demand = random.normal() * spread * 0.5;
        let mut cash = opening as f64;
        let mut low = f64::MAX;
        for w in 0..WEEKS {
            let income = (1.0 + demand + random.normal() * spread).max(0.0);
            let outgo = 1.0 + random.normal() * spread * 0.2;
            cash += receipts[w] as f64 * income - operating[w] as f64 * outgo - payroll[w] as f64;
            if w + 1 == timing {
                cash -= spend as f64;
            }
            low = low.min(cash);
            paths[w].push(cash as i64);
        }
        breaches += usize::from(low < floor as f64);
        overdrawn += usize::from(low < 0.0);
    }
    let mut weeks = vec![];
    let (mut low, mut trough) = (i64::MAX, 0);
    for w in 0..WEEKS {
        let purchase = if w + 1 == timing { spend } else { 0 };
        balance = before[w] - if w + 1 >= timing { spend } else { 0 };
        if balance < low {
            (low, trough) = (balance, w + 1);
        }
        paths[w].sort_unstable();
        let at = |percent: usize| paths[w][(RUNS - 1) * percent / 100];
        weeks.push(
            json!({"week":w+1,"receipts":receipts[w],"operating":operating[w],"payroll":payroll[w],
            "purchase":purchase,"balance":balance,"p10":at(10),"p25":at(25),"p75":at(75),"p90":at(90)}),
        );
    }
    Some(
        json!({"weeks":weeks,"low":low,"lowWeek":trough,"closing":balance,"floor":floor,
        "riskPct":(breaches*100+RUNS/2)/RUNS,"overdrawnPct":(overdrawn*100+RUNS/2)/RUNS,
        "affordable":affordable,"earliestWeek":earliest,"runs":RUNS,"currency":"USD","sample":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn low(a: Value) -> i64 {
        forecast(&a).unwrap()["low"].as_i64().unwrap()
    }
    #[test]
    fn affordability_is_exact() {
        for week in 1..=13 {
            for delay in 0..=1 {
                let r = forecast(&json!({"week":week,"delay":delay,"purchase":0})).unwrap();
                let most = r["affordable"].as_i64().unwrap();
                if most == 0 || most > 149_999 {
                    continue;
                }
                let ask = |p: i64| low(json!({"week":week,"delay":delay,"purchase":p}));
                assert!(ask(most) >= 50000);
                assert!(ask(most + 1) < 50000);
            }
        }
    }
    #[test]
    fn the_simulated_range_brackets_the_plan_and_repeats() {
        let r = forecast(&json!({})).unwrap();
        assert_eq!(r, forecast(&json!({})).unwrap());
        for w in r["weeks"].as_array().unwrap() {
            assert!(w["p10"].as_i64() < w["balance"].as_i64());
            assert!(w["p90"].as_i64() > w["balance"].as_i64());
        }
        let certain = forecast(&json!({"uncertainty":0})).unwrap();
        assert_eq!(certain["weeks"][5]["p10"], certain["weeks"][5]["balance"]);
        let risk = |u: i64| {
            forecast(&json!({"uncertainty":u,"purchase":90000})).unwrap()["riskPct"].as_i64()
        };
        assert!(risk(5) < risk(40));
    }
    #[test]
    fn hires_only_cost_from_their_start_week() {
        let r = forecast(&json!({"hires":2,"hireWeek":6})).unwrap();
        let base = forecast(&json!({})).unwrap();
        assert_eq!(
            r["weeks"][3],
            json!({"p10":r["weeks"][3]["p10"],"p25":r["weeks"][3]["p25"],
            "p75":r["weeks"][3]["p75"],"p90":r["weeks"][3]["p90"],"week":4,
            "receipts":base["weeks"][3]["receipts"],"operating":base["weeks"][3]["operating"],
            "payroll":base["weeks"][3]["payroll"],"purchase":0,"balance":base["weeks"][3]["balance"]})
        );
        assert_eq!(
            r["weeks"][5]["payroll"].as_i64().unwrap()
                - base["weeks"][5]["payroll"].as_i64().unwrap(),
            2 * HIRE
        );
    }
}
