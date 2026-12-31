// Authoritative 10 Hz world with five flight substeps per tick. Client-side
// prediction in flight.js runs the same point-mass model and never sets scores.
include!("../src/rooms.rs");

const INPUT_LIMIT: u8 = 255;
const POINTS: [(f64, f64); 0] = [];
const DRONE: u8 = 6;
const WIN: u8 = 5;
const RANGE: f64 = 620.;
const RADIUS: f64 = 3200.;
const STALL: f64 = 37.;
const G: f64 = 9.81;
const GEAR: f64 = 1.8;
const DT: f64 = 0.02;

#[derive(Clone, Copy, Debug)]
struct Vector(f64, f64, f64);

// Unit quaternion in THREE order. Local right = X, up = Y, forward = -Z.
#[derive(Clone, Copy, Debug)]
struct Attitude([f64; 4]);
impl Attitude {
    fn heading(yaw: f64) -> Self {
        let (s, c) = (yaw / 2.).sin_cos();
        Self([0., -s, 0., c])
    }

    fn forward(self) -> Vector {
        let [x, y, z, w] = self.0;
        Vector(
            -2. * (x * z + w * y),
            2. * (w * x - y * z),
            2. * (x * x + y * y) - 1.,
        )
    }
    // Vertical components of right and up. Together with forward.1
    // these project gravity into body axes even at vertical or inverted.
    fn vertical(self) -> (f64, f64) {
        let [x, y, z, w] = self.0;
        (2. * (x * y + w * z), 1. - 2. * (x * x + z * z))
    }

    fn rotate(&mut self, pitch: f64, yaw: f64, roll: f64) {
        let [x, y, z, w] = self.0;
        let (a, b, c) = (pitch * DT / 2., -yaw * DT / 2., -roll * DT / 2.);
        let q = [
            x + w * a + y * c - z * b,
            y + w * b + z * a - x * c,
            z + w * c + x * b - y * a,
            w - x * a - y * b - z * c,
        ];
        let length = q.iter().map(|n| n * n).sum::<f64>().sqrt();
        self.0 = q.map(|v| v / length);
    }
}

#[derive(Default, Clone, Copy)]
struct Stick {
    elevator: f64,
    aileron: f64,
    rudder: f64,
    power: f64,
}
impl Stick {
    fn keys(bits: u8) -> Self {
        let key = |mask| if bits & mask != 0 { 1. } else { 0. };
        let side = key(8) - key(4);
        Self {
            elevator: key(2) - key(1),
            aileron: if bits & 128 == 0 { side } else { 0. },
            rudder: if bits & 128 != 0 { side } else { 0. },
            power: key(32) - key(64),
        }
    }
}

struct Driver {
    slot: u8,
    start_slot: u8,
    x: f64,
    y: f64,
    z: f64,
    q: Attitude,
    speed: f64,
    throttle: f64,
    stick: Stick,
    load: f64,
    vs: f64,
    stall: bool,
    grounded: bool,
    outside: u8,
    hp: u8,
    score: u8,
    wait: u8,
    shield: u8,
    firing: bool,
    hit: bool,
    cooldown: u8,
    keys: u8,
    taps: u8,
    quiet: u8,
}
impl Driver {
    fn spawn(slot: u8) -> Self {
        let (x, y, z, yaw) = match slot {
            0 => (0., 480., 510., 0.),
            1 | DRONE => (0., 480., -510., PI),
            2 => (-540., 620., 0., PI / 2.),
            3 => (540., 620., 0., 3. * PI / 2.),
            4 => (-420., 345., 420., PI / 4.),
            _ => (420., 345., -420., 5. * PI / 4.),
        };
        Self {
            slot,
            start_slot: slot,
            x,
            y,
            z,
            q: Attitude::heading(yaw),
            speed: 84.,
            throttle: 0.6,
            stick: Stick::default(),
            load: 1.,
            vs: 0.,
            stall: false,
            grounded: false,
            outside: 0,
            hp: 100,
            score: 0,
            wait: 0,
            shield: 0,
            firing: false,
            hit: false,
            cooldown: 0,
            keys: 0,
            taps: 0,
            quiet: 0,
        }
    }

