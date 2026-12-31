//! Eighteen deliveries, up to five vans, time windows and a river to cross.
//! One map unit is ten metres. Every stop sits on a street corner.
use super::{improve, lanes, number};
use serde_json::{json, Value};

struct Stop {
    name: &'static str,
    x: i64,
    y: i64,
    open: i64,
    due: i64,
    service: i64,
    crates: i64,
}
const fn stop(
    name: &'static str,
    (x, y): (i64, i64),
    (open, due): (i64, i64),
    service: i64,
    crates: i64,
) -> Stop {
    Stop {
        name,
        x,
        y,
        open,
        due,
        service,
        crates,
    }
}
const STOPS: [Stop; 19] = [
    stop("East Yard", (700, 470), (0, 1440), 0, 0),
    stop("Orchard Bakery", (140, 120), (480, 555), 6, 8),
    stop("Harbor Café", (380, 540), (480, 540), 5, 5),
    stop("Hillcrest School", (220, 260), (500, 570), 9, 9),
    stop("Canal Market", (460, 330), (480, 530), 8, 10),
    stop("West Pier Fish", (60, 470), (480, 600), 5, 4),
    stop("Museum Kitchen", (380, 50), (510, 600), 6, 5),
    stop("Alder Clinic", (300, 400), (480, 550), 7, 6),
    stop("Linden Hotel", (140, 330), (480, 585), 8, 7),
    stop("Station Deli", (460, 190), (480, 575), 5, 4),
    stop("Foundry Canteen", (860, 190), (480, 545), 8, 9),
    stop("Ironworks Gym", (780, 330), (480, 520), 4, 3),
    stop("Riverside Grill", (540, 260), (510, 600), 6, 6),
    stop("North Gate Café", (620, 50), (480, 570), 5, 5),
    stop("University Hall", (940, 120), (480, 560), 9, 10),
    stop("Eastfield Shop", (940, 400), (500, 615), 6, 7),
    stop("Mill Street Pub", (620, 330), (540, 620), 5, 4),
    stop("Quarry Office", (860, 540), (480, 600), 4, 3),
    stop("Theatre Bar", (700, 190), (520, 610), 5, 5),
];
const COUNT: usize = STOPS.len() - 1;
const RIVER: i64 = 500;
const BRIDGES: [(&str, i64); 3] = [("north", 120), ("central", 330), ("south", 470)];
const CAPACITY: i64 = 48;
/// Map units covered per minute in normal traffic, about 20 km/h.
const PACE: i64 = 33;

