//! Safety car: one button slows every car down to the same engine power.
//! While it is out, the tuning, worn tyres and rain are ignored for the
//! speed; when it comes in, every car gets its own settings back.
//! If wanted, the same button also sends the pace car of the Control Unit
//! out of the pit lane (and back in) by pressing its "Pace car / ESC" key.

use super::*;

/// Engine power for everyone behind the safety car, when nothing was saved yet.
pub(crate) const SC_DEFAULT_SPEED: u8 = 6;

fn file() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(std::path::PathBuf::from(base).join("LapBoard").join("safety_car.txt"))
}

/// The saved file: the speed on the first line, then "pace\t1" or "pace\t0".
fn read() -> (u8, bool) {
    let text = file().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let speed = text.lines().next().and_then(|l| l.trim().parse::<u8>().ok()).map(|v| v.min(15)).unwrap_or(SC_DEFAULT_SPEED);
    let pace = text.lines().find_map(|l| l.strip_prefix("pace\t")).map(|v| v.trim() == "1").unwrap_or(true);
    (speed, pace)
}

/// The saved safety car speed (0..=15).
pub(crate) fn load_speed() -> u8 {
    read().0
}

/// Does the safety car button also send the Control Unit's pace car out? (on unless switched off)
pub(crate) fn load_pace() -> bool {
    read().1
}

fn save(speed: u8, pace: bool) {
    let Some(path) = file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("{speed}\npace\t{}\n", if pace { 1 } else { 0 }));
}

impl App {
    /// Send the safety car out (or bring it in) and update every car on the track.
    pub(crate) fn set_safety_car(&mut self, out: bool) {
        if self.safety_car == out {
            return;
        }
        self.safety_car = out;
        let n = self.send_all_tunes();
        let msg = if out {
            format!("⚠ Safety car is out – no overtaking! All cars at power {}.", self.sc_speed)
        } else {
            "🏁 Safety car is in – race on!".to_string()
        };
        self.race_log.push(msg.clone());
        self.push_log(msg);
        if n == 0 && out {
            self.push_log("Not connected – connect to the track (top right) or start the demo to send tuning.".into());
        }
        self.pace_car_follow(out);
    }

    /// The pace car of the Control Unit follows the safety car button: its key is pressed once to
    /// send it out of the pit lane, and once more to call it back in.
    fn pace_car_follow(&mut self, out: bool) {
        if !self.sc_pace || !matches!(self.conn, Conn::Online(_)) {
            self.sc_pace_sent = false;
            return;
        }
        let on_track = self.race.pace_car_out(Instant::now());
        if out && !on_track && !self.sc_pace_sent {
            self.send(Command::Esc);
            self.sc_pace_sent = true;
            self.push_log("Pace car key pressed – the pace car leaves the pit lane.".into());
        } else if !out && (self.sc_pace_sent || on_track) {
            self.send(Command::Esc);
            self.sc_pace_sent = false;
            self.push_log("Pace car key pressed – the pace car goes back into the pit lane.".into());
        }
    }

    /// Change the speed behind the safety car (sent right away while it is out).
    pub(crate) fn set_sc_speed(&mut self, v: u8) {
        self.sc_speed = v.min(15);
        if self.screenshot.is_none() {
            save(self.sc_speed, self.sc_pace);
        }
        if self.safety_car {
            self.send_all_tunes();
        }
    }

    /// The safety car part of the Session page (inside the track control card).
    pub(crate) fn safety_car_ui(&mut self, ui: &mut egui::Ui, w: f32) {
        let out = self.safety_car;
        let (label, fill, ink) = if out {
            ("🏁 Safety car in – race on", Color32::from_rgb(40, 120, 60), Color32::WHITE)
        } else {
            ("⚠ Safety car out", Color32::from_rgb(230, 170, 0), Color32::BLACK)
        };
        let b = egui::Button::new(RichText::new(tr(label)).size(16.0).strong().color(ink)).fill(fill).min_size(Vec2::new(w, 36.0));
        if ui
            .add(b)
            .on_hover_text(tr("Every car drives with the same engine power until the safety car comes in"))
            .clicked()
        {
            self.set_safety_car(!out);
        }
        ui.horizontal(|ui| {
            ui.label(tr("Power for everyone"));
            let mut v = self.sc_speed as u32;
            ui.spacing_mut().slider_width = (w - 190.0).max(60.0);
            if ui.add(egui::Slider::new(&mut v, 0..=15)).on_hover_text(tr("0 = stop, 15 = full power")).changed() {
                self.set_sc_speed(v as u8);
            }
        });
        let hint = if out {
            tr(format!("SAFETY CAR OUT – all cars at power {} of 15.", self.sc_speed))
        } else {
            tr("When the safety car is out, every car gets the same engine power – tuning, tyres and rain don't count.")
        };
        ui.label(RichText::new(hint).size(12.0).color(if out { ACCENT } else { DIM }));
        ui.add_space(4.0);
        if ui
            .checkbox(&mut self.sc_pace, tr("Pace car of the track drives out too"))
            .on_hover_text(tr("Presses the \"Pace car / ESC\" key of the Control Unit: the pace car leaves the pit lane, and goes back in when the safety car comes in"))
            .changed()
            && self.screenshot.is_none()
        {
            save(self.sc_speed, self.sc_pace);
        }
        if self.sc_pace {
            let online = matches!(self.conn, Conn::Online(_));
            let state = if self.race.pace_car_out(Instant::now()) {
                tr("The pace car is on the track.")
            } else if !online {
                tr("Only with the real track (not in the demo). The pace car must be set up on the Control Unit and stand in the pit lane.")
            } else {
                tr("The pace car must be set up on the Control Unit and stand in the pit lane.")
            };
            ui.label(RichText::new(state).size(12.0).color(DIM));
        }
    }
}