    fn input(&mut self, keys: u8) {
        // Preserve a brief press across a pair of packets in the same tick.
        // A rudder press includes its modifier even if both keys are released.
        let keys = if keys & 12 == 0 { keys & !128 } else { keys };
        for axis in [3, 140, 16, 96] {
            if keys & axis != 0 && (keys ^ self.keys) & axis != 0 {
                self.taps = (self.taps & !axis) | (keys & axis);
            }
        }
        self.keys = keys;
        self.quiet = 0;
    }

    fn runway(&self) -> bool {
        self.x.abs() <= 35. && self.z.abs() <= 800.
    }

    fn impact(&mut self) {
        self.wait = 25;
        self.hp = 0;
        self.firing = false;
        self.hit = true;
    }

    fn fly(&mut self, input: Stick) {
        self.throttle = (self.throttle + input.power * 0.42 * DT).clamp(0., 1.);
        if self.grounded {
            // Nosewheel steering while taxiing. Idle throttle engages the brakes.
            let steer = (input.aileron + input.rudder).clamp(-1., 1.);
            let rate = (self.speed * 0.09).min(0.65).min(8. / self.speed.max(1.));
            self.q.rotate(0., steer * rate, 0.);
            let brakes = if self.throttle < 0.03 { 6. } else { 0. };
            self.speed = (self.speed
                + (18. * self.throttle - 1.6 - 0.0013 * self.speed * self.speed - brakes) * DT)
                .max(0.);
            let f = self.q.forward();
            self.x += f.0 * self.speed * DT;
            self.z += f.2 * self.speed * DT;
            if !self.runway() {
                self.impact();
            } else if input.elevator > 0. && self.speed >= 43. {
                // Rotate off the gear before testing ground contact again.
                self.grounded = false;
                self.stick.elevator = 0.4;
                self.q.rotate(1.1, 0., 0.);
                self.vs = self.speed * self.q.forward().1;
                self.y += self.vs * DT;
            }
            return;
        }
        // First-order control response dampens rates, never pitch or bank.
        self.stick.elevator += (input.elevator - self.stick.elevator) * 0.14;
        self.stick.aileron += (input.aileron - self.stick.aileron) * 0.19;
        self.stick.rudder += (input.rudder - self.stick.rudder) * 0.14;
        let f = self.q.forward();
        let (right_y, up_y) = self.q.vertical();
        let rho = (1. - (self.y - 500.).max(0.) / 12500.).max(0.35);
        let dynamic = rho * self.speed * self.speed;
        let capacity = dynamic / (STALL * STALL);
        let authority = capacity.min(1.);
        let trim = (1. - f.1 * f.1).max(0.).sqrt();
        let elevator_g = if self.stick.elevator > 0. { 7. } else { 4.5 };
        let demand = trim + elevator_g * self.stick.elevator;
        // Maximum available lift scales with airspeed squared. At low
        // airspeed the nose falls; a dive trades height for speed.
        // Full control input normally reaches the load limiter. Warn the
        // pilot only as slow flight actually compromises control authority.
        self.stall = capacity < 1. || (capacity < 1.9 && demand.abs() > 1.3 * capacity);
        self.load = demand.clamp(-capacity, capacity) * authority;
        let pitch_rate =
            G * (self.load - up_y) / self.speed - (1. - authority) * 0.75 * f.1.max(0.);
        let yaw_rate = (self.stick.rudder * 21. * authority - G * right_y) / self.speed;
        self.q
            .rotate(pitch_rate, yaw_rate, self.stick.aileron * 2.35 * authority);
        // Thrust and zero-lift drag balance at 84 m/s and 60% power.
        // Induced drag charges tight turns for energy, particularly when slow.
        let drag =
            1.3 + 0.0013 * dynamic + 0.3272 * self.load * self.load * 7056. / dynamic.max(1369.);
        let nose = self.q.forward();
        let accel = 18. * self.throttle * rho - drag - G * (f.1 + nose.1) * 0.5;
        self.speed = (self.speed + accel * DT).max(9.);
        self.vs = self.speed * nose.1;
        self.x += nose.0 * self.speed * DT;
        self.y += self.vs * DT;
        self.z += nose.2 * self.speed * DT;
        if self.y <= GEAR {
            self.y = GEAR;
            if self.runway()
                && self.vs >= -6.
                && self.speed <= 70.
                && self.q.vertical().1 >= 0.94
                && nose.0.abs() < 0.35
                && nose.1 >= -0.22
            {
                self.grounded = true;
                self.vs = 0.;
                self.load = 1.;
                self.stall = false;
                self.q = Attitude::heading(nose.0.atan2(-nose.2));
                self.stick = Stick::default();
            } else {
                self.impact();
            }
        }
    }

