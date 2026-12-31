//! Eighteen print orders on four presses. Changing ink means a wash-up, so
//! the order of work matters as much as the deadlines.
use super::{improve, lanes, number};
use serde_json::{json, Value};

// Name, minutes on a standard press, minutes after 08:00 it is due, ink.
const JOBS: [(&str, i64, i64, &str); 18] = [
    ("Cedar menus", 70, 200, "cyan"),
    ("Ferry timetables", 85, 130, "black"),
    ("Briar catalog", 120, 330, "magenta"),
    ("Lake postcards", 60, 170, "cyan"),
    ("Plaza flyers", 45, 110, "yellow"),
    ("Vine labels", 75, 300, "green"),
    ("Beacon posters", 95, 420, "magenta"),
    ("South brochures", 80, 390, "cyan"),
    ("Ridge maps", 110, 440, "green"),
    ("Harbor tickets", 40, 90, "black"),
    ("Orchard boxes", 90, 260, "green"),
    ("Museum guide", 105, 360, "black"),
    ("Station signage", 55, 215, "yellow"),
    ("Canal calendars", 100, 470, "yellow"),
    ("Mill stationery", 50, 280, "black"),
    ("Theatre program", 65, 240, "magenta"),
    ("College prospectus", 115, 475, "cyan"),
    ("Gallery prints", 60, 350, "magenta"),
];
/// Relative speed of each press, in percent.
const PRESSES: [(&str, i64); 4] = [
    ("Press 1", 100),
    ("Press 2", 100),
    ("Press 3", 85),
    ("Press 4", 120),
];
const SHIFT: i64 = 480;
const DOWN_AT: i64 = 120;
const RUSH_DUE: i64 = 120;

