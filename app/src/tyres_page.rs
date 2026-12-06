//! Tyre wear and tyre changes: the settings (wear speed slider, change time)
//! and the tyre state of every car with a button to change tyres by hand.

use super::*;
use crate::race::{TyreKind, TyreSettings, TYRE_LOW};

/// Colour for tyres in condition `pct`.
pub(crate) fn tyre_color(pct: f32) -> Color32 {
    if pct < 10.0 {
        BAD
    } else if pct < TYRE_LOW {
        Color32::from_rgb(255, 120, 40)
    } else if pct < 50.0 {
        ACCENT
    } else {
        GOOD
    }
}

/// A tyre drawn as a ring that empties as it wears, with the percent inside.
pub(crate) fn paint_tyre(p: &egui::Painter, c: Pos2, radius: f32, pct: f32, text: bool) {
    let frac = (pct / 100.0).clamp(0.0, 1.0);
    let w = (radius * 0.30).max(2.0);
    // rubber
    p.circle_filled(c, radius, Color32::from_rgb(22, 23, 28));
    p.circle_stroke(c, radius - w / 2.0, Stroke::new(w, Color32::from_rgb(52, 56, 68)));
    // remaining grip as an arc, clockwise from the top
    if frac > 0.0 {
        let n = (64.0 * frac).ceil().max(2.0) as usize;
        let start = -std::f32::consts::FRAC_PI_2;
        let pts: Vec<Pos2> = (0..=n)
            .map(|k| {
                let a = start + std::f32::consts::TAU * frac * k as f32 / n as f32;
                c + Vec2::new(a.cos(), a.sin()) * (radius - w / 2.0)
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(w, tyre_color(pct))));
    }
    // rim
    p.circle_filled(c, radius - w - 1.0, Color32::from_rgb(34, 37, 46));
    if text {
        p.text(c, Align2::CENTER_CENTER, tr(format!("{:.0}", pct.ceil())), FontId::proportional(radius * 0.72), TEXT);
    } else {
        p.circle_filled(c, radius * 0.18, Color32::from_gray(120));
    }
}

/// Blue for rain tyres.
pub(crate) const RAIN_BLUE: Color32 = Color32::from_rgb(70, 150, 255);

/// A small blue "W" badge on a tyre gauge when the car is on rain (wet) tyres.
pub(crate) fn paint_tyre_kind(p: &egui::Painter, c: Pos2, radius: f32, kind: TyreKind) {
    if kind != TyreKind::Rain {
        return;
    }
    let b = c + Vec2::new(radius * 0.72, radius * 0.72);
    let br = (radius * 0.42).max(6.0);
    p.circle_filled(b, br, RAIN_BLUE);
    p.circle_stroke(b, br, Stroke::new(1.5_f32, Color32::from_rgb(20, 22, 28)));
    p.text(b, Align2::CENTER_CENTER, tr("W"), FontId::proportional(br * 1.2), Color32::WHITE);
}

impl App {
    /// The slider for the wear speed (also used on the session page). Returns true when changed.
    pub(crate) fn wear_slider(&mut self, ui: &mut egui::Ui, width: f32) -> bool {
        let t = &mut self.race.tyres;
        let mut pct = (t.wear * 100.0).round();
        ui.spacing_mut().slider_width = width;
        let r = ui.add(egui::Slider::new(&mut pct, 0.0..=300.0).step_by(5.0).suffix(tr(" %")).show_value(true));
        if r.changed() {
            t.wear = pct / 100.0;
        }
        let laps = match t.laps_per_set() {
            Some(n) => format!("{} · a set lasts about {n} laps", t.wear_name()),
            None => "Off · tyres do not wear".to_string(),
        };
        ui.label(RichText::new(tr(laps)).size(12.5).color(if t.wear > 0.001 { ACCENT } else { DIM }));
        r.changed()
    }

    fn tyres_changed(&mut self) {
        if self.screenshot.is_none() {
            self.race.tyres.save();
        }
    }

