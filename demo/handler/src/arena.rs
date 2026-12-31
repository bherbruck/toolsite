include!("rooms.rs");

const INPUT_LIMIT: u8 = 32;
const POINTS: [(f64, f64); 14] = GEMS;
const GATES: u32 = 8;
const GOAL: u32 = if RACE { GATES * 3 } else { 10 };
const GEMS: [(f64, f64); 14] = [
    (0., -17.),
    (20., 10.),
    (-20., 10.),
    (34., -15.),
    (-34., -15.),
    (0., 36.),
    (-22., -31.),
    (22., -31.),
    (31., 27.),
    (-31., 27.),
    (0., -41.),
    (-42., 3.),
    (42., 3.),
    (0., 2.),
];
// Track and bay limits. Keep these and advance() in sync with driving.js.
const EDGE: f64 = 5.4;
const BAY: f64 = 48.;
const ISLANDS: [(f64, f64, f64); 5] = [
    (16., -9., 4.5),
    (-15., -11., 5.),
    (0., 22., 4.5),
    (31., 9., 3.5),
    (-29., 13., 4.),
];
// Computer drivers fill the field up to this many until people take the seats.
const FIELD: usize = 4;
const COUNTDOWN: u8 = 30;
const WAITING: u8 = 255;
struct Driver {
    slot: u8,
    x: f64,
    z: f64,
    yaw: f64,
    speed: f64,
    score: u32,
    elapsed: u32,
    ack: u32,
    keys: u8,
    taps: u8,
    turn_age: u8,
    yaw_step: f64,
    quiet: u8,
    boost: u8,
    place: u8,
    bot: bool,
}
impl Driver {
    fn spawn(slot: u8) -> Self {
        let i = slot as f64;
        let (x, z, yaw) = if RACE {
            // Two abreast behind the line, facing along the track.
            let a = -0.045 - 0.075 * (i / 2.).floor();
            let ((cx, cz), (nx, nz)) = (center(a), center(a + 0.01));
            let yaw = (nx - cx).atan2(cz - nz);
            let side = if slot % 2 == 0 { -2.1 } else { 2.1 };
            (cx + side * yaw.cos(), cz + side * yaw.sin(), yaw)
        } else {
            let a = TAU * i / 6.;
            (-a.sin() * 12., a.cos() * 12., a)
        };
        Self {
            slot,
            x,
            z,
            yaw,
            score: 0,
            elapsed: 0,
            speed: 0.,
            ack: 0,
            keys: 0,
            taps: 0,
            turn_age: 0,
            yaw_step: 0.,
            quiet: 0,
            boost: 100,
            place: 0,
            bot: false,
        }
    }
    fn input(&mut self, keys: u8) {
        // WebSocket is ordered. Count accepted masks (including keepalives)
        // so the browser can drop exactly the inputs seen by this snapshot.
        self.ack = self.ack.wrapping_add(1);
        // A down/up pair can arrive between two 100 ms ticks. Keep the most
        // recent direction per axis until the simulation has consumed it.
        for mask in [3, 12, 16] {
            if keys & mask != 0 && (keys ^ self.keys) & mask != 0 {
                self.taps = (self.taps & !mask) | (keys & mask);
            }
        }
        if (keys ^ self.keys) & 12 != 0 {
            self.turn_age = 0;
        }
        self.keys = keys;
        self.quiet = 0;
    }

    fn steering(&mut self, turn: f64) -> f64 {
        if turn == 0. {
            self.turn_age = 0;
            return 0.;
        }
        // Short presses are fine corrections. Holding sweeps through a bend.
        // A boat pivots faster in open water than a car on a narrow circuit.
        let ramp = (self.turn_age as f64 / if RACE { 3. } else { 2. }).min(1.);
        let full = if RACE { 0.158 } else { 0.201 };
        let high_speed = ((self.speed.abs() - 20.) / 10.).clamp(0., 1.);
        self.turn_age = self.turn_age.saturating_add(1);
        turn * (0.068 + (full * (1. - 0.10 * high_speed) - 0.068) * ramp)
    }