struct Roads {
    distance: [[i64; COUNT + 1]; COUNT + 1],
    bridge: [[i64; COUNT + 1]; COUNT + 1],
}
impl Roads {
    fn new(closed: &str) -> Self {
        let mut roads = Roads {
            distance: [[0; COUNT + 1]; COUNT + 1],
            bridge: [[0; COUNT + 1]; COUNT + 1],
        };
        for (i, a) in STOPS.iter().enumerate() {
            for (j, b) in STOPS.iter().enumerate() {
                let across = (a.x - b.x).abs();
                let (down, bridge) = if (a.x < RIVER) == (b.x < RIVER) {
                    ((a.y - b.y).abs(), 0)
                } else {
                    BRIDGES
                        .iter()
                        .filter(|(name, _)| *name != closed)
                        .map(|(_, y)| ((a.y - y).abs() + (b.y - y).abs(), *y))
                        .min()
                        .unwrap()
                };
                roads.distance[i][j] = across + down;
                roads.bridge[i][j] = bridge;
            }
        }
        roads
    }
    fn path(&self, from: usize, to: usize) -> Vec<[i64; 2]> {
        let (a, b) = (&STOPS[from], &STOPS[to]);
        // Follow streets: along the bridge's street when crossing the river.
        let y = match self.bridge[from][to] {
            0 => a.y,
            bridge => bridge,
        };
        let mut path = vec![[a.x, a.y], [a.x, y], [b.x, y], [b.x, b.y]];
        path.dedup();
        path
    }
}
#[derive(Default, Clone, Copy)]
struct Totals {
    late: i64,
    delay: i64,
    units: i64,
    load: i64,
    finish: i64,
}
fn drive(
    route: &[usize],
    start: i64,
    traffic: i64,
    roads: &Roads,
    mut each: impl FnMut(usize, usize, i64, i64, i64),
) -> Totals {
    let mut sum = Totals {
        finish: start,
        ..Default::default()
    };
    if route.is_empty() {
        return sum;
    }
    let (mut prev, mut clock) = (0, start);
    for &id in route.iter().chain([&0]) {
        let units = roads.distance[prev][id];
        let arrival = clock + (units * traffic + PACE * 100 - 1) / (PACE * 100);
        let s = &STOPS[id];
        let begin = arrival.max(s.open);
        each(prev, id, clock, arrival, begin);
        let behind = (begin - s.due).max(0);
        sum.late += i64::from(behind > 0);
        sum.delay += behind;
        sum.units += units;
        sum.load += s.crates;
        clock = begin + s.service;
        prev = id;
    }
    sum.finish = clock;
    sum
}
/// Late stops matter most, then overloads, then the paid time on the road.
fn cost(route: &[usize], start: i64, traffic: i64, roads: &Roads) -> i64 {
    let t = drive(route, start, traffic, roads, |_, _, _, _, _| {});
    t.late * 1000
        + t.delay * 30
        + (t.load - CAPACITY).max(0) * 3000
        + (t.finish - start) * 6
        + t.units / 12
}
pub fn plan(a: &Value) -> Option<Value> {
    let start = number(a, "depart", 480, 450, 540)?;
    let traffic = number(a, "traffic", 100, 80, 180)?;
    let vans = number(a, "vans", 3, 2, 5)? as usize;
    let closed = match a.get("closure") {
        None | Some(Value::Bool(false)) => "none",
        Some(Value::Bool(true)) => "north",
        Some(v) => v.as_str()?,
    };
    if closed != "none" && !BRIDGES.iter().any(|b| b.0 == closed) {
        return None;
    }
    let mut routes = match a.get("routes") {
        Some(v) if !v.is_null() => lanes(v, 5, COUNT)?,
        // As booked: dealt out to the vans in the order the phone rang.
        _ => (0..vans)
            .map(|v| (1..=COUNT).filter(|i| i % vans == v).collect())
            .collect(),
    };
    // Taking a van off the road hands its stops to the others.
    for (i, id) in (routes.len() > vans)
        .then(|| routes.split_off(vans))
        .into_iter()
        .flatten()
        .flatten()
        .enumerate()
    {
        routes[i % vans].push(id);
    }
    routes.resize(vans, vec![]);
    let roads = Roads::new(closed);
    let optimize = a.get("optimize").unwrap_or(&json!(true)).as_bool()?;
    if optimize {
        routes = improve(routes, 60, &|_, r: &[usize]| {
            cost(r, start, traffic, &roads)
        });
        routes.sort_by_key(|r| r.is_empty());
    }
    let mut all = Totals::default();
    let mut paid = 0;
    let mut out = vec![];
    for route in &routes {
        let mut stops = vec![];
        let t = drive(
            route,
            start,
            traffic,
            &roads,
            |from, id, left, arrival, begin| {
                let s = &STOPS[id];
                stops.push(
                    json!({"id":id,"name":s.name,"x":s.x,"y":s.y,"left":left,"arrival":arrival,
                "start":begin,"done":begin+s.service,"open":s.open,"due":s.due,"crates":s.crates,
                "late":(begin-s.due).max(0),"path":roads.path(from,id)}),
                );
            },
        );
        all.late += t.late;
        all.delay += t.delay;
        all.units += t.units;
        all.finish = all.finish.max(t.finish);
        paid += t.finish - start;
        out.push(
            json!({"stops":stops,"load":t.load,"km":t.units as f64/100.0,"finish":t.finish,
            "overload":(t.load-CAPACITY).max(0)}),
        );
    }
    // USD: $36 per driver hour and $0.90 per kilometre.
    let cost = paid as f64 * 0.6 + all.units as f64 * 0.009;
    Some(
        json!({"routes":routes,"vans":out,"count":COUNT,"late":all.late,"delayMinutes":all.delay,
        "finish":all.finish,"distanceKm":all.units as f64/100.0,"costUsd":cost.round(),"capacity":CAPACITY,
        "closure":closed,"optimized":optimize,"timeUnit":"Minutes from midnight, local time","sample":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optimizing_rescues_the_booked_plan_without_losing_a_stop() {
        let booked = plan(&json!({"optimize":false})).unwrap();
        let best = plan(&json!({})).unwrap();
        assert!(booked["late"].as_i64().unwrap() >= 4, "{booked}");
        assert_eq!(best["late"], 0, "{best}");
        assert!(best["distanceKm"].as_f64() < booked["distanceKm"].as_f64());
        let mut ids: Vec<_> = best["routes"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r.as_array().unwrap())
            .map(|v| v.as_u64().unwrap())
            .collect();
        ids.sort();
        assert_eq!(ids, (1..=18).collect::<Vec<_>>());
        for van in best["vans"].as_array().unwrap() {
            assert_eq!(van["overload"], 0);
        }
    }
    #[test]
    fn closed_bridges_are_never_crossed_and_legs_follow_streets() {
        for (name, y) in BRIDGES {
            let r = plan(&json!({"closure":name,"vans":5})).unwrap();
            for van in r["vans"].as_array().unwrap() {
                for s in van["stops"].as_array().unwrap() {
                    for pair in s["path"].as_array().unwrap().windows(2) {
                        let at = |p: usize, k: usize| pair[p][k].as_i64().unwrap();
                        assert!(at(0, 0) == at(1, 0) || at(0, 1) == at(1, 1));
                        if (at(0, 0) < RIVER) != (at(1, 0) < RIVER) {
                            assert_ne!(at(0, 1), y);
                            assert!(BRIDGES.iter().any(|b| b.1 == at(0, 1)));
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn incomplete_or_repeated_plans_are_refused() {
        assert!(plan(&json!({"routes":[[1,2,3]],"optimize":false})).is_none());
        let all: Vec<_> = (1..=18).collect();
        assert!(plan(&json!({"routes":[all,[1]],"optimize":false})).is_none());
        let kept = plan(&json!({"routes":[[],[],all,[]],"vans":2,"optimize":false})).unwrap();
        assert_eq!(kept["routes"].as_array().unwrap().len(), 2);
    }
}
