//! The app's side of the website: switch it on, show the address (and a QR
//! code to scan), and hand fresh data to the server a few times a second.

use super::*;
use crate::web::{self, Server};
use serde_json::{json, Value};

/// `web_qr_car` value for the admin page's QR code.
const ADMIN_QR: usize = 99;

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

impl App {
    /// Start or stop the server to match the settings.
    pub(crate) fn web_apply(&mut self) {
        let want = self.web_set.enabled && (self.screenshot.is_none() || crate::web_test());
        let running_port = self.web_server.as_ref().map(|s| s.port);
        if !want {
            if let Some(s) = self.web_server.take() {
                s.stop();
                self.push_log(tr("Website switched off."));
            }
            return;
        }
        // Admin access needs a PIN: make one the first time.
        if self.web_set.pin == 0 {
            self.web_set.pin = web::new_pin();
            if self.screenshot.is_none() {
                self.web_set.save();
            }
        }
        if running_port == Some(self.web_set.port) {
            return;
        }
        if let Some(s) = self.web_server.take() {
            s.stop();
        }
        match Server::start(self.web_set.port, self.web_data.clone(), crate::web_test()) {
            Ok(s) => {
                self.web_server = Some(s);
                self.web_err = None;
                self.web_last = None;
                let addr = web::addresses(self.web_set.port).into_iter().next().unwrap_or_default();
                self.push_log(tr(format!("Website on: {addr}")));
            }
            Err(e) => {
                self.web_err = Some(e.clone());
                self.push_log(e);
            }
        }
    }

    /// Fresh data for the website (live twice a second, statistics every few seconds).
    pub(crate) fn web_tick(&mut self) {
        if self.web_server.is_none() {
            return;
        }
        // Changes from the admin page are carried out right away.
        self.web_admin_apply();
        let now = Instant::now();
        if self.web_last.is_some_and(|t| now.duration_since(t).as_millis() < 500) {
            return;
        }
        let admin = (self.web_set.admin && self.web_set.pin != 0).then(|| self.web_admin_json().to_string());
        let pin = if self.web_set.admin { self.web_set.pin } else { 0 };
        if let Ok(mut d) = self.web_data.lock() {
            d.pin = pin;
            d.photo_dir = self.photo_dir.clone();
            d.admin = admin.unwrap_or_default();
        }
        let stats_due = self.web_last_stats.is_none_or(|t| now.duration_since(t).as_secs() >= 5) || self.history.sessions.len() != self.web_stats_n;
        self.web_last = Some(now);
        let live = self.web_live_json().to_string();
        let stats = if stats_due {
            self.web_last_stats = Some(now);
            self.web_stats_n = self.history.sessions.len();
            Some(self.web_stats_json().to_string())
        } else {
            None
        };
        if let Ok(mut d) = self.web_data.lock() {
            d.live = live;
            if let Some(s) = stats {
                d.stats = s;
            }
        }
    }