    /// Engine power steps taken away from controller `i`: worn tyres, and rain (or rain tyres on a dry track).
    pub(crate) fn tyre_drop(&self, i: usize) -> u8 {
        let car = &self.race.cars[i];
        let speed = self.tune_of(i).speed.min(15);
        let weather = self.weather_set.power_drop(speed, self.weather.raining, car.tyre_kind);
        // worn tyres take their share of what the weather leaves
        let wear = self.race.tyres.speed_drop(car.tyre, speed.saturating_sub(weather));
        wear.saturating_add(weather)
    }

    /// "Worn tyres slow the car down": on/off and how slow (also on the Session page).
    /// Returns true when changed.
    pub(crate) fn worn_power_ui(&mut self, ui: &mut egui::Ui, width: f32) -> bool {
        let mut changed = ui.checkbox(&mut self.race.tyres.slow_car, tr("Worn tyres slow the car down")).changed();
        if !self.race.tyres.slow_car {
            return changed;
        }
        ui.label(RichText::new(tr("Power left on worn out tyres")).size(12.5));
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = width;
            changed |= ui
                .add(egui::Slider::new(&mut self.race.tyres.worn_power, crate::race::WORN_POWER_MIN..=100).step_by(5.0).suffix(tr(" %")))
                .on_hover_text(tr("Lower = the cars get slower. 100 % = no slowing."))
                .changed();
        });
        // what that means for a car with full power, as sent to the Control Unit
        let full = 15 - self.race.tyres.speed_drop(0.0, 15);
        ui.add(egui::Label::new(RichText::new(tr(format!("Below 50 % tyres the cars get slower bit by bit, down to engine power {full} of 15."))).size(12.0).color(DIM)).wrap());
        // which cars are slowed right now
        let slowed: Vec<String> = (0..6)
            .filter(|&i| self.race.cars[i].active)
            .filter_map(|i| {
                let speed = self.tune_of(i).speed.min(15);
                let drop = self.tyre_drop(i);
                (drop > 0).then(|| format!("{}: {}/15", i + 1, speed.saturating_sub(drop)))
            })
            .collect();
        if !slowed.is_empty() {
            ui.label(RichText::new(tr(format!("Slowed now – {}", slowed.join("   ")))).size(12.0).color(ACCENT));
        }
        if self.demo.is_none() && !matches!(self.conn, Conn::Online(_)) {
            ui.label(RichText::new(tr("Connect to the track so the power can be sent.")).size(12.0).color(DIM));
        }
        changed
    }

    /// Move the weather on, tell the ticker, and fit the matching tyres at the next stop.
    pub(crate) fn weather_tick(&mut self) {
        let now = Instant::now();
        if let Some(m) = self.weather.tick(&self.weather_set, now) {
            self.race_log.push(m.clone());
            self.push_log(m);
        }
        self.race.pit_kind = if self.weather.raining { TyreKind::Rain } else { TyreKind::Slick };
    }

    /// Start or stop the rain by hand.
    pub(crate) fn set_rain(&mut self, rain: bool) {
        let now = Instant::now();
        let m = if rain { self.weather.start_rain(&self.weather_set, now) } else { self.weather.stop_rain(now) };
        self.race_log.push(m.clone());
        self.push_log(m);
        self.race.pit_kind = if rain { TyreKind::Rain } else { TyreKind::Slick };
    }

    /// Keep the track's engine power in step with the tyres, and let demo drivers box for tyres.
    pub(crate) fn tyre_tick(&mut self) {
        for i in 0..6 {
            let drop = self.tyre_drop(i);
            // only the engine power: the fuel value on the Control Unit is left alone
            if self.sent_drop[i] != drop {
                self.send_power(i);
            }
            if let Some(d) = self.demo.as_mut() {
                let ty = self.race.tyres;
                let car = &self.race.cars[i];
                // Simulated drivers also box when the weather needs the other tyres.
                let wrong = car.active && car.tyre_kind != self.race.pit_kind;
                if !wrong && car.tyre >= 99.0 {
                    self.demo_tyre_req[i] = false;
                } else if ty.change_in_pits && ((ty.enabled && car.tyre < 20.0) || wrong) && !self.demo_tyre_req[i] {
                    self.demo_tyre_req[i] = true;
                    d.request_stop(i, ty.change_secs);
                }
            }
        }
    }

    pub(crate) fn tyres_page(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            Page::Tyres,
            "Tyres",
            "Tyres wear a little every lap. Drive into the pit lane and wait to get new ones – or change them here by hand.",
        );
        ui.add_space(12.0);
        let total = ui.available_width();
        let left_w = 400.0_f32.min(total * 0.38);
        let mut changed = false;
        ui.horizontal_top(|ui| {
            // ---- settings
            card(ui, left_w, |ui| {
                card_head(ui, "TYRE SETTINGS");
                ui.add_space(4.0);
                changed |= ui.checkbox(&mut self.race.tyres.enabled, RichText::new(tr("Tyres wear out")).size(15.0)).changed();
                ui.add_enabled_ui(self.race.tyres.enabled, |ui| {
                    ui.add_space(10.0);
                    ui.label(RichText::new(tr("Wear speed")).size(15.0).strong());
                    ui.label(RichText::new(tr("How fast the tyres wear. 100 % = normal, 0 % = no wear.")).size(12.0).color(DIM));
                    changed |= self.wear_slider(ui, left_w - 120.0);
                    ui.horizontal_wrapped(|ui| {
                        for (name, v) in [("Slow", 0.5), ("Normal", 1.0), ("Fast", 1.5), ("Extreme", 3.0)] {
                            let on = (self.race.tyres.wear - v).abs() < 0.01;
                            if ui.selectable_label(on, tr(name)).clicked() {
                                self.race.tyres.wear = v;
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(14.0);
                    ui.label(RichText::new(tr("Tyre change")).size(15.0).strong());
                    changed |= ui.checkbox(&mut self.race.tyres.change_in_pits, tr("New tyres when a car stops in the pit lane")).changed();
                    ui.add_enabled_ui(self.race.tyres.change_in_pits, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(tr("Time in the box"));
                            ui.spacing_mut().slider_width = left_w - 230.0;
                            changed |= ui.add(egui::Slider::new(&mut self.race.tyres.change_secs, 0..=15).suffix(tr(" s"))).changed();
                        });
                        ui.label(
                            RichText::new(tr("The car must stand in the pit lane this long. Leaving early = still on old tyres.")).size(12.0).color(DIM),
                        );
                    });
                    ui.add_space(14.0);
                    ui.label(RichText::new(tr("Grip")).size(15.0).strong());
                    changed |= self.worn_power_ui(ui, left_w - 120.0);
                });
                ui.add_space(14.0);
                if ui.add(egui::Button::new(RichText::new(tr("🔧 New tyres for everyone")).size(15.0)).min_size(Vec2::new(left_w - 28.0, 34.0))).clicked() {
                    for i in 0..CARS {
                        if self.race.cars[i].active {
                            self.race.change_tyres(i);
                        }
                    }
                    self.push_log("New tyres for every car.".into());
                }
                if ui.small_button(tr("Reset to standard settings")).clicked() {
                    self.race.tyres = TyreSettings::default();
                    changed = true;
                }
            });
            ui.add_space(16.0);
            // ---- every car (takes the rest of the width)
            let right_w = ui.available_width() - 2.0;
            egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(right_w - 28.0);
                ui.set_min_height(480.0);
                ui.vertical(|ui| self.tyre_cards(ui, right_w - 28.0));
            });
        });
        if changed {
            self.tyres_changed();
        }
    }

    fn tyre_cards(&mut self, ui: &mut egui::Ui, width: f32) {
        card_head(ui, "TYRES OF EVERY CAR");
        ui.add_space(6.0);
        let cars: Vec<usize> = (0..6).filter(|&i| self.race.cars[i].active).collect();
        if cars.is_empty() {
            ui.label(RichText::new(tr("No cars yet. Choose drivers on the Drivers page, or start the demo.")).color(DIM));
            return;
        }
        let cols = 2;
        let gap = 12.0;
        let w = ((width - gap * (cols as f32 - 1.0) - ui.spacing().item_spacing.x * 2.0) / cols as f32).floor();
        let now = Instant::now();
        let secs = self.race.tyres.change_secs as f32;
        let mut change = None;
        for row in cars.chunks(cols) {
            ui.horizontal_top(|ui| {
                for (k, &i) in row.iter().enumerate() {
                    if k > 0 {
                        ui.add_space(gap);
                    }
                    let car = self.race.cars[i].clone();
                    let color = self.color_of(i);
                    egui::Frame::new().fill(Color32::from_rgb(30, 34, 45)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.set_width(w - 20.0);
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(78.0), Sense::hover());
                            paint_tyre(ui.painter(), r.center(), 37.0, car.tyre, true);
                            paint_tyre_kind(ui.painter(), r.center(), 37.0, car.tyre_kind);
                            ui.vertical(|ui| {
                                ui.set_max_width((w - 20.0 - 78.0 - ui.spacing().item_spacing.x).max(60.0));
                                ui.horizontal(|ui| {
                                    car_badge(ui, i, 22.0, color);
                                    ui.label(RichText::new(tr(&car.name)).size(17.0).strong());
                                });
                                let (state, col) = if let Some(left) = car.tyre_change_left(now, secs) {
                                    (format!("🔧 Changing tyres… {} s", left.ceil() as u32), Color32::from_rgb(90, 160, 255))
                                } else if car.show_new_tyres(now) {
                                    ("✔ New tyres fitted".to_string(), GOOD)
                                } else if car.in_pit {
                                    ("In the pit lane".to_string(), ACCENT)
                                } else if car.tyre_kind != self.race.pit_kind && (self.weather_set.enabled || self.weather.raining) {
                                    let need = if self.weather.raining { "Raining – box for rain tyres!" } else { "Dry track – box for slicks!" };
                                    (need.to_string(), RAIN_BLUE)
                                } else if car.tyre <= 0.0 {
                                    ("Worn out – box now!".to_string(), BAD)
                                } else if car.tyre < TYRE_LOW {
                                    ("Worn – box soon".to_string(), tyre_color(car.tyre))
                                } else {
                                    ("On track".to_string(), DIM)
                                };
                                ui.label(RichText::new(tr(state)).color(col));
                                let drop = self.tyre_drop(i);
                                let grip = if drop == 0 { "full power".to_string() } else { format!("−{drop} engine power") };
                                let kind = if car.tyre_kind == TyreKind::Rain { "Rain tyres" } else { "Slicks" };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tr(format!(
                                            "{kind} · {} laps on this set · {} change{} · {grip}",
                                            car.tyre_laps,
                                            car.tyre_changes,
                                            if car.tyre_changes == 1 { "" } else { "s" }
                                        )))
                                        .size(12.0)
                                        .color(DIM),
                                    )
                                    .wrap(),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button(tr("🔧 Slicks")).on_hover_text(tr("Fit a new set of slicks (dry tyres) now")).clicked() {
                                        change = Some((i, TyreKind::Slick));
                                    }
                                    if ui.button(RichText::new(tr("☔ Rain tyres")).color(RAIN_BLUE)).on_hover_text(tr("Fit a new set of rain tyres now")).clicked() {
                                        change = Some((i, TyreKind::Rain));
                                    }
                                });
                            });
                        });
                    });
                }
            });
            ui.add_space(gap);
        }
        if let Some((i, kind)) = change {
            if let Some(m) = self.race.change_tyres_to(i, kind) {
                self.race_log.push(m.clone());
                self.push_log(m);
            }
        }
    }
}
