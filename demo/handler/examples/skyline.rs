// The resident integrates the aircraft and resolves every shot. Clients only send controls.
include!("../src/rooms.rs");

const INPUT_LIMIT: u8 = 128;
const POINTS: [(f64, f64); 0] = [];
const DRONE: u8 = 6;
const DT: f64 = 0.1;
const MAX_BANK: f64 = 1.0;
const MAX_PITCH: f64 = 0.86;
const WIN: u8 = 5;

struct Driver {
    slot: u8,
    start_slot: u8,
    x: f64,
    y: f64,
    z: f64,
    yaw: f64,
    pitch: f64,
    bank: f64,
    speed: f64,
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
    returning: bool,
}

fn angle(a: f64) -> f64 {
    (a + PI).rem_euclid(TAU) - PI
}

impl Driver {
    fn spawn(slot: u8) -> Self {
        // Opposing pairs fly toward the center. The solo training drone takes
        // the second starting position, outside the six human slots.
        let (x, y, z, yaw) = match slot {
            0 => (0., 60., 102., 0.),
            1 | DRONE => (0., 60., -102., PI),
            2 => (-108., 85., 0., PI / 2.),
            3 => (108., 85., 0., 3. * PI / 2.),
            4 => (-82., 38., 82., PI / 4.),
            _ => (82., 38., -82., 5. * PI / 4.),
        };
        Self {
            slot,
            start_slot: slot,
            x,
            y,
            z,
            yaw,
            pitch: 0.,
            bank: 0.,
            speed: 30.,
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
            returning: false,
        }
    }
    fn input(&mut self, keys: u8) {
        // Latch short presses so they aren't missed between simulation ticks.
        for axis in [3, 12, 16, 96] {
            if keys & axis != 0 && (keys ^ self.keys) & axis != 0 {
                self.taps = (self.taps & !axis) | (keys & axis);
            }
        }
        self.keys = keys;
        self.quiet = 0;
    }
    fn forward(&self) -> (f64, f64, f64) {
        let (s, c) = self.yaw.sin_cos();
        let (v, h) = self.pitch.sin_cos();
        (h * s, v, -h * c)
    }
    fn advance(&mut self, training_target: Option<(f64, f64, f64)>) {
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
                    shield: 18,
                    keys: self.keys,
                    quiet: self.quiet,
                    ..Self::spawn(self.start_slot)
                };
            }
            return;
        }
        self.shield = self.shield.saturating_sub(1);
        self.cooldown = self.cooldown.saturating_sub(1);
        let key = |mask| if input & mask != 0 { 1. } else { 0. };
        let mut turn = key(8) - key(4);
        let mut pitch = (key(1) - key(2)) * MAX_PITCH;
        // Make a tap smaller than the aiming ring. As the aircraft leans
        // into a held input the deflection quickly reaches full travel.
        turn *= (0.35 + self.bank.abs() * 2.).min(1.);
        pitch *= (0.24 + self.pitch.abs() * 3.).min(1.);
        let mut speed: f64 = if key(64) > 0. {
            18.
        } else if key(32) > 0. {
            47.
        } else {
            30.
        };
        if let Some((x, y, z)) = training_target {
            // The unarmed drone flies repeated passes, crossing through the
            // trainee's position before turning back for another approach.
            let (dx, dz) = (x - self.x, z - self.z);
            let distance = dx.hypot(dz);
            turn = if distance < 36. {
                0.
            } else {
                (angle(dx.atan2(-dz) - self.yaw) * 1.4).clamp(-0.62, 0.62)
            };
            pitch = (y - self.y).atan2(distance.max(24.)).clamp(-0.46, 0.46);
            speed = 22.;
        }
        let radius = self.x.hypot(self.z);
        if radius > 285. {
            self.returning = true
        }
        if radius < 269. {
            self.returning = false
        }
        if self.returning {
            turn = (angle((-self.x).atan2(self.z) - self.yaw) * 2.).clamp(-1., 1.);
            speed = speed.min(30.);
        }
        // A brief tap rolls only part way. Releasing the controls brings the
        // wings and nose back to level without an abrupt camera snap.
        self.bank += (turn * MAX_BANK - self.bank) * 0.47;
        self.pitch += (pitch - self.pitch) * 0.26;
        self.speed += (speed - self.speed).clamp(-3., 2.);
        self.yaw = (self.yaw + self.bank / MAX_BANK * 1.3 * DT).rem_euclid(TAU);
        let (fx, fy, fz) = self.forward();
        self.x += fx * self.speed * DT;
        self.z += fz * self.speed * DT;
        self.y += fy * self.speed * DT;
        if !(9.0..=156.0).contains(&self.y) {
            self.y = self.y.clamp(9., 156.);
            self.pitch = 0.;
        }
        if key(16) > 0. && self.cooldown == 0 && self.slot != DRONE {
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
        let (fx, fy, fz) = self.forward();
        let d = dx * fx + dy * fy + dz * fz;
        let lateral_sq = dx * dx + dy * dy + dz * dz - d * d;
        (d > 0. && d <= 185. && lateral_sq <= (4.5 + 0.043 * d).powi(2)).then_some(d)
    }
    fn packet(&self) -> serde_json::Value {
        let round = |n: f64| (n * 1000.).round() / 1000.;
        json!([
            self.slot,
            round(self.x),
            round(self.y),
            round(self.z),
            round(self.yaw),
            round(self.pitch),
            round(self.bank),
            round(self.speed),
            self.hp,
            self.score,
            self.wait,
            self.shield,
            self.firing,
            self.hit
        ])
    }
}

