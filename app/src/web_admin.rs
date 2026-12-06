//! Admin access over the website: the settings the admin page shows, and the
//! changes it sends (they arrive through the server's queue and are carried
//! out here, on the app's own thread, exactly like a click in the app).

use super::*;
use crate::garage::Tune;
use crate::race::TyreKind;
use serde_json::{json, Value};

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

fn num(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)).or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())))
}

fn flag(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(|x| x.as_bool())
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.trim().chars().take(40).collect())
}

impl App {
    /// Everything the admin page can see and change.
    pub(crate) fn web_admin_json(&self) -> Value {
        let (mode, mins, stops, every) = match self.race.mode {
            Mode::Training => ("training", self.race_mins, self.endur_stops, self.ko_every),
            Mode::Race { .. } => ("race", self.race_mins, self.endur_stops, self.ko_every),
            Mode::Timed { mins } => ("timed", mins, self.endur_stops, self.ko_every),
            Mode::Endurance { mins, stops } => ("endurance", mins, stops, self.ko_every),
            Mode::Knockout { every } => ("knockout", self.race_mins, self.endur_stops, every),
            Mode::Pursuit { .. } => ("pursuit", self.race_mins, self.endur_stops, self.ko_every),
        };
        let order = self.race.standings();
        let w = &self.weather_set;
        let ty = &self.race.tyres;
        let slots: Vec<Value> = (0..6)
            .map(|i| {
                let t = self.tune_of(i);
                json!({ "driver": self.garage.slot_driver[i], "car": self.garage.slot_car[i], "speed": t.speed, "brake": t.brake, "fuel": t.fuel })
            })
            .collect();
        let on_track: Vec<Value> = (0..6)
            .filter(|&i| self.race.cars[i].active)
            .map(|i| json!({ "num": i + 1, "driver": self.race.cars[i].name, "color": hex(self.color_of(i)), "tyre": self.race.cars[i].tyre }))
            .collect();
        let catalog: Vec<Value> = self
            .catalog
            .items
            .iter()
            .map(|p| {
                let (kind, amount) = self.catalog.effective(p);
                json!({ "name": tr(&p.name), "effect": tr(kind.effect(amount)) })
            })
            .collect();
        let given: Vec<Value> = self.given.iter().enumerate().rev().take(10).map(|(k, g)| json!({ "k": k, "text": tr(g.text()), "undone": g.undone })).collect();
        let conn = match &self.conn {
            Conn::Off => tr("Not connected"),
            Conn::Connecting(s) => tr(s),
            Conn::Online(s) => tr(format!("Connected · {s}")),
            Conn::Demo => tr("Demo mode"),
        };
        json!({
            "title": tr(self.session_title(&order)),
            "mode": mode,
            "race_laps": self.race_laps,
            "pursuit_laps": self.pursuit_laps,
            "mins": mins,
            "endur_mins": self.endur_mins,
            "stops": stops,
            "every": every,
            "over": self.race.is_over(),
            "conn": conn,
            "online": matches!(self.conn, Conn::Online(_)),
            "demo": self.demo.is_some(),
            "safety_car": self.safety_car,
            "sc_speed": self.sc_speed,
            "weather": { "enabled": w.enabled, "chance": w.chance, "rain_min": w.rain_min, "slick_wet": w.slick_wet, "rain_wet": w.rain_wet, "rain_dry": w.rain_dry, "raining": self.weather.raining },
            "tyres": { "enabled": ty.enabled, "wear_pct": (ty.wear * 100.0).round(), "change_secs": ty.change_secs, "change_in_pits": ty.change_in_pits, "slow_car": ty.slow_car },
            "drivers": self.garage.drivers,
            "driver_colors": (0..self.garage.drivers.len()).map(|k| self.garage.driver_color(k).map(hex)).collect::<Vec<_>>(),
            "cars": self.garage.cars.iter().map(|c| json!({ "name": c.name, "color": hex(c.color), "photo": c.photo, "brand": c.brand, "owner": c.owner })).collect::<Vec<_>>(),
            "slots": slots,
            "on_track": on_track,
            "catalog": catalog,
            "given": given,
            "tracks": self.tracks.list.iter().map(|t| json!({ "id": t.id, "name": t.name, "length": t.length_m })).collect::<Vec<_>>(),
            "active_track": self.tracks.active,
            "log": self.log.iter().rev().take(6).map(tr).collect::<Vec<_>>(),
        })
    }