    fn contact(&mut self, nx: f64, nz: f64) {
        // The normal points out of bounds. Deflect toward the nearer tangent
        // in bounded steps, retaining speed on glancing hits. Reverse uses
        // the opposite travel direction, so backing away is always possible.
        let (sin, cos) = self.yaw.sin_cos();
        let dir = self.speed.signum();
        let into = dir * (nx * sin - nz * cos);
        if into <= 0. || self.speed == 0. {
            return;
        }
        let side = dir * (nx * cos + nz * sin);
        let deflect = (into.min(1.).asin() + 0.12).min(0.14);
        self.yaw = (self.yaw - side.signum() * deflect).rem_euclid(TAU);
        self.speed *= 0.88 - 0.18 * into;
    }

    fn advance(&mut self, gems: &mut [u8; 14]) {
        self.quiet = self.quiet.saturating_add(1);
        if self.quiet > 12 {
            self.keys = 0
        }
        let input = self.keys | std::mem::take(&mut self.taps);
        if self.place == 0 {
            self.elapsed = self.elapsed.saturating_add(1);
        }
        let key = |mask| if input & mask != 0 { 1.0 } else { 0.0 };
        self.yaw_step = self.steering(key(8) - key(4));
        let turbo = key(16) > 0. && key(1) > 0. && self.boost >= 5;
        if turbo {
            self.boost -= 5
        } else if key(16) == 0.0 {
            self.boost = (self.boost + 2).min(100)
        }
        for _ in 0..4 {
            let power = key(1) - key(2);
            let cap = if turbo {
                30.
            } else if RACE {
                20.
            } else {
                21.
            };
            self.yaw = (self.yaw + self.yaw_step / 4.).rem_euclid(TAU);
            let target = if power < 0. { -9. } else { cap * power };
            self.speed += (target - self.speed).clamp(-0.95, if turbo { 0.95 } else { 0.5 });
            self.x += self.yaw.sin() * self.speed * 0.025;
            self.z -= self.yaw.cos() * self.speed * 0.025;
            if RACE {
                let a = polar(self.x, self.z);
                let (cx, cz) = center(a);
                let (dx, dz) = (self.x - cx, self.z - cz);
                let dist = dx.hypot(dz);
                // Riding the kerb should cost time. Keep low speeds usable so
                // drivers can turn away from it without having to reverse.
                if dist > 4.7 && self.speed > 10. {
                    self.speed = (self.speed - 1.).max(10.);
                }
                if dist > EDGE {
                    self.x -= dx * (dist - EDGE) / dist;
                    self.z -= dz * (dist - EDGE) / dist;
                    // A banked bend has a different normal than the base ellipse.
                    let (before_x, before_z) = center(a - 0.001);
                    let (after_x, after_z) = center(a + 0.001);
                    let (nx, nz) = (before_z - after_z, after_x - before_x);
                    let length = nx.hypot(nz).copysign(nx * dx + nz * dz);
                    self.contact(nx / length, nz / length);
                }
                let goal = gate(self.score);
                if self.score < GOAL && (self.x - goal.0).hypot(self.z - goal.1) < 6.6 {
                    self.score += 1
                }
            } else {
                let r = self.x.hypot(self.z);
                if r > BAY {
                    self.x *= BAY / r;
                    self.z *= BAY / r;
                    self.contact(self.x / BAY, self.z / BAY);
                }
                for (x, z, size) in ISLANDS {
                    let (dx, dz) = (self.x - x, self.z - z);
                    let (dist, limit) = (dx.hypot(dz), size + 1.);
                    if dist < limit && dist > 0. {
                        self.x = x + dx * limit / dist;
                        self.z = z + dz * limit / dist;
                        self.contact(-dx / dist, -dz / dist);
                    }
                }
                for (i, &(x, z)) in GEMS.iter().enumerate() {
                    if gems[i] == 0 && (self.x - x).hypot(self.z - z) < 2.6 {
                        gems[i] = 95;
                        self.score += 1
                    }
                }
            }
        }
    }
}
// Modulate the radius, preserving the polar angle used by the track limits.
// Keep in sync with course() in driving.js.
fn center(a: f64) -> (f64, f64) {
    let (x, z) = (62. * a.sin(), 40. * a.cos());
    let offset =
        7. * (2. * a).sin().powi(2) - 8. * (1. - (3. * a).cos()) + 3. * (4. * a).sin();
    let scale = 1. + offset / x.hypot(z);
    (x * scale, z * scale)
}
fn polar(x: f64, z: f64) -> f64 {
    (x / 62.).atan2(z / 40.)
}
// What a computer driver presses this tick. It has the same controls as anyone else.
fn autopilot(p: &Driver, tick: u64, ahead: f64, gems: &[u8; 14]) -> u8 {
    let skill = f64::from(p.slot % 3) * 0.5;
    let toward = |x: f64, z: f64| {
        let want = (x - p.x).atan2(p.z - z);
        (want - p.yaw + PI).rem_euclid(TAU) - PI
    };
    if RACE {
        let a = polar(p.x, p.z);
        // Each driver prefers a slightly different line, which keeps them apart.
        let lane = 1. + (f64::from(p.slot) - 2.5) * 0.012 + 0.01 * (tick as f64 / 23.).sin();
        let aim = |step: f64| {
            let (x, z) = center(a + step);
            toward(x * lane, z * lane)
        };
        let (near, far) = (aim(0.13 + p.speed.max(0.) * 0.006), aim(0.55));
        let turn = steer(near, 0.05);
        // Lift for sharp bends, and when far enough in front to be a dull race.
        let limit = 15.5 + skill * 2. - (ahead * 1.2).clamp(-2., 4.);
        let bend = near.abs() > 0.3 || far.abs() > 1.15;
        let cruise = 18.6 + skill * 1.4 - ((ahead - 1.) * 1.4).clamp(0., 6.);
        let go = u8::from(!(bend && p.speed > limit || p.speed > cruise && p.boost < 90));
        let straight = near.abs() < 0.12 && far.abs() < 0.5;
        let boost = straight && ahead < 1.5 && p.boost > if p.keys & 16 != 0 { 5 } else { 80 };
        return turn | go | if boost && go == 1 { 16 } else { 0 };
    }
    // Head for the closest crystal, weighing distance against how far to turn.
    let cost = |&(x, z): &(f64, f64)| {
        (x - p.x).hypot(z - p.z) + toward(x, z).abs() * 9. + f64::from(p.slot) * (x - z).abs() * 0.05
    };
    let Some(goal) = GEMS
        .iter()
        .zip(gems)
        .filter(|(_, wait)| **wait == 0)
        .map(|(gem, _)| gem)
        .min_by(|a, b| cost(a).total_cmp(&cost(b)))
    else {
        return 1;
    };
    let mut error = toward(goal.0, goal.1);
    // Go around an island that lies between the boat and its crystal.
    let reach = (goal.0 - p.x).hypot(goal.1 - p.z);
    for (x, z, size) in ISLANDS {
        let away = (x - p.x).hypot(z - p.z);
        let off = toward(x, z);
        let berth = ((size + 2.8) / away.max(size + 2.9)).asin();
        let gap = (off - error + PI).rem_euclid(TAU) - PI;
        if away < reach.min(20.) && gap.abs() < berth {
            error = off - gap.signum() * berth;
        }
    }
    let cruise = 11.5 + skill * 2.5 - (ahead * 1.5).clamp(-3., 4.);
    let slow = error.abs() > 0.5 && p.speed > 9. || p.speed > cruise;
    steer(error, 0.07) | u8::from(!slow)
}
fn steer(error: f64, slack: f64) -> u8 {
    match error {
        e if e > slack => 8,
        e if e < -slack => 4,
        _ => 0,
    }
}
fn gate(score: u32) -> (f64, f64) {
    let a = TAU * ((score + 1) % GATES) as f64 / GATES as f64;
    center(a)
}
struct Room {
    tick: u64,
    players: BTreeMap<String, Driver>,
    gems: [u8; 14],
    winner: Option<u8>,
    reset: u8,
    // Ticks until the start. WAITING holds the grid until somebody presses go.
    hold: u8,
    closing: u8,
}
impl Default for Room {
    fn default() -> Self {
        Self {
            tick: 0,
            players: BTreeMap::new(),
            gems: [0; 14],
            winner: None,
            reset: 0,
            hold: WAITING,
            closing: 0,
        }
    }
}
impl Room {
    fn people(&self) -> usize {
        self.players.values().filter(|p| !p.bot).count()
    }
    fn free_slot(&self) -> Option<u8> {
        (0..6).find(|i| self.players.values().all(|p| p.slot != *i))
    }
    // Computer drivers make up the numbers and give way as people arrive.
    fn seat(&mut self) {
        let wanted = FIELD.saturating_sub(self.people());
        loop {
            let bots: Vec<_> = self.players.iter().filter(|(_, p)| p.bot).collect();
            if bots.len() > wanted {
                let last = bots.iter().min_by_key(|(_, p)| p.score).unwrap().0.clone();
                self.players.remove(&last);
            } else if bots.len() < wanted {
                let Some(slot) = self.free_slot() else { return };
                let mut p = Driver::spawn(slot);
                p.bot = true;
                self.players.insert(format!("bot-{slot}"), p);
            } else {
                return;
            }
        }
    }
    fn join(&mut self, conn: String) -> Option<u8> {
        if self.people() >= 6 {
            return None;
        }
        // With a full field a bot leaves first, so there is always a seat.
        if self.free_slot().is_none() {
            let bot = self.players.iter().find(|(_, p)| p.bot)?.0.clone();
            self.players.remove(&bot);
        }
        let slot = self.free_slot()?;
        self.players.insert(conn, Driver::spawn(slot));
        self.seat();
        Some(slot)
    }
    fn leave(&mut self, conn: &str) {
        if self.players.remove(conn).is_some() {
            self.seat();
        }
    }
    fn restart(&mut self) {
        self.winner = None;
        self.closing = 0;
        self.hold = WAITING;
        for p in self.players.values_mut() {
            *p = Driver {
                ack: p.ack,
                bot: p.bot,
                ..Driver::spawn(p.slot)
            };
        }
        self.gems.fill(0);
    }
    fn frame(&mut self) {
        self.tick += 1;
        if self.reset > 0 {
            self.reset -= 1;
            if self.reset == 0 {
                self.restart();
            }
            return;
        }
        if self.hold > 0 {
            let ready = self.players.values().any(|p| !p.bot && (p.keys | p.taps) & 1 != 0);
            if self.hold < WAITING {
                self.hold -= 1;
            } else if ready {
                self.hold = COUNTDOWN;
            }
            for p in self.players.values_mut() {
                p.taps = 0;
            }
            return;
        }
        for g in &mut self.gems {
            *g = g.saturating_sub(1)
        }
        let best = self
            .players
            .values()
            .filter(|p| !p.bot)
            .map(|p| p.score)
            .max()
            .unwrap_or(0);
        for p in self.players.values_mut() {
            if p.bot || p.place > 0 {
                // Finished drivers take a lap of honor, so nobody parks on the track.
                let ahead = f64::from(p.score) - f64::from(best);
                p.keys = autopilot(p, self.tick, ahead, &self.gems);
                p.quiet = 0;
            }
            p.advance(&mut self.gems);
        }
        self.bump();
        self.finish();
    }
    // Vehicles that touch push each other apart by half the overlap each.
    fn bump(&mut self) {
        let mut all: Vec<_> = self.players.values_mut().collect();
        for i in 1..all.len() {
            let (left, right) = all.split_at_mut(i);
            let b = &mut *right[0];
            for a in left {
                let (dx, dz) = (b.x - a.x, b.z - a.z);
                let dist = dx.hypot(dz);
                if dist < 2.1 && dist > 0.001 {
                    let push = (2.1 - dist) / 2. / dist;
                    (a.x, a.z) = (a.x - dx * push, a.z - dz * push);
                    (b.x, b.z) = (b.x + dx * push, b.z + dz * push);
                }
            }
        }
    }
    // The race stays open for a while after the winner so others can place.
    fn finish(&mut self) {
        let mut placed = self.players.values().map(|p| p.place).max().unwrap_or(0);
        let mut done: Vec<_> = self
            .players
            .values_mut()
            .filter(|p| p.place == 0 && p.score >= GOAL)
            .collect();
        done.sort_by_key(|p| p.elapsed);
        for p in done {
            placed += 1;
            p.place = placed;
            self.winner.get_or_insert(p.slot);
        }
        if self.winner.is_none() {
            return;
        }
        self.closing = self.closing.saturating_add(1);
        let racing = self.players.values().any(|p| !p.bot && p.place == 0);
        if !RACE || !racing || self.closing >= 200 {
            self.reset = 80;
        }
    }
    fn publish(&self, room: &str) {
        let round = |v: f64| (v * 1000.).round() / 1000.;
        let players: Vec<_> = self
            .players
            .values()
            .map(|p| {
                json!([
                    p.slot,
                    round(p.x),
                    round(p.z),
                    round(p.yaw),
                    round(p.speed),
                    p.score,
                    p.boost,
                    round(p.yaw_step),
                    p.turn_age,
                    p.keys,
                    p.ack,
                    p.elapsed,
                    p.place,
                    u8::from(p.bot)
                ])
            })
            .collect();
        let gems: Vec<_> = if RACE {
            vec![]
        } else {
            self.gems
                .iter()
                .enumerate()
                .filter(|(_, t)| **t == 0)
                .map(|(i, _)| i)
                .collect()
        };
        let frame =
            json!({"t":self.tick,"p":players,"g":gems,"winner":self.winner,"reset":self.reset,"hold":self.hold});
        let _ = connections::publish(room, &Message::Text(frame.to_string()));
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_count_inputs_not_ticks_and_keep_acks_across_rounds() {
        let mut room = Room::default();
        let mut p = Driver::spawn(0);
        p.input(9);
        p.input(9);
        p.input(0);
        room.players.insert("test".into(), p);
        room.frame();
        assert_eq!(room.tick, 1);
        assert_eq!(room.players["test"].ack, 3);
        room.hold = 0;
        room.reset = 1;
        room.frame();
        assert_eq!(room.tick, 2);
        assert_eq!(room.players["test"].ack, 3);
        assert_eq!(room.players["test"].keys, 0);
    }

    #[test]
    fn the_grid_waits_for_a_person_then_counts_down_together() {
        let mut room = Room::default();
        let slot = room.join("ada".into()).unwrap();
        assert_eq!(room.players.len(), FIELD);
        for _ in 0..50 {
            room.frame();
        }
        assert_eq!(room.hold, WAITING);
        room.players.get_mut("ada").unwrap().input(1);
        let start = Driver::spawn(slot);
        for _ in 0..=COUNTDOWN {
            room.players.get_mut("ada").unwrap().input(1);
            room.frame();
            assert_eq!(room.players["ada"].x, start.x);
            assert_eq!(room.players["ada"].elapsed, 0);
        }
        room.frame();
        assert!(room.players.values().all(|p| p.elapsed == 1));
    }

    #[test]
    fn people_always_get_a_seat_and_bots_only_fill_gaps() {
        let mut room = Room::default();
        for n in 1..=6 {
            assert!(room.join(format!("person-{n}")).is_some());
            assert_eq!(room.people(), n);
            assert_eq!(room.players.len(), n.max(FIELD));
            let slots: std::collections::BTreeSet<_> =
                room.players.values().map(|p| p.slot).collect();
            assert_eq!(slots.len(), room.players.len());
        }
        assert!(room.join("late".into()).is_none());
        for n in 1..=5 {
            room.leave(&format!("person-{n}"));
        }
        assert_eq!((room.people(), room.players.len()), (1, FIELD));
    }

    #[test]
    fn every_bot_can_finish_with_the_same_controls_as_a_player() {
        let mut room = Room::default();
        room.join("idle".into());
        room.hold = 0;
        for _ in 0..1500 {
            room.frame();
            if room.reset > 0 {
                break;
            }
        }
        let best = room.players.values().map(|p| p.place).max().unwrap();
        assert!(best >= if RACE { 3 } else { 1 }, "placed {best}");
        let winner = room.players.values().find(|p| p.place == 1).unwrap();
        assert!(winner.bot && winner.elapsed > 280, "won in {}", winner.elapsed);
    }

    #[test]
    fn touching_vehicles_are_pushed_apart() {
        let mut room = Room::default();
        room.players.insert("a".into(), Driver::spawn(0));
        room.players.insert("b".into(), Driver::spawn(0));
        room.players.get_mut("b").unwrap().x += 0.5;
        room.bump();
        let (a, b) = (&room.players["a"], &room.players["b"]);
        assert!(((a.x - b.x).hypot(a.z - b.z) - 2.1).abs() < 1e-9);
    }

    // The browser predicts movement with its own copy of these physics.
    // Both suites replay the same inputs and must land on the same path.
    #[test]
    fn the_shared_path_matches_the_browser() {
        let all: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../games/tests/paths.json")).unwrap();
        let run = &all[usize::from(!RACE)];
        let mut p = Driver::spawn(0);
        let mut path = vec![];
        for (n, keys) in run["keys"].as_array().unwrap().iter().enumerate() {
            p.input(keys.as_u64().unwrap() as u8);
            p.advance(&mut [90; 14]);
            if n % 5 == 4 {
                path.push([p.x, p.z, p.yaw, p.speed].map(|v| (v * 1e4).round() / 1e4));
            }
        }
        assert_eq!(json!(path), run["path"], "{}", json!(path));
    }

    #[test]
    fn short_taps_are_precise_even_between_ticks() {
        let mut p = Driver::spawn(0);
        let mut gems = [0; 14];
        let before = p.yaw;
        p.input(8);
        p.input(0);
        p.advance(&mut gems);
        assert!((p.yaw - before - 0.068).abs() < 1e-6);
        let after = p.yaw;
        p.advance(&mut gems);
        assert_eq!(p.yaw, after);
        p.input(4);
        p.input(0);
        p.advance(&mut gems);
        assert!((p.yaw - before).abs() < 1e-6);
    }

    #[test]
    fn sustained_steering_ramps_and_changes_direction_immediately() {
        let mut p = Driver::spawn(0);
        let mut gems = [0; 14];
        for _ in 0..6 {
            p.input(8);
            p.advance(&mut gems);
        }
        assert!(p.yaw_step > 0.15 && p.yaw_step < 0.21);
        p.input(4);
        p.advance(&mut gems);
        assert_eq!(p.yaw_step, -0.068);
        p.input(12);
        p.advance(&mut gems);
        assert_eq!(p.yaw_step, 0.);
    }

    #[test]
    fn a_head_on_impact_deflects_and_allows_recovery() {
        let mut p = Driver::spawn(0);
        let edge = if RACE { 40. + EDGE } else { BAY };
        (p.x, p.z, p.yaw) = (0., edge - 0.01, PI);
        p.speed = 12.;
        let mut gems = [0; 14];
        for _ in 0..9 {
            p.input(1);
            p.advance(&mut gems);
            let (cx, cz) = if RACE { center(polar(p.x, p.z)) } else { (0., 0.) };
            let limit = if RACE { EDGE } else { BAY };
            assert!((p.x - cx).hypot(p.z - cz) <= limit + 1e-3);
        }
        assert!(p.x.abs() > 0.5 && p.speed > 3.);
    }

    #[test]
    fn steering_and_throttle_can_complete_the_course() {
        let mut driving = Driver::spawn(0);
        let mut coasting = Driver::spawn(0);
        let mut gems = [0; 14];
        for tick in 0..900 {
            let keys = autopilot(&driving, tick, 0., &gems);
            driving.input(keys);
            coasting.input(1);
            driving.advance(&mut gems);
            coasting.advance(&mut [0; 14]);
            if driving.score >= GOAL {
                break;
            }
        }
        assert!(driving.score >= GOAL);
        if RACE {
            assert!(coasting.score < driving.score);
        }
    }

    #[test]
    fn no_spawn_scores_and_idle_inputs_expire() {
        for slot in 0..6 {
            let mut player = Driver::spawn(slot);
            let mut gems = [0; 14];
            player.advance(&mut gems);
            assert_eq!(player.score, 0);
            player.keys = 1;
            for _ in 0..30 {
                player.advance(&mut gems)
            }
            assert_eq!(player.keys, 0);
            assert_eq!(player.speed, 0.);
        }
    }
    #[test]
    fn a_finish_announces_the_winner_then_resets_the_room() {
        let mut room = Room::default();
        let mut p = Driver::spawn(3);
        p.score = if RACE { 23 } else { 9 };
        (p.x, p.z) = if RACE { gate(23) } else { GEMS[0] };
        room.players.insert("driver".into(), p);
        room.hold = 0;
        room.frame();
        assert_eq!(room.winner, Some(3));
        assert_eq!(room.players["driver"].place, 1);
        for _ in 0..80 {
            room.frame()
        }
        assert_eq!(room.winner, None);
        assert_eq!(room.players["driver"].score, 0);
        assert_eq!((room.gems, room.hold), ([0; 14], WAITING));
    }
}