    fn autopilot(&self, target: Vector) -> Stick {
        // The target drone makes banked passes through the pilot's path. It
        // uses the same flight model and has neither weapons nor extra lift.
        let nose = self.q.forward();
        let (right_y, up_y) = self.q.vertical();
        let (dx, dz) = (target.0 - self.x, target.2 - self.z);
        let distance = dx.hypot(dz);
        let bank = (-right_y).atan2(up_y);
        let aim = dx.atan2(-dz) - nose.0.atan2(-nose.2);
        let mut error = (aim + PI).rem_euclid(TAU) - PI;
        if error.abs() > 2.85 && bank.abs() > 0.1 {
            error = error.abs().copysign(bank);
        }
        let desired = if distance < 190. {
            0.
        } else {
            (error * 1.15).clamp(-1.13, 1.13)
        };
        let climb = ((target.1.clamp(210., 1400.) - self.y) * 0.35).clamp(-22., 22.);
        let load = (1. + (climb - self.vs) * 0.28) / up_y.max(0.42);
        Stick {
            aileron: ((desired - bank) * 1.4).clamp(-1., 1.),
            elevator: ((load - 1.) / if load > 1. { 7. } else { 4.5 }).clamp(-0.4, 0.56),
            power: ((0.48 - self.throttle) * 5.).clamp(-1., 1.),
            rudder: 0.,
        }
    }

    fn advance(&mut self, training_target: Option<Vector>) {
        self.hit = false;
        self.firing = false;
        self.quiet = self.quiet.saturating_add(1);
        if self.quiet > 12 {
            self.keys = 0;
        }
        let input = self.keys | std::mem::take(&mut self.taps);
        if self.wait > 0 {
            self.wait -= 1;
            if self.wait == 0 {
                *self = Self {
                    slot: self.slot,
                    score: self.score,
                    shield: 22,
                    keys: self.keys,
                    quiet: self.quiet,
                    ..Self::spawn(self.start_slot)
                };
            }
            return;
        }
        self.shield = self.shield.saturating_sub(1);
        self.cooldown = self.cooldown.saturating_sub(1);
        let stick =
            training_target.map_or_else(|| Stick::keys(input), |target| self.autopilot(target));
        for _ in 0..5 {
            self.fly(stick);
            if self.wait > 0 {
                return;
            }
        }
        self.outside = if self.x.hypot(self.z) > RADIUS {
            self.outside + 1
        } else {
            0
        };
        if self.outside >= 100 {
            self.impact();
            return;
        }
        if input & 16 != 0 && self.cooldown == 0 && self.slot != DRONE {
            self.firing = true;
            self.cooldown = 2;
            self.shield = 0;
        }
    }

    fn depth(&self, other: &Self) -> Option<f64> {
        if self.slot == other.slot || other.wait > 0 || other.shield > 0 {
            return None;
        }
        let (dx, dy, dz) = (other.x - self.x, other.y - self.y, other.z - self.z);
        let f = self.q.forward();
        let d = dx * f.0 + dy * f.1 + dz * f.2;
        let lateral_sq = dx * dx + dy * dy + dz * dz - d * d;
        (d > 0. && d <= RANGE && lateral_sq <= (6. + 0.032 * d).powi(2)).then_some(d)
    }

    fn packet(&self) -> serde_json::Value {
        let round = |n: f64| (n * 1000.).round() / 1000.;
        json!({
            "slot": self.slot,
            "x": round(self.x), "y": round(self.y), "z": round(self.z),
            "q": self.q.0.map(|n| (n*1e7).round()/1e7),
            "speed": round(self.speed), "vs": round(self.vs), "load": round(self.load),
            "throttle": round(self.throttle),
            "elevator": round(self.stick.elevator),
            "aileron": round(self.stick.aileron),
            "rudder": round(self.stick.rudder),
            "stall": self.stall, "grounded": self.grounded, "outside": self.outside,
            "hp": self.hp, "score": self.score, "wait": self.wait, "shield": self.shield,
            "firing": self.firing, "hit": self.hit
        })
    }
}