#[derive(Default)]
struct Room {
    players: BTreeMap<String, Driver>,
    drone: Option<Driver>,
    winner: Option<u8>,
    reset: u8,
}
impl Room {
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
        if self.drone.is_some() != (self.players.len() == 1) {
            // Training scores never carry into a multiplayer match.
            self.restart();
        }
        if self.reset > 0 {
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
            drone.advance(Some((p.x, p.y, p.z)));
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
        let frame = json!({"p":players,"winner":self.winner,"reset":self.reset});
        let _ = connections::publish(room, &Message::Text(frame.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_are_smooth_and_release_to_level() {
        let mut p = Driver::spawn(0);
        p.input(8 | 1 | 32);
        p.advance(None);
        assert!(p.x > 0. && p.z < 102. && p.y > 60.);
        assert!(p.bank > 0. && p.bank < MAX_BANK && p.speed > 30.);
        for _ in 0..10 {
            p.advance(None);
        }
        assert!(p.yaw > 1.1 && p.yaw < 1.5 && p.speed == 47.);
        p.input(64);
        for _ in 0..10 {
            p.advance(None);
        }
        assert!(p.bank.abs() < 0.01 && p.pitch.abs() < 0.05 && p.speed == 18.);
        p.input(16);
        p.input(0);
        p.advance(None);
        assert!(p.firing);
        p.advance(None);
        assert!(!p.firing);
    }
    #[test]
    fn taps_can_correct_aim_by_less_than_the_reticle_width() {
        let mut p = Driver::spawn(0);
        p.input(9);
        p.input(0);
        p.advance(None);
        assert!(p.pitch > 0. && p.pitch < 0.065);
        for _ in 0..12 {
            p.advance(None);
        }
        assert!(p.yaw > 0. && p.yaw < 0.065);
    }

    #[test]
    fn boundaries_turn_back_even_under_boost() {
        let mut p = Driver::spawn(0);
        let mut edge = false;
        for tick in 0..1200 {
            p.input(
                32 | match tick {
                    0..100 => 1,
                    100..200 => 2,
                    _ => 0,
                },
            );
            p.advance(None);
            edge |= p.returning;
            assert!(p.x.hypot(p.z) < 325.);
            assert!(p.y >= 9. && p.y <= 156.);
        }
        assert!(edge);
    }
    #[test]
    fn range_angle_and_shields_limit_fire() {
        let p = Driver::spawn(0);
        let mut target = Driver::spawn(1);
        assert_eq!(p.depth(&target), None);
        target.z = 2.;
        target.x = 8.7;
        assert_eq!(p.depth(&target), Some(100.));
        target.x = 8.9;
        assert_eq!(p.depth(&target), None);
        target.x = 0.;
        target.shield = 2;
        assert_eq!(p.depth(&target), None);
        target.shield = 0;
        target.z = 103.;
        assert_eq!(p.depth(&target), None);
    }
    fn duel() -> Room {
        let mut room = Room::default();
        room.players.insert("a".into(), Driver::spawn(0));
        room.players.insert("b".into(), Driver::spawn(1));
        room
    }
    #[test]
    fn five_hits_score_once_then_respawn_with_protection() {
        let mut room = duel();
        for _ in 0..12 {
            room.players.get_mut("a").unwrap().input(16);
            room.frame();
        }
        assert_eq!(room.players["b"].hp, 20);
        room.players.get_mut("a").unwrap().input(16);
        room.frame();
        assert!(room.players["b"].hit);
        assert_eq!(room.players["b"].wait, 20);
        assert_eq!(room.players["a"].score, 1);
        for _ in 0..20 {
            room.frame();
        }
        assert_eq!(room.players["b"].hp, 100);
        assert!(room.players["b"].shield > 0);
        assert_eq!(room.players["a"].score, 1);
        assert_eq!(room.players["b"].packet().as_array().unwrap().len(), 14);
    }
    #[test]
    fn drone_only_exists_for_training_and_rounds_restart() {
        let mut room = duel();
        room.players.remove("a");
        room.frame();
        assert_eq!(room.drone.as_ref().unwrap().slot, 6);
        for _ in 0..16 {
            room.players.get_mut("b").unwrap().input(16);
            room.frame();
        }
        assert_eq!(room.players["b"].score, 1);
        room.players.insert("a".into(), Driver::spawn(0));
        room.frame();
        assert!(room.drone.is_none());
        assert_eq!(room.players["b"].score, 0);
        room.players.get_mut("a").unwrap().score = 4;
        for _ in 0..12 {
            room.players.get_mut("a").unwrap().input(16);
            room.frame();
        }
        assert_eq!(room.winner, Some(0));
        for _ in 0..55 {
            room.frame();
        }
        assert!(room.winner.is_none());
        assert_eq!(room.players["a"].score, 0);
    }
}