struct Shop {
    down: i64,
    pace: i64,
    rush: usize,
}
struct Slot {
    id: usize,
    setup: i64,
    start: i64,
    end: i64,
    due: i64,
}
impl Shop {
    fn due(&self, id: usize) -> i64 {
        let due = JOBS[id - 1].2;
        if id == self.rush {
            due.min(RUSH_DUE)
        } else {
            due
        }
    }
    fn place(&self, press: usize, clock: i64, prev: Option<usize>, id: usize) -> Slot {
        let (_, minutes, _, ink) = JOBS[id - 1];
        let speed = PRESSES[press].1 * self.pace;
        let run = (minutes * 10_000 + speed - 1) / speed;
        let wash = match prev {
            Some(p) if JOBS[p - 1].3 == ink => 5,
            Some(_) => 25,
            None => 10,
        };
        let mut setup = clock;
        // Work is never split around the maintenance window.
        if press == 1
            && self.down > 0
            && clock < DOWN_AT + self.down
            && clock + wash + run > DOWN_AT
        {
            setup = DOWN_AT + self.down;
        }
        let start = setup + wash;
        Slot {
            id,
            setup,
            start,
            end: start + run,
            due: self.due(id),
        }
    }
    fn run(&self, press: usize, ids: &[usize], mut each: impl FnMut(Slot)) -> i64 {
        let (mut clock, mut prev) = (0, None);
        for &id in ids {
            let slot = self.place(press, clock, prev, id);
            clock = slot.end;
            prev = Some(id);
            each(slot);
        }
        clock
    }
    fn cost(&self, press: usize, ids: &[usize]) -> i64 {
        let mut cost = 0;
        let end = self.run(press, ids, |s| {
            let late = (s.end - s.due).max(0);
            cost += i64::from(late > 0) * 2000 + late * 40 + (s.start - s.setup) * 5;
        });
        // A quadratic term levels the presses and pulls in the last finish.
        cost + end * end / 400 + (end - SHIFT).max(0) * 60
    }
    /// Give each order, in turn, to the press that can finish it first.
    fn dispatch(&self, order: &[usize]) -> Vec<Vec<usize>> {
        let mut plan = vec![vec![]; PRESSES.len()];
        let mut clocks = [0; PRESSES.len()];
        for &id in order {
            let (end, press) = (0..PRESSES.len())
                .map(|p| (self.place(p, clocks[p], plan[p].last().copied(), id).end, p))
                .min()
                .unwrap();
            clocks[press] = end;
            plan[press].push(id);
        }
        plan
    }
}
pub fn schedule(a: &Value) -> Option<Value> {
    let shop = Shop {
        down: number(a, "downtime", 75, 0, 180)?,
        pace: number(a, "speed", 100, 75, 125)?,
        rush: number(a, "priority", 0, 0, JOBS.len() as i64)? as usize,
    };
    let rule = a.get("rule").map_or(Some("best"), Value::as_str)?;
    let mut order: Vec<usize> = (1..=JOBS.len()).collect();
    match rule {
        "queue" => {}
        "due" | "best" => order.sort_by_key(|&i| shop.due(i)),
        "short" => order.sort_by_key(|&i| JOBS[i - 1].1),
        "ink" => order.sort_by_key(|&i| (JOBS[i - 1].3, shop.due(i))),
        _ => return None,
    }
    if shop.rush > 0 {
        order.retain(|&i| i != shop.rush);
        order.insert(0, shop.rush);
    }
    let custom = a.get("plan").filter(|v| !v.is_null());
    let mut plan = match custom {
        Some(v) => lanes(v, PRESSES.len(), JOBS.len())?,
        None => shop.dispatch(&order),
    };
    plan.resize(PRESSES.len(), vec![]);
    if custom.is_none() && rule == "best" {
        plan = improve(plan, 40, &|p, ids: &[usize]| shop.cost(p, ids));
    }
    let mut jobs = vec![];
    let (mut finish, mut late, mut delay, mut wash, mut busy) = (0, 0, 0, 0, 0);
    for (press, ids) in plan.iter().enumerate() {
        let end = shop.run(press, ids, |s| {
            let behind = (s.end - s.due).max(0);
            late += i64::from(behind > 0);
            delay += behind;
            wash += s.start - s.setup;
            busy += s.end - s.start;
            jobs.push(json!({"id":s.id,"name":JOBS[s.id-1].0,"ink":JOBS[s.id-1].3,"press":press+1,
                "setup":s.setup,"start":s.start,"end":s.end,"due":s.due,"late":behind,"rush":s.id==shop.rush}));
        });
        finish = finish.max(end);
    }
    Some(
        json!({"jobs":jobs,"plan":plan,"presses":PRESSES.map(|p|json!({"name":p.0,"speed":p.1})),
        "custom":custom.is_some(),"finish":finish,"late":late,"lateMinutes":delay,"washMinutes":wash,
        "overtime":(finish-SHIFT).max(0),"runPct":busy*100/(SHIFT*4-shop.down),
        "timeUnit":"Minutes since 08:00","sample":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_optimizer_beats_every_simple_rule() {
        let best = schedule(&json!({})).unwrap();
        for rule in ["queue", "due", "short", "ink"] {
            let r = schedule(&json!({"rule":rule})).unwrap();
            assert!(best["late"].as_i64() <= r["late"].as_i64(), "{rule}");
        }
        assert!(schedule(&json!({"rule":"queue"})).unwrap()["late"].as_i64() >= Some(4));
        assert!(best["late"].as_i64() <= Some(1), "{best}");
    }
    #[test]
    fn jobs_never_overlap_or_run_through_maintenance() {
        for rule in ["queue", "due", "short", "ink", "best"] {
            for down in [0, 75, 180] {
                let r = schedule(&json!({"rule":rule,"downtime":down,"priority":9})).unwrap();
                let jobs = r["jobs"].as_array().unwrap();
                assert_eq!(jobs.len(), 18);
                for pair in jobs.windows(2).filter(|p| p[0]["press"] == p[1]["press"]) {
                    assert!(pair[0]["end"].as_i64() <= pair[1]["setup"].as_i64());
                }
                for j in jobs.iter().filter(|j| down > 0 && j["press"] == 2) {
                    let (s, e) = (j["setup"].as_i64().unwrap(), j["end"].as_i64().unwrap());
                    assert!(e <= DOWN_AT || s >= DOWN_AT + down);
                }
            }
        }
    }
    #[test]
    fn a_manual_plan_is_kept_exactly() {
        let plan = json!([
            [3, 1, 2],
            [4, 5, 6, 7, 8],
            [9, 10, 11, 12],
            [13, 14, 15, 16, 17, 18]
        ]);
        let r = schedule(&json!({"plan":plan})).unwrap();
        assert_eq!(r["plan"], plan);
        assert_eq!(r["custom"], true);
        assert!(schedule(&json!({"plan":[[1,1]]})).is_none());
    }
}