#[derive(Default)]
struct Room {
    tick: u64,
    players: BTreeMap<String, Driver>,
    drone: Option<Driver>,
    winner: Option<u8>,
    reset: u8,
}
impl Room {
    fn people(&self) -> usize {
        self.players.len()
    }
    fn join(&mut self, conn: String) -> Option<u8> {
        let slot = (0..6).find(|i| self.players.values().all(|p| p.slot != *i))?;
        self.players.insert(conn, Driver::spawn(slot));
        Some(slot)
    }
    fn leave(&mut self, conn: &str) {
        self.players.remove(conn);
    }
    fn pilots(&self) -> impl Iterator<Item = &Driver> {
        self.players.values().chain(self.drone.iter())
    }

    fn restart(&mut self) {
        for p in self.players.values_mut() {
            *p = Driver {
                keys: p.keys,
                taps: p.taps,
                quiet: p.quiet,
                ..Driver::spawn(p.slot)
            };
        }
        self.drone = if self.players.len() == 1 {
            // A lone pilot after a disconnect can occupy any spawn.
            let opposite = self.players.values().next().unwrap().slot ^ 1;
            Some(Driver {
                slot: DRONE,
                ..Driver::spawn(opposite)
            })
        } else {
            None
        };
        self.winner = None;
        self.reset = 0;
    }

    fn frame(&mut self) {
        self.tick += 1;
        if self.drone.is_some() != (self.players.len() == 1) {
            // Training scores never carry into a multiplayer match.
            self.restart();
        }
        if self.reset > 0 {
            for p in self.players.values_mut().chain(self.drone.iter_mut()) {
                p.firing = false;
                p.hit = false;
            }
            self.reset -= 1;
            if self.reset == 0 {
                self.restart();
            }
            return;
        }
        for p in self.players.values_mut() {
            p.advance(None);
        }
        if let Some(drone) = self.drone.as_mut() {
            let p = self.players.values().next().unwrap();
            drone.advance(Some(Vector(p.x, p.y, p.z)));
        }
        // Resolve aim against the same snapshot for everyone. A pilot hit
        // during this tick still gets to fire a shot already in progress.
        let mut shots = [None; 6];
        for p in self.players.values().filter(|p| p.firing) {
            shots[p.slot as usize] = self
                .pilots()
                .filter_map(|other| p.depth(other).map(|d| (d, other.slot)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, slot)| slot);
        }
        for (shooter, target) in shots.into_iter().enumerate() {
            let Some(slot) = target else {
                continue;
            };
            let Some(other) = self
                .players
                .values_mut()
                .chain(self.drone.iter_mut())
                .find(|p| p.slot == slot && p.wait == 0)
            else {
                continue;
            };
            other.hp -= 20;
            other.hit = true;
            if other.hp == 0 {
                other.wait = 20;
                let p = self
                    .players
                    .values_mut()
                    .find(|p| p.slot as usize == shooter)
                    .unwrap();
                p.score += 1;
                if p.score >= WIN && self.winner.is_none() {
                    self.winner = Some(p.slot);
                    self.reset = 55;
                }
            }
        }
    }

