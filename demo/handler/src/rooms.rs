// The games use a single resident per app. Clients send input, never scores or positions.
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
                        &Message::Text(
                            if POINTS.is_empty() {
                                json!({"me":slot})
                            } else {
                                json!({"me":slot,"room":name,"points":POINTS})
                            }
                            .to_string(),
                        ),
                    )?;
                    room.players.insert(conn, Driver::spawn(slot));
                    Ok(())
                }
                Event::Message(Message::Text(s)) => {
                    if let Some(keys) = s.parse::<u8>().ok().filter(|k| *k < INPUT_LIMIT) {
                        if let Some(p) = rooms.values_mut().find_map(|r| r.players.get_mut(&conn)) {
                            p.input(keys);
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