    fn web_live_json(&self) -> Value {
        let order = self.race.standings();
        let leader = order.first().copied();
        let now = Instant::now();
        let rows: Vec<Value> = order
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                let c = &self.race.cars[i];
                let last = c.last();
                let is_fastest = self.race.best_overall.map(|(b, _)| b) == Some(i);
                let mut tag = c.penalty_tag();
                if c.out_at.is_some() {
                    tag = None;
                }
                // The cars just in front and just behind, with the gap (for the driver's own phone).
                let ahead = (k > 0).then(|| {
                    let a = order[k - 1];
                    json!({ "driver": self.race.cars[a].name, "gap": tr(self.race.gap(a, i)) })
                });
                let behind = order.get(k + 1).map(|&b| json!({ "driver": self.race.cars[b].name, "gap": tr(self.race.gap(i, b)) }));
                let stops_needed = match self.race.mode {
                    Mode::Endurance { stops, .. } => Some(stops),
                    _ => None,
                };
                json!({
                    "ahead": ahead,
                    "behind": behind,
                    "tyre_kind": tr(c.tyre_kind.name()),
                    "pit_stops": c.pit_stops,
                    "stops_needed": stops_needed,
                    "stop_go_wait": c.stop_go_left(now).map(|s| s.ceil() as u32),
                    "tyre_change_wait": c.tyre_change_left(now, self.race.tyres.change_secs as f32).map(|s| s.ceil() as u32),
                    "pos": k + 1,
                    "num": i + 1,
                    "driver": c.name,
                    "car": self.car_name(i),
                    "color": hex(self.color_of(i)),
                    "laps": c.lap_count(),
                    "last": last,
                    "last_best": last.is_some() && last == c.best,
                    "best": c.best,
                    "fastest": is_fastest,
                    "gap": leader.map(|l| tr(self.race.gap(l, i))).unwrap_or_default(),
                    "tyre": if self.race.tyres.enabled { Some(c.tyre) } else { None },
                    "fuel": c.fuel,
                    "pit": c.in_pit,
                    "out": c.out_at.is_some(),
                    "finished": c.finished,
                    "penalty": tag.map(tr),
                    "laps_list": c.laps,
                })
            })
            .collect();
        let fastest = self.race.best_overall.map(|(i, ms)| json!({ "driver": self.race.cars[i].name, "ms": ms }));
        let progress_text = match self.race.mode {
            Mode::Training => String::new(),
            Mode::Race { laps } => {
                let lead = leader.map(|l| self.race.cars[l].lap_count()).unwrap_or(0).min(laps as usize);
                tr(format!("{} / {} laps  ·  {} to go", lead, laps, laps as usize - lead))
            }
            Mode::Knockout { .. } => tr(format!("{} cars left", self.race.cars_left())),
            _ => match self.race.time_left(now) {
                Some(left) => tr(format!("{}:{:02} left", left.as_secs() / 60, left.as_secs() % 60)),
                None => String::new(),
            },
        };
        let track = self.tracks.active_track().map(|t| format!("🏁 {} ({:.1} m)", t.name, t.length_m)).unwrap_or_default();
        let weather = if self.weather.raining { tr("☔ Raining") } else { String::new() };
        let ticker: Vec<String> = self.race_log.iter().rev().take(8).map(tr).collect();
        let laps_target = match self.race.mode {
            Mode::Race { laps } => Some(laps),
            _ => None,
        };
        json!({
            "laps_target": laps_target,
            "time_left": self.race.time_left(now).map(|d| d.as_secs()),
            "over": self.race.is_over(),
            "flag": self.race.flag,
            "safety_car": self.safety_car || self.race.pace_car_out(now),
            "sc_speed": self.sc_speed,
            "title": tr(self.session_title(&order)),
            "track": track,
            "weather": weather,
            "progress": if self.race.is_over() { 1.0 } else { self.race.progress(now) },
            "progress_text": progress_text,
            "fastest": fastest,
            "rows": rows,
            "ticker": ticker,
        })
    }

    fn web_stats_json(&self) -> Value {
        let drivers: Vec<Value> = self
            .history
            .totals(true, false, None)
            .into_iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "color": format!("#{:02x}{:02x}{:02x}", t.color[0], t.color[1], t.color[2]),
                    "sessions": t.sessions,
                    "races": t.races,
                    "wins": t.wins,
                    "podiums": t.podiums,
                    "laps": t.laps,
                    "best": t.best.as_ref().map(|b| b.0),
                    "best_with": t.best.as_ref().map(|b| b.1.clone()),
                    "best_when": t.best.as_ref().map(|b| b.2.clone()),
                })
            })
            .collect();
        let sessions: Vec<Value> = self
            .history
            .sessions
            .iter()
            .rev()
            .take(30)
            .map(|s| {
                json!({
                    "date": s.short_date(),
                    "kind": tr(&s.kind),
                    "track": s.track,
                    "rain": s.rain,
                    "entries": s.entries.iter().map(|e| json!({
                        "pos": e.pos,
                        "driver": e.driver,
                        "car": e.car,
                        "color": format!("#{:02x}{:02x}{:02x}", e.color[0], e.color[1], e.color[2]),
                        "laps": e.counted,
                        "best": e.best,
                        "avg": e.average(),
                        "gap": tr(&e.gap),
                        "dsq": e.dsq,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({ "drivers": drivers, "sessions": sessions })
    }

    /// Button in the tab strip: shows whether the website is on and opens its window.
    pub(crate) fn web_button(&mut self, ui: &mut egui::Ui) {
        let on = self.web_server.is_some();
        let (txt, col) = if on { ("📱 Web ✔", GOOD) } else { ("📱 Web", DIM) };
        if ui
            .add(egui::Button::new(RichText::new(tr(txt)).color(col)).fill(Color32::from_rgb(30, 34, 45)))
            .on_hover_text(tr("Website for phones and tablets in the same Wi-Fi"))
            .clicked()
        {
            self.web_open = !self.web_open;
        }
    }

    /// The window with the switch, the address and a QR code.
    pub(crate) fn web_window(&mut self, ctx: &egui::Context) {
        if !self.web_open {
            return;
        }
        let mut open = true;
        let mut changed = false;
        egui::Window::new(tr("📱 Website for phones"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .anchor(egui::Align2::RIGHT_TOP, [-14.0, 104.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(tr("Other devices in the same Wi-Fi open the address below and see the live standings, every driver's records and the last races."))
                        .color(DIM),
                );
                ui.add_space(6.0);
                changed |= ui.checkbox(&mut self.web_set.enabled, RichText::new(tr("Website on")).size(16.0).strong()).changed();
                ui.horizontal(|ui| {
                    ui.label(tr("Port"));
                    changed |= ui.add(egui::DragValue::new(&mut self.web_set.port).range(1024..=65535)).on_hover_text(tr("Change only if 8080 is used by another program")).changed();
                });
                // admin access: change settings from a phone, protected by a PIN
                ui.horizontal(|ui| {
                    changed |= ui
                        .checkbox(&mut self.web_set.admin, tr("Admin over the website"))
                        .on_hover_text(tr("Change session, weather, tyres, penalties, drivers and cars from a phone – only with the PIN"))
                        .changed();
                    if self.web_set.admin && self.web_set.pin != 0 {
                        ui.label(RichText::new(tr("PIN")).color(DIM));
                        ui.label(RichText::new(format!("{:04}", self.web_set.pin)).monospace().size(18.0).strong().color(ACCENT));
                        if ui.small_button(tr("New PIN")).on_hover_text(tr("Phones that know the old PIN can no longer change anything")).clicked() {
                            self.web_set.pin = web::new_pin();
                            changed = true;
                        }
                    }
                });
                if let Some(e) = &self.web_err {
                    ui.label(RichText::new(e).color(BAD));
                }
                if self.web_server.is_some() {
                    let addrs = web::addresses(self.web_set.port);
                    ui.add_space(6.0);
                    for a in &addrs {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(a).monospace().size(16.0).color(ACCENT));
                            if ui.small_button(tr("Copy")).clicked() {
                                ui.ctx().copy_text(a.clone());
                            }
                        });
                    }
                    if let Some(a) = addrs.first() {
                        ui.add_space(6.0);
                        // A personal link for each driver: their phone opens straight on their own cockpit.
                        ui.label(RichText::new(tr("QR code for:")).strong());
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut self.web_qr_car, None, tr("Everybody"));
                            if self.web_set.admin {
                                ui.selectable_value(&mut self.web_qr_car, Some(ADMIN_QR), RichText::new(tr("⚙ Admin")).color(ACCENT));
                            }
                            for i in 0..6 {
                                if !self.race.cars[i].active {
                                    continue;
                                }
                                let label = RichText::new(format!("{} {}", i + 1, self.race.cars[i].name)).color(self.color_of(i));
                                ui.selectable_value(&mut self.web_qr_car, Some(i), label);
                            }
                        });
                        let link = match self.web_qr_car {
                            Some(ADMIN_QR) => format!("{a}/admin"),
                            Some(i) => format!("{a}/?car={}", i + 1),
                            None => a.clone(),
                        };
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&link).monospace().size(13.0).color(ACCENT));
                            if ui.small_button(tr("Copy")).clicked() {
                                ui.ctx().copy_text(link.clone());
                            }
                        });
                        paint_qr(ui, &link, 180.0);
                        let hint = match self.web_qr_car {
                            Some(ADMIN_QR) => tr(format!("Admin page: opening it asks for the PIN {}.", self.web_set.pin)),
                            Some(i) => tr(format!("{} scans this and sees their own position, times, fuel and tyres.", self.race.cars[i].name)),
                            None => tr("Scan with the phone camera to open the page."),
                        };
                        ui.label(RichText::new(hint).size(12.0).color(DIM));
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr("The first time, Windows may ask whether Lap Board may use the network: allow it for private networks."))
                            .size(12.0)
                            .color(DIM),
                    );
                } else {
                    ui.label(RichText::new(tr("Switched off – nobody can see the page.")).color(DIM));
                }
            });
        if !open {
            self.web_open = false;
        }
        if changed {
            if self.screenshot.is_none() {
                self.web_set.save();
            }
            self.web_apply();
        }
    }
}

/// A QR code for `text`, drawn as squares.
fn paint_qr(ui: &mut egui::Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else { return };
    let n = code.width();
    let colors = code.to_colors();
    let quiet = 2;
    let cells = n + 2 * quiet;
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(6), Color32::WHITE);
    let cell = size / cells as f32;
    for y in 0..n {
        for x in 0..n {
            if colors[y * n + x] == qrcode::Color::Dark {
                let min = r.min + Vec2::new((x + quiet) as f32 * cell, (y + quiet) as f32 * cell);
                p.rect_filled(Rect::from_min_size(min, Vec2::splat(cell + 0.3)), 0.0, Color32::BLACK);
            }
        }
    }
}