    fn publish(&self, room: &str) {
        let players: Vec<_> = self.pilots().map(Driver::packet).collect();
        let frame = json!({"tick":self.tick,"p":players,"winner":self.winner,"reset":self.reset});
        let _ = connections::publish(room, &Message::Text(frame.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fly(p: &mut Driver, keys: u8, ticks: usize) {
        for _ in 0..ticks {
            p.input(keys);
            p.advance(None);
            assert_eq!(p.wait, 0, "Unexpected impact: {}", p.packet());
        }
    }

    fn near(a: f64, b: f64, error: f64) {
        assert!((a - b).abs() < error, "{a} was not within {error} of {b}");
    }
    // The browser predictor runs this same sequence in tests/flight.test.mjs.
    #[test]
    fn matches_shared_prediction_trace() {
        let samples: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../tests/skyline-trace.json")).unwrap();
        let mut p = Driver::spawn(0);
        for checkpoint in samples {
            fly(
                &mut p,
                checkpoint["keys"].as_u64().unwrap() as u8,
                checkpoint["ticks"].as_u64().unwrap() as usize,
            );
            for (value, key) in [
                (p.x, "x"),
                (p.y, "y"),
                (p.z, "z"),
                (p.speed, "speed"),
                (p.throttle, "throttle"),
                (p.vs, "vs"),
            ] {
                near(value, checkpoint[key].as_f64().unwrap(), 1e-5);
            }
            for (i, value) in p.q.0.iter().enumerate() {
                near(*value, checkpoint["q"][i].as_f64().unwrap(), 1e-6);
            }
        }
    }
    #[test]
    fn trim_holds_level_and_throttle_setting_survives_idle() {
        let mut p = Driver::spawn(0);
        fly(&mut p, 0, 250);
        near(p.y, 480., 0.001);
        near(p.z, 510. - 84. * 25., 0.001);
        near(p.speed, 84., 0.001);
        fly(&mut p, 32, 5);
        fly(&mut p, 0, 35);
        near(p.throttle, 0.81, 0.0001);
        assert!(p.speed > 88.);
        p.input(8);
        for _ in 0..13 {
            p.advance(None);
        }
        assert_eq!(p.keys, 0);
    }
    #[test]
    fn elevator_sign_energy_and_no_auto_level() {
        let mut dive = Driver::spawn(0);
        let mut climb = Driver::spawn(0);
        fly(&mut dive, 1, 6);
        fly(&mut climb, 2, 6);
        fly(&mut dive, 0, 24);
        fly(&mut climb, 0, 24);
        assert!(dive.y < 448. && dive.vs < -15. && dive.speed > 84.);
        assert!(climb.y > 520. && climb.vs > 15. && climb.speed < 84.);
        let pitch = climb.q.forward().1;
        fly(&mut climb, 0, 20);
        near(climb.q.forward().1, pitch, 1e-5);
    }
    #[test]
    fn roll_persists_and_lift_curves_flight_path() {
        let mut p = Driver::spawn(0);
        fly(&mut p, 8, 4);
        fly(&mut p, 0, 12);
        let (right_y, up_y) = p.q.vertical();
        assert!(right_y < -0.75 && up_y > 0.50);
        assert!(p.q.forward().0 > 0.08 && p.vs < 0.);
        let before = p.q.forward().0;
        fly(&mut p, 2, 6);
        assert!(p.q.forward().0 > before + 0.1);
        let mut rudder = Driver::spawn(0);
        rudder.input(128 | 4);
        rudder.input(0);
        rudder.advance(None);
        fly(&mut rudder, 0, 10);
        assert!(rudder.q.forward().0 < -0.02);
        near(rudder.q.vertical().0, 0., 0.0001);
    }
    #[test]
    fn stray_rudder_modifier_does_not_steal_a_roll_tap() {
        let mut p = Driver::spawn(0);
        p.input(8);
        p.input(128);
        p.advance(None);
        assert!(p.stick.aileron > 0.);
        assert_eq!(p.stick.rudder, 0.);
        assert_eq!(p.keys, 0);
    }

    #[test]
    fn roll_and_vertical_loop_are_continuous_through_inversion() {
        let mut p = Driver::spawn(0);
        fly(&mut p, 8, 14);
        assert!(p.q.vertical().1 < -0.9);
        fly(&mut p, 8, 13);
        fly(&mut p, 0, 6);
        assert!(p.q.vertical().1 > 0.9);
        let mut loop_jet = Driver::spawn(0);
        let mut inverted = false;
        let mut descending = false;
        for _ in 0..125 {
            let previous = loop_jet.q;
            fly(&mut loop_jet, 2 | 32, 1);
            let q = loop_jet.q;
            near(q.0.iter().map(|v| v * v).sum(), 1., 1e-10);
            let dot: f64 = q.0.iter().zip(previous.0).map(|(a, b)| a * b).sum();
            assert!(dot > 0.995, "orientation jumped");
            inverted |= q.vertical().1 < -0.95;
            descending |= q.forward().1 < -0.95;
        }
        assert!(inverted && descending && loop_jet.q.forward().2 < -0.85);
    }
    #[test]
    fn a_stall_loses_lift_and_power_recovers_airspeed() {
        let mut p = Driver::spawn(0);
        fly(&mut p, 64, 100);
        assert!(p.stall && p.speed < STALL && p.load < 1. && p.vs < -3.);
        fly(&mut p, 32, 30);
        assert!(!p.stall && p.speed > STALL);
        fly(&mut p, 2, 14);
        assert!(p.vs > 0.);
    }

    fn final_approach() -> Driver {
        let mut p = Driver::spawn(0);
        p.y = 2.1;
        p.speed = 54.;
        p.q = Attitude([(-0.035f64).sin(), 0., 0., (-0.035f64).cos()]);
        p.throttle = 0.;
        p
    }
    #[test]
    fn land_brake_taxi_and_rotate() {
        let mut p = final_approach();
        fly(&mut p, 0, 1);
        assert!(p.grounded);
        near(p.y, GEAR, 1e-5);
        fly(&mut p, 0, 80);
        assert_eq!(p.speed, 0.);
        fly(&mut p, 32 | 2, 51);
        assert!(!p.grounded && p.y > GEAR && p.vs > 0. && p.speed > 43.);
    }
    #[test]
    fn runway_miss_hard_landing_and_departure_reset_with_shield() {
        let mut offshore = final_approach();
        offshore.x = 36.;
        let mut fast = final_approach();
        fast.speed = 80.;
        let mut steep = final_approach();
        steep.q = Attitude([(-0.11f64).sin(), 0., 0., (-0.11f64).cos()]);
        let mut outside = Driver::spawn(0);
        outside.z = -RADIUS - 1.;
        fly(&mut outside, 0, 99);
        for mut p in [offshore, fast, steep, outside] {
            p.advance(None);
            assert!(p.hit && p.wait == 25 && p.hp == 0);
            for _ in 0..25 {
                p.advance(None);
            }
            assert_eq!(p.shield, 22);
            assert_eq!(p.hp, 100);
            assert_eq!(p.y, 480.);
            fly(&mut p, 16, 1);
            assert!(p.firing && p.shield == 0);
        }
    }

    fn duel() -> Room {
        let mut room = Room::default();
        room.players.insert("a".into(), Driver::spawn(0));
        room.players.insert("b".into(), Driver::spawn(1));
        room
    }
    #[test]
    fn range_aim_and_shield_use_aircraft_axes() {
        let p = Driver::spawn(0);
        let mut target = Driver::spawn(1);
        assert_eq!(p.depth(&target), None);
        target.z = 110.;
        target.x = 18.7;
        assert_eq!(p.depth(&target), Some(400.));
        target.x = 18.9;
        assert_eq!(p.depth(&target), None);
        target.x = 0.;
        target.shield = 2;
        assert_eq!(p.depth(&target), None);
        target.shield = 0;
        target.z = 520.;
        assert_eq!(p.depth(&target), None);
    }
    #[test]
    fn simultaneous_hits_are_resolved_against_the_same_frame() {
        let mut room = duel();
        for p in room.players.values_mut() {
            p.z *= 0.4;
            p.hp = 20;
            p.input(16);
        }
        room.frame();
        for p in room.players.values() {
            assert!(p.hit && p.wait > 0 && p.hp == 0);
            assert_eq!(p.score, 1);
        }
    }

    #[test]
    fn five_hits_score_once_and_wins_restart() {
        let mut room = duel();
        room.players.get_mut("a").unwrap().score = 4;
        let mut hits = 0;
        for _ in 0..40 {
            room.players.get_mut("a").unwrap().input(16);
            room.frame();
            if room.players["b"].hit {
                hits += 1;
            }
            if room.reset != 0 {
                break;
            }
        }
        assert_eq!(hits, 5);
        assert_eq!(room.players["a"].score, 5);
        assert_eq!(room.winner, Some(0));
        for _ in 0..55 {
            room.frame();
        }
        assert!(room.winner.is_none());
        assert_eq!(room.players["a"].score, 0);
    }
    #[test]
    fn training_only_while_solo() {
        let mut room = duel();
        room.players.remove("a");
        room.frame();
        assert_eq!(room.drone.as_ref().unwrap().slot, 6);
        for _ in 0..42 {
            room.players.get_mut("b").unwrap().input(16);
            room.frame();
        }
        assert_eq!(room.players["b"].score, 1);
        room.players.insert("a".into(), Driver::spawn(0));
        room.frame();
        assert!(room.drone.is_none());
        assert_eq!(room.players["b"].score, 0);
    }
    #[test]
    fn drone_repeatedly_turns_back_without_impact() {
        let mut p = Driver::spawn(DRONE);
        let mut close = false;
        let mut passes = 0;
        for _ in 0..1500 {
            p.advance(Some(Vector(0., 480., 0.)));
            assert_eq!(p.wait, 0);
            let near = p.x.hypot(p.z) < 190.;
            if !close && near {
                passes += 1;
            }
            close = near;
        }
        assert!(passes > 2, "{passes} passes");
    }
}