    /// Carry out the changes sent from the admin page.
    pub(crate) fn web_admin_apply(&mut self) {
        let todo: Vec<Value> = match self.web_data.lock() {
            Ok(mut d) => std::mem::take(&mut d.queue),
            Err(_) => return,
        };
        if todo.is_empty() {
            return;
        }
        for cmd in todo {
            let action = cmd.get("action").and_then(|a| a.as_str()).unwrap_or("").to_string();
            if let Some(msg) = self.admin_action(&action, &cmd) {
                self.push_log(format!("🌐 {}", tr(msg)));
            }
        }
        // the admin page sees the result straight away
        let admin = self.web_admin_json().to_string();
        if let Ok(mut d) = self.web_data.lock() {
            d.admin = admin;
        }
    }

    /// One change. Returns a line for the log.
    fn admin_action(&mut self, action: &str, v: &Value) -> Option<String> {
        let save = self.screenshot.is_none();
        match action {
            // ---- session
            "set_mode" => {
                if let Some(n) = num(v, "laps") {
                    self.race_laps = n.clamp(1, 999) as u32;
                }
                if let Some(n) = num(v, "mins") {
                    self.race_mins = n.clamp(1, 180) as u32;
                }
                if let Some(n) = num(v, "endur_mins") {
                    self.endur_mins = n.clamp(5, 600) as u32;
                }
                if let Some(n) = num(v, "stops") {
                    self.endur_stops = n.clamp(0, 20) as u32;
                }
                if let Some(n) = num(v, "every") {
                    self.ko_every = n.clamp(1, 50) as u32;
                }
                if let Some(n) = num(v, "pursuit_laps") {
                    self.pursuit_laps = n.clamp(0, 999) as u32;
                }
                let mode = match text(v, "mode").as_deref() {
                    Some("training") => Mode::Training,
                    Some("timed") => Mode::Timed { mins: self.race_mins },
                    Some("endurance") => Mode::Endurance { mins: self.endur_mins, stops: self.endur_stops },
                    Some("knockout") => Mode::Knockout { every: self.ko_every },
                    Some("pursuit") => Mode::Pursuit { laps: self.pursuit_laps },
                    _ => Mode::Race { laps: self.race_laps },
                };
                self.race.mode = mode;
                Some(format!("Session type: {}", mode.label()))
            }
            "new_session" => {
                self.new_race();
                Some("Times cleared – new session.".into())
            }
            "end_race" => {
                if self.champ_phase != champ_page::Phase::Off || !self.race.mode.is_race() {
                    return None;
                }
                self.race.end_race();
                self.race_log.push("Race ended by race control".into());
                Some("Race ended by race control.".into())
            }
            "start_lights" => {
                self.send(Command::Start);
                Some("Start lights".into())
            }
            "safety_car" => {
                if let Some(n) = num(v, "speed") {
                    self.set_sc_speed(n.clamp(0, 15) as u8);
                }
                if let Some(on) = flag(v, "on") {
                    self.set_safety_car(on);
                }
                None
            }
            "pace_car" => {
                self.send(Command::Esc);
                Some("Pace car / ESC".into())
            }
            "demo" => {
                if flag(v, "on").unwrap_or(true) {
                    self.start_demo();
                    Some("Demo mode".into())
                } else {
                    self.disconnect();
                    Some("Disconnected.".into())
                }
            }
            // ---- weather
            "weather" => {
                let w = &mut self.weather_set;
                if let Some(b) = flag(v, "enabled") {
                    w.enabled = b;
                }
                for (key, slot, lo, hi) in [
                    ("chance", &mut w.chance, 0, 100),
                    ("rain_min", &mut w.rain_min, 1, 20),
                    ("slick_wet", &mut w.slick_wet, 10, 100),
                    ("rain_wet", &mut w.rain_wet, 10, 100),
                    ("rain_dry", &mut w.rain_dry, 10, 100),
                ] {
                    if let Some(n) = num(v, key) {
                        *slot = n.clamp(lo, hi) as u32;
                    }
                }
                let off = !w.enabled;
                if save {
                    self.weather_set.save();
                }
                if off && self.weather.raining {
                    self.set_rain(false);
                }
                Some("WEATHER".into())
            }
            "rain" => {
                let on = flag(v, "on").unwrap_or(true);
                if on != self.weather.raining {
                    self.set_rain(on);
                }
                None
            }
            // ---- tyres
            "tyres" => {
                let t = &mut self.race.tyres;
                if let Some(b) = flag(v, "enabled") {
                    t.enabled = b;
                }
                if let Some(n) = num(v, "wear_pct") {
                    t.wear = n.clamp(0, 300) as f32 / 100.0;
                }
                if let Some(n) = num(v, "change_secs") {
                    t.change_secs = n.clamp(0, 15) as u32;
                }
                if let Some(b) = flag(v, "change_in_pits") {
                    t.change_in_pits = b;
                }
                if let Some(b) = flag(v, "slow_car") {
                    t.slow_car = b;
                }
                if save {
                    self.race.tyres.save();
                }
                Some("TYRE SETTINGS".into())
            }
            "change_tyres" => {
                let i = (num(v, "num")? - 1) as usize;
                if i >= 6 {
                    return None;
                }
                let kind = if text(v, "kind").as_deref() == Some("rain") { TyreKind::Rain } else { TyreKind::Slick };
                let m = self.race.change_tyres_to(i, kind)?;
                self.race_log.push(m.clone());
                Some(m)
            }
            // ---- penalties
            "penalty" => {
                let i = (num(v, "num")? - 1) as usize;
                let k = num(v, "idx")? as usize;
                if i >= 6 || !self.race.cars[i].active {
                    return None;
                }
                let p = self.catalog.items.get(k)?.clone();
                let reason = text(v, "reason").unwrap_or_default();
                self.give_penalty(i, &p, &reason);
                None
            }
            "undo_penalty" => {
                let k = num(v, "k")? as usize;
                if k < self.given.len() {
                    self.undo_penalty(k);
                }
                None
            }
            // ---- drivers and cars
            "add_driver" => {
                let name = text(v, "name").filter(|n| !n.is_empty())?;
                self.garage.drivers.push(name.clone());
                self.garage_changed();
                Some(format!("+ {name}"))
            }
            "driver_color" => {
                let k = num(v, "idx")? as usize;
                if k >= self.garage.drivers.len() {
                    return None;
                }
                let c = text(v, "color").and_then(|c| parse_hex(&c));
                self.garage.set_driver_color(k, c);
                self.garage_changed();
                None
            }
            "rename_driver" => {
                let k = num(v, "idx")? as usize;
                let name = text(v, "name").filter(|n| !n.is_empty())?;
                *self.garage.drivers.get_mut(k)? = name;
                self.garage_changed();
                None
            }
            "remove_driver" => {
                let k = num(v, "idx")? as usize;
                if k >= self.garage.drivers.len() {
                    return None;
                }
                let name = self.garage.drivers[k].clone();
                self.garage.remove_driver(k);
                self.garage_changed();
                Some(format!("− {name}"))
            }
            "add_car" => {
                let name = text(v, "name").filter(|n| !n.is_empty())?;
                let color = text(v, "color").and_then(|c| parse_hex(&c)).unwrap_or(CAR_COLORS[self.garage.cars.len() % 6]);
                self.garage.cars.push(CarModel::new(&name, color));
                self.garage_changed();
                Some(format!("+ {name}"))
            }
            "remove_car" => {
                let k = num(v, "idx")? as usize;
                if k >= self.garage.cars.len() {
                    return None;
                }
                let name = self.garage.cars[k].name.clone();
                self.garage.remove_car(k);
                self.garage_changed();
                Some(format!("− {name}"))
            }
            "assign" => {
                let i = num(v, "slot")? as usize;
                if i >= 6 {
                    return None;
                }
                // like the Assign page: a car or driver can only be on one controller
                if let Some(d) = v.get("driver") {
                    let k = d.as_u64().map(|x| x as usize).filter(|&x| x < self.garage.drivers.len());
                    self.assign_driver(i, k);
                }
                if let Some(c) = v.get("car") {
                    let k = c.as_u64().map(|x| x as usize).filter(|&x| x < self.garage.cars.len());
                    self.assign_car(i, k);
                }
                None
            }
            "tune" => {
                let i = num(v, "slot")? as usize;
                if i >= 6 {
                    return None;
                }
                let old = self.tune_of(i);
                let get = |k: &str, d: u8| num(v, k).map(|n| n.clamp(0, 15) as u8).unwrap_or(d);
                let t = Tune { speed: get("speed", old.speed), brake: get("brake", old.brake), fuel: get("fuel", old.fuel) };
                self.set_tune_of(i, t);
                if self.auto_send {
                    self.send_tune(i);
                }
                None
            }
            // ---- track
            "track" => {
                self.tracks.active = v.get("id").and_then(|x| x.as_u64()).filter(|&id| self.tracks.get(id).is_some());
                self.tracks_changed();
                None
            }
            _ => None,
        }
    }
}
