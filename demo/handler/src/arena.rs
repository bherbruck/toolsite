// Both games use a single resident per app. Clients send input, never scores or positions.
wit_bindgen::generate!({path:"../../wit",world:"app-resident"});
use serde_json::json;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    f64::consts::{PI, TAU},
};
use toolsite::app::{
    connections::{self, Message},
    identity,
};
struct Arcade;
export!(Arcade);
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
    keys: u8,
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
            speed: 0.,
            keys: 0,
            quiet: 0,
            boost: 100,
        }
    }
    fn advance(&mut self, gems: &mut [u8; 14]) {
        self.quiet = self.quiet.saturating_add(1);
        if self.quiet > 12 {
            self.keys = 0
        }
        let key = |mask| if self.keys & mask != 0 { 1.0 } else { 0.0 };
        let turbo = key(16) > 0. && key(1) > 0. && self.boost >= 5;
        if turbo {
            self.boost -= 5
        } else if key(16) == 0.0 {
            self.boost = (self.boost + 2).min(100)
        }
        for _ in 0..4 {
            let turn = key(8) - key(4);
            let power = key(1) - key(2);
            let cap = if turbo {
                19.
            } else if RACE {
                12.
            } else {
                14.
            };
            self.yaw = (self.yaw + turn * 0.048).rem_euclid(TAU);
            let target = if power < 0. { -6. } else { cap * power };
            self.speed += (target - self.speed).clamp(-0.55, if turbo { 0.65 } else { 0.34 });
            self.x += self.yaw.sin() * self.speed * 0.025;
            self.z -= self.yaw.cos() * self.speed * 0.025;
            if RACE {
                let a = (self.x / 24.).atan2(self.z / 16.);
                let (dx, dz) = (self.x - 24. * a.sin(), self.z - 16. * a.cos());
                let dist = dx.hypot(dz);
                if dist > 3.65 {
                    self.x -= dx * (dist - 3.65) / dist;
                    self.z -= dz * (dist - 3.65) / dist;
                    self.speed *= 0.87;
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
                    self.speed *= 0.86;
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
fn gate(score: u32) -> (f64, f64) {
    let a = TAU * ((score + 1) % GATES) as f64 / GATES as f64;
    (24. * a.sin(), 16. * a.cos())
}
#[derive(Default)]
struct Room {
    players: BTreeMap<String, Driver>,
    gems: [u8; 14],
    winner: Option<u8>,
    reset: u8,
}
impl Room {
    fn frame(&mut self) {
        if self.reset > 0 {
            self.reset -= 1;
            if self.reset == 0 {
                self.winner = None;
                for p in self.players.values_mut() {
                    *p = Driver::spawn(p.slot)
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
                    p.boost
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
        let frame = json!({"p":players,"g":gems,"winner":self.winner,"reset":self.reset});
        let _ = connections::publish(room, &Message::Text(frame.to_string()));
    }
}
thread_local! {static ROOMS:RefCell<BTreeMap<String,Room>>=RefCell::new(BTreeMap::new());}
impl Guest for Arcade {
    fn handle(_: Request) -> Response {
        Response {
            status: 404,
            headers: vec![],
            body: vec![],
        }
    }
    fn on_connection(conn: String, event: Event) -> Result<(), String> {
        ROOMS.with(|all| {
            let mut rooms = all.borrow_mut();
            match event {
                Event::Connect(info) => {
                    if identity::current_user().is_none() {
                        return Err("Sign in first".into());
                    }
                    let code = info.query.strip_prefix("room=").unwrap_or("");
                    let name = if code.is_empty() {
                        (1..=32)
                            .map(|i| format!("open-{i}"))
                            .find(|k| rooms.get(k).is_none_or(|r| r.players.len() < 6))
                            .ok_or("No open seats")?
                    } else {
                        if code.len() != 8 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return Err("Invalid room".into());
                        }
                        format!("party-{}", code.to_ascii_lowercase())
                    };
                    if rooms.len() >= 64 && !rooms.contains_key(&name) {
                        return Err("All rooms full".into());
                    }
                    let room = rooms.entry(name.clone()).or_default();
                    let slot = (0..6)
                        .find(|i| room.players.values().all(|p| p.slot != *i))
                        .ok_or("Room full")?;
                    connections::subscribe(&conn, &name)?;
                    connections::send(
                        &conn,
                        &Message::Text(json!({"me":slot,"room":name,"points":GEMS}).to_string()),
                    )?;
                    room.players.insert(conn, Driver::spawn(slot));
                    Ok(())
                }
                Event::Message(Message::Text(s)) => {
                    if let Some(keys) = s.parse::<u8>().ok().filter(|k| *k < 32) {
                        if let Some(p) = rooms.values_mut().find_map(|r| r.players.get_mut(&conn)) {
                            p.keys = keys;
                            p.quiet = 0
                        }
                    }
                    Ok(())
                }
                Event::Close => {
                    rooms.retain(|_, room| {
                        room.players.remove(&conn);
                        !room.players.is_empty()
                    });
                    Ok(())
                }
                _ => Ok(()),
            }
        })
    }
    fn on_tick(_: u64) {
        ROOMS.with(|all| {
            for (name, room) in all.borrow_mut().iter_mut() {
                room.frame();
                room.publish(name)
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
