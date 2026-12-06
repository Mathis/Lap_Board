//! Settings page to tune each car: engine power, brake and fuel tank.
//! The values are stored with the car and sent to its controller.

use super::*;
use crate::garage::Tune;

/// A bar of 15 steps you can click or drag. Returns (value changed, finished
/// changing — release of the mouse or a click).
fn step_bar(ui: &mut egui::Ui, value: &mut u8, color: Color32, width: f32) -> (bool, bool) {
    let h = 22.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click_and_drag());
    let mut changed = false;
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on() {
            let v = (((pos.x - rect.left()) / rect.width()) * 15.0).round().clamp(0.0, 15.0) as u8;
            if v != *value {
                *value = v;
                changed = true;
            }
        }
    }
    let p = ui.painter();
    let gap = 2.0;
    let seg = (rect.width() - gap * 14.0) / 15.0;
    for k in 0..15u8 {
        let x = rect.left() + k as f32 * (seg + gap);
        let r = Rect::from_min_size(Pos2::new(x, rect.top() + 2.0), Vec2::new(seg, h - 4.0));
        let on = k < *value;
        // steps get brighter towards the top
        let c = if on { color.gamma_multiply(0.45 + 0.55 * (k as f32 / 14.0)) } else { Color32::from_rgb(44, 48, 60) };
        p.rect_filled(r, CornerRadius::same(2), c);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    (changed, resp.drag_stopped() || resp.clicked())
}

/// Lowest and highest fuel use (percent of normal) on the slider.
pub(crate) const FUEL_RATE_MIN: u32 = 25;
pub(crate) const FUEL_RATE_MAX: u32 = 300;

/// The tank setting sent to the Control Unit for a car tuned to `tank` (0..=15) when fuel is
/// used at `rate` percent: twice as fast = half the tank. Slower only goes up to the full tank (15).
pub(crate) fn fuel_word(tank: u8, rate: u32) -> u8 {
    if tank == 0 {
        return 0;
    }
    let rate = rate.clamp(FUEL_RATE_MIN, FUEL_RATE_MAX);
    ((tank as u32 * 100 + rate / 2) / rate).clamp(1, 15) as u8
}

fn fuel_file() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(std::path::PathBuf::from(base).join("LapBoard").join("fuel.txt"))
}

/// The saved fuel use (percent), 100 when nothing is saved.
pub(crate) fn load_fuel_rate() -> u32 {
    fuel_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("rate\t").and_then(|v| v.trim().parse::<u32>().ok())))
        .map(|r| r.clamp(FUEL_RATE_MIN, FUEL_RATE_MAX))
        .unwrap_or(100)
}

pub(crate) fn save_fuel_rate(rate: u32) {
    let Some(path) = fuel_file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("rate\t{rate}\n"));
}

impl App {
    /// Tuning of the car on controller `i` (or of the controller itself when no car is chosen).
    pub(crate) fn tune_of(&self, i: usize) -> Tune {
        match self.garage.slot_car[i].and_then(|k| self.garage.cars.get(k)) {
            Some(c) => c.tune,
            None => self.slot_tune[i],
        }
    }

    pub(crate) fn set_tune_of(&mut self, i: usize, t: Tune) {
        match self.garage.slot_car[i] {
            Some(k) if k < self.garage.cars.len() => self.garage.cars[k].tune = t,
            _ => self.slot_tune[i] = t,
        }
        if self.screenshot.is_none() {
            self.garage.save();
        }
    }

    /// Send the tuning of controller `i` to the track (or the demo). Returns false when not connected.
    pub(crate) fn send_tune(&mut self, i: usize) -> bool {
        let t = self.tune_of(i);
        // Worn tyres take some engine power away (see the Tyres page).
        let drop = self.tyre_drop(i);
        // Safety car: every car gets the same engine power, whatever its tuning, tyres or the weather.
        let speed = if self.safety_car { self.sc_speed.min(15) } else { t.speed.saturating_sub(drop) };
        if let Some(d) = self.demo.as_mut() {
            // the demo uses the fuel rate itself (see the Session page)
            d.set_tune(i, speed, t.brake, t.fuel);
        } else if matches!(self.conn, Conn::Online(_)) {
            let address = i as u8;
            // faster or slower fuel use: a smaller or bigger tank on the Control Unit
            let tank = fuel_word(t.fuel, self.fuel_rate);
            for (word, value) in [(protocol::WORD_SPEED, speed), (protocol::WORD_BRAKE, t.brake), (protocol::WORD_FUEL, tank)] {
                self.send(Command::SetWord { word, address, value });
            }
        } else {
            return false;
        }
        self.sent_tune[i] = Some(t);
        self.sent_drop[i] = drop;
        true
    }

