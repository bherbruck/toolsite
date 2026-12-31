include!("rooms.rs");

const INPUT_LIMIT: u8 = 32;
const POINTS: [(f64, f64); 14] = GEMS;
const GATES: u32 = 8;
const GEMS: [(f64, f64); 14] = [
    (0., -10.),
    (12., 6.),
    (-12., 6.),
    (20., -9.),
    (-20., -9.),
    (0., 21.),
    (-13., -18.),
    (13., -18.),
    (18., 16.),
    (-18., 16.),
    (0., -24.),
    (-25., 2.),
    (25., 2.),
    (0., 1.),
];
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
}
impl Driver {
    fn spawn(slot: u8) -> Self {
        let i = slot as f64;
        let (x, z, yaw) = if RACE {
            (-1. - 3.2 * (i / 2.).floor(), 14.5 + (i % 2.) * 3., PI / 2.)
        } else {
            let a = TAU * i / 6.;
            (-a.sin() * 8., a.cos() * 8., a)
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
        let high_speed = ((self.speed.abs() - 12.) / 7.).clamp(0., 1.);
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
        if self.elapsed > 0 || input & 3 != 0 {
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
                19.
            } else if RACE {
                12.
            } else {
                14.
            };
            self.yaw = (self.yaw + self.yaw_step / 4.).rem_euclid(TAU);
            let target = if power < 0. { -6. } else { cap * power };
            self.speed += (target - self.speed).clamp(-0.55, if turbo { 0.65 } else { 0.34 });
            self.x += self.yaw.sin() * self.speed * 0.025;
            self.z -= self.yaw.cos() * self.speed * 0.025;
            if RACE {
                let a = (self.x / 24.).atan2(self.z / 16.);
                let (cx, cz) = center(a);
                let (dx, dz) = (self.x - cx, self.z - cz);
                let dist = dx.hypot(dz);
                // Riding the kerb should cost time. Keep low speeds usable so
                // drivers can turn away from it without having to reverse.
                if dist > 3.1 && self.speed > 6.0 {
                    self.speed = (self.speed - 0.65).max(6.);
                }
                if dist > 3.65 {
                    self.x -= dx * (dist - 3.65) / dist;
                    self.z -= dz * (dist - 3.65) / dist;
                    // A banked bend has a different normal than the base ellipse.
                    let (before_x, before_z) = center(a - 0.001);
                    let (after_x, after_z) = center(a + 0.001);
                    let (nx, nz) = (before_z - after_z, after_x - before_x);
                    let length = nx.hypot(nz).copysign(nx * dx + nz * dz);
                    self.contact(nx / length, nz / length);
                }
                let goal = gate(self.score);
                if (self.x - goal.0).hypot(self.z - goal.1) < 4.25 {
                    self.score += 1
                }
            } else {
                let r = self.x.hypot(self.z);
                if r > 28. {
                    self.x *= 28. / r;
                    self.z *= 28. / r;
                    self.contact(self.x / 28., self.z / 28.);
                }
                for (i, &(x, z)) in GEMS.iter().enumerate() {
                    if gems[i] == 0 && (self.x - x).hypot(self.z - z) < 1.95 {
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
    let (x, z) = (24. * a.sin(), 16. * a.cos());
    let offset = 3.2 * (2. * a).sin().powi(2) - 1.8 * (1. - (3. * a).cos());
    let scale = 1. + offset / x.hypot(z);
    (x * scale, z * scale)
}
fn gate(score: u32) -> (f64, f64) {
    let a = TAU * ((score + 1) % GATES) as f64 / GATES as f64;
    center(a)
}
#[derive(Default)]
struct Room {
    tick: u64,
    players: BTreeMap<String, Driver>,
    gems: [u8; 14],
    winner: Option<u8>,
    reset: u8,
}
impl Room {
    fn frame(&mut self) {
        self.tick += 1;
        if self.reset > 0 {
            self.reset -= 1;
            if self.reset == 0 {
                self.winner = None;
                for p in self.players.values_mut() {
                    *p = Driver {
                        ack: p.ack,
                        ..Driver::spawn(p.slot)
                    };
                }
                self.gems.fill(0);
            }
        } else {
            for g in &mut self.gems {
                *g = g.saturating_sub(1)
            }
            for p in self.players.values_mut() {
                p.advance(&mut self.gems);
                if p.score >= if RACE { GATES * 3 } else { 10 } {
                    self.winner = Some(p.slot);
                    self.reset = 55;
                    break;
                }
            }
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
                    p.elapsed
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
            json!({"t":self.tick,"p":players,"g":gems,"winner":self.winner,"reset":self.reset});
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
        room.reset = 1;
        room.frame();
        assert_eq!(room.tick, 2);
        assert_eq!(room.players["test"].ack, 3);
        assert_eq!(room.players["test"].keys, 0);
    }

    #[test]
    fn the_stopwatch_begins_on_drive_and_stops_between_rounds() {
        let mut room = Room::default();
        room.players.insert("test".into(), Driver::spawn(0));
        room.frame();
        assert_eq!(room.players["test"].elapsed, 0);
        room.players.get_mut("test").unwrap().input(1);
        room.frame();
        assert_eq!(room.players["test"].elapsed, 1);
        room.reset = 2;
        room.frame();
        assert_eq!(room.players["test"].elapsed, 1);
        room.frame();
        assert_eq!(room.players["test"].elapsed, 0);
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
        (p.x, p.z, p.yaw) = (0., if RACE { 19.64 } else { 27.99 }, PI);
        p.speed = 12.;
        let mut gems = [0; 14];
        for _ in 0..9 {
            p.input(1);
            p.advance(&mut gems);
            assert!(p.z <= if RACE { 19.65 } else { 28. });
        }
        assert!(p.x.abs() > 1. && p.speed > 4.);
    }

    #[test]
    fn steering_and_throttle_can_complete_the_course() {
        let mut driving = Driver::spawn(0);
        let mut coasting = Driver::spawn(0);
        let mut gems = [0; 14];
        let target = if RACE { 3 * GATES } else { 10 };
        // Follow the road or aim for uncollected crystals, using only player inputs.
        for _ in 0..500 {
            let (x, z) = if RACE {
                let a = (driving.x / 24.).atan2(driving.z / 16.) + 0.25;
                center(a)
            } else {
                GEMS[gems.iter().position(|g| *g == 0).unwrap()]
            };
            let intended = (x - driving.x).atan2(driving.z - z);
            let error = (intended - driving.yaw + PI).rem_euclid(TAU) - PI;
            let throttle = u8::from(RACE || error.abs() < 0.4);
            let turn = if error > 0.05 {
                8
            } else if error < -0.05 {
                4
            } else {
                0
            };
            driving.input(turn | throttle);
            coasting.input(1);
            driving.advance(&mut gems);
            coasting.advance(&mut [0; 14]);
            if driving.score >= target {
                break;
            }
        }
        assert!(driving.score >= target);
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
        room.frame();
        assert_eq!(room.winner, Some(3));
        for _ in 0..55 {
            room.frame()
        }
        assert_eq!(room.winner, None);
        assert_eq!(room.players["driver"].score, 0);
        assert_eq!(room.gems, [0; 14]);
    }
}