    /// Send only the engine power of controller `i` (worn tyres or the weather changed it).
    /// Brake and fuel stay as they are on the track.
    pub(crate) fn send_power(&mut self, i: usize) -> bool {
        let t = self.tune_of(i);
        let drop = self.tyre_drop(i);
        let speed = if self.safety_car { self.sc_speed.min(15) } else { t.speed.saturating_sub(drop) };
        if let Some(d) = self.demo.as_mut() {
            d.set_tune(i, speed, t.brake, t.fuel);
        } else if matches!(self.conn, Conn::Online(_)) {
            self.send(Command::SetWord { word: protocol::WORD_SPEED, address: i as u8, value: speed });
            // shown in the event log, to check it on the track
            let name = self.race.cars[i].name.clone();
            self.push_log(format!("{name}: engine power {speed} of 15 sent"));
        } else {
            return false;
        }
        self.sent_drop[i] = drop;
        true
    }

    pub(crate) fn send_all_tunes(&mut self) -> usize {
        let mut n = 0;
        for i in 0..6 {
            if self.send_tune(i) {
                n += 1;
            }
        }
        n
    }

    pub(crate) fn tuning_page(&mut self, ui: &mut egui::Ui) {
        let connected = self.demo.is_some() || matches!(self.conn, Conn::Online(_));
        ui.horizontal(|ui| {
            page_title(ui, Page::Tuning, "Car tuning");
            ui.add_space(20.0);
            ui.checkbox(&mut self.auto_send, tr("Send changes to the track right away"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(connected, egui::Button::new(RichText::new(tr("⚡ Send all to track")).size(15.0))).clicked() {
                    let n = self.send_all_tunes();
                    self.push_log(format!("Tuning sent for {n} controllers."));
                }
                ui.separator();
                for (name, t) in [("Full", Tune::default()), ("Pro", Tune::PRO), ("Club", Tune::CLUB), ("Beginner", Tune::BEGINNER)] {
                    if ui.button(tr(name)).on_hover_text(tr(format!("Set every car to {name}"))).clicked() {
                        for i in 0..6 {
                            self.set_tune_of(i, t);
                        }
                        if self.auto_send {
                            self.send_all_tunes();
                        }
                    }
                }
                ui.label(RichText::new(tr("All cars:")).color(DIM));
            });
        });
        ui.label(
            RichText::new(tr(
                "Engine power sets the top speed, brake how hard the car stops when you let go of the throttle, fuel tank how far it goes before a pit stop. \
                 Values 0–15, higher = more. Tuning is saved with the car."),
            )
            .color(DIM),
        );
        if !connected {
            ui.label(RichText::new(tr("Not connected – connect to the track (top right) or start the demo to send tuning.")).color(ACCENT));
        }
        ui.add_space(8.0);

        let total = ui.available_width();
        let gap_x = 14.0;
        let col_w = ((total - 2.0 * gap_x - 4.0 * ui.spacing().item_spacing.x) / 3.0).floor();
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for row in 0..2 {
                ui.horizontal_top(|ui| {
                    for col in 0..3 {
                        let i = row * 3 + col;
                        self.tune_card(ui, &ctx, i, col_w, connected);
                        if col < 2 {
                            ui.add_space(gap_x);
                        }
                    }
                });
                ui.add_space(12.0);
            }
        });
    }

    fn tune_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, i: usize, w: f32, connected: bool) {
        let color = self.color_of(i);
        let tex = self.slot_texture(ctx, i);
        let used = self.garage.slot_driver[i].is_some() || self.garage.slot_car[i].is_some();
        let mut t = self.tune_of(i);
        let before = t;
        let mut commit = false;
        egui::Frame::new()
            .fill(if used { PANEL } else { Color32::from_rgb(21, 23, 30) })
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                let inner = w - 24.0;
                ui.set_width(inner);
                ui.vertical(|ui| {
                ui.set_width(inner);
                // ---- photo with controller number and names
                let (r, _) = ui.allocate_exact_size(Vec2::new(inner, 92.0), Sense::hover());
                let photo = Rect::from_min_size(r.min, Vec2::new(92.0 * 1.55, 92.0));
                paint_photo(ui, photo, tex.as_ref(), self.car_color_of(i), 8);
                let badge = Rect::from_min_size(photo.left_bottom() + Vec2::new(-4.0, -26.0), Vec2::splat(30.0));
                ui.painter().rect_filled(badge, CornerRadius::same(6), color);
                ui.painter().text(badge.center(), Align2::CENTER_CENTER, tr(format!("{}", i + 1)), FontId::proportional(18.0), ink_on(color));
                let x = photo.right() + 14.0;
                let driver = self.garage.driver_of(i).unwrap_or("No driver").to_string();
                let car = self.car_name(i).unwrap_or_else(|| "No car chosen".into());
                ui.painter().text(Pos2::new(x, r.top() + 18.0), Align2::LEFT_CENTER, tr(format!("CONTROLLER {}", i + 1)), FontId::proportional(11.5), DIM);
                ui.painter().text(Pos2::new(x, r.top() + 44.0), Align2::LEFT_CENTER, tr(driver), FontId::proportional(20.0), if used { TEXT } else { DIM });
                ui.painter().text(Pos2::new(x, r.top() + 70.0), Align2::LEFT_CENTER, tr(car), FontId::proportional(14.0), DIM);
                ui.add_space(8.0);

                // ---- three tuning bars
                let bar_w = (inner - 200.0).max(80.0);
                for (label, value, c) in [
                    ("Engine power", &mut t.speed, Color32::from_rgb(235, 80, 60)),
                    ("Brake", &mut t.brake, Color32::from_rgb(70, 150, 255)),
                    ("Fuel tank", &mut t.fuel, Color32::from_rgb(255, 170, 40)),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tr(label)).size(13.0)));
                        let (_, done) = step_bar(ui, value, c, bar_w);
                        commit |= done;
                        if ui.small_button(tr("–")).clicked() && *value > 0 {
                            *value -= 1;
                            commit = true;
                        }
                        ui.label(RichText::new(tr(format!("{:>2}", value))).monospace().size(15.0).strong());
                        if ui.small_button(tr("+")).clicked() && *value < 15 {
                            *value += 1;
                            commit = true;
                        }
                    });
                }
                ui.add_space(6.0);
                // ---- quick settings and send
                ui.horizontal(|ui| {
                    for (name, q) in [("Beginner", Tune::BEGINNER), ("Club", Tune::CLUB), ("Pro", Tune::PRO)] {
                        if ui.selectable_label(t == q, tr(name)).clicked() {
                            t = q;
                            commit = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(connected, egui::Button::new(tr("Send"))).clicked() {
                            self.pending_send = Some(i);
                        }
                    });
                });
                let (txt, col) = match (self.sent_tune[i], connected) {
                    (Some(s), true) if s == t => ("✔ On the track", GOOD),
                    (_, true) => ("Changed – not sent yet", ACCENT),
                    (_, false) => ("Saved – not connected", DIM),
                };
                ui.label(RichText::new(tr(txt)).size(12.5).color(col));
                });
            });
        if t != before {
            self.set_tune_of(i, t);
        }
        if commit && self.auto_send && connected {
            self.send_tune(i);
        }
        if self.pending_send == Some(i) {
            self.pending_send = None;
            if self.send_tune(i) {
                let name = self.garage.driver_of(i).unwrap_or("controller").to_string();
                self.push_log(format!("Tuning sent to controller {} ({name}).", i + 1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuel_use_changes_the_tank_sent_to_the_track() {
        assert_eq!(fuel_word(15, 100), 15, "normal: the car's own tank");
        assert_eq!(fuel_word(15, 200), 8, "twice as fast: about half the tank");
        assert_eq!(fuel_word(12, 300), 4);
        assert_eq!(fuel_word(8, 50), 15, "slower: bigger tank, at most full");
        assert_eq!(fuel_word(15, 50), 15);
        assert_eq!(fuel_word(1, 300), 1, "never an empty tank by rounding");
        assert_eq!(fuel_word(0, 100), 0);
    }
}
