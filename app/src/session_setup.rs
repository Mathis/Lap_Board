//! "New session" assistant: set up everything for the next race step by step
//! (type, track, drivers and cars, weather and tyres), check the summary and
//! start it with a confirmation. Nothing changes until "Start" is pressed.

use super::*;
use crate::quali::QualiKind;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Training,
    Race,
    Timed,
    Endurance,
    Knockout,
    Pursuit,
}

/// Everything prepared for the next session.
#[derive(Clone, Debug)]
pub(crate) struct Draft {
    pub step: usize,
    pub kind: Kind,
    pub laps: u32,
    pub mins: u32,
    pub endur_mins: u32,
    pub stops: u32,
    pub every: u32,
    /// Pursuit race: most laps (0 = no limit) and which controllers start at the line / opposite.
    pub pursuit_laps: u32,
    pub pursuit: [usize; 2],
    /// Qualifying before the race.
    pub quali: QualiKind,
    pub quali_mins: u32,
    pub quali_laps: u32,
    pub title: String,
    pub track: Option<u64>,
    /// Driver and car on controllers 1..=6.
    pub slots: [(Option<usize>, Option<usize>); 6],
    pub weather: bool,
    pub rain_now: bool,
    pub tyres: bool,
    pub wear_pct: u32,
    pub change_in_pits: bool,
    pub confirm: bool,
}

const STEPS: [&str; 6] = ["Race type", "Qualifying", "Track", "Drivers & cars", "Weather & tyres", "Start"];

impl App {
    /// Open the assistant, filled in with how things are set up now.
    pub(crate) fn open_setup(&mut self) {
        let kind = match self.race.mode {
            Mode::Training => Kind::Training,
            Mode::Race { .. } => Kind::Race,
            Mode::Timed { .. } => Kind::Timed,
            Mode::Endurance { .. } => Kind::Endurance,
            Mode::Knockout { .. } => Kind::Knockout,
            Mode::Pursuit { .. } => Kind::Pursuit,
        };
        self.setup = Some(Draft {
            step: 0,
            kind,
            laps: self.race_laps,
            mins: self.race_mins,
            endur_mins: self.endur_mins,
            stops: self.endur_stops,
            every: self.ko_every,
            pursuit_laps: self.pursuit_laps,
            pursuit: self.race.pursuit,
            quali: QualiKind::None,
            quali_mins: 5,
            quali_laps: 3,
            title: self.layout.title.clone(),
            track: self.tracks.active,
            slots: std::array::from_fn(|i| (self.garage.slot_driver[i], self.garage.slot_car[i])),
            weather: self.weather_set.enabled,
            rain_now: false,
            tyres: self.race.tyres.enabled,
            wear_pct: (self.race.tyres.wear * 100.0).round() as u32,
            change_in_pits: self.race.tyres.change_in_pits,
            confirm: false,
        });
    }

    fn draft_mode(d: &Draft) -> Mode {
        match d.kind {
            Kind::Training => Mode::Training,
            Kind::Race => Mode::Race { laps: d.laps },
            Kind::Timed => Mode::Timed { mins: d.mins },
            Kind::Endurance => Mode::Endurance { mins: d.endur_mins, stops: d.stops },
            Kind::Knockout => Mode::Knockout { every: d.every },
            Kind::Pursuit => Mode::Pursuit { laps: d.pursuit_laps },
        }
    }

    /// Carry out the prepared session: apply every setting and start with a clean board.
    pub(crate) fn start_prepared(&mut self, d: Draft) {
        self.race_laps = d.laps;
        self.race_mins = d.mins;
        self.endur_mins = d.endur_mins;
        self.endur_stops = d.stops;
        self.ko_every = d.every;
        self.pursuit_laps = d.pursuit_laps;
        self.race.pursuit = d.pursuit;
        // track and event name
        self.tracks.active = d.track.filter(|&id| self.tracks.get(id).is_some());
        self.tracks_changed();
        if self.layout.title != d.title {
            self.layout.title = d.title.trim().to_string();
            if self.screenshot.is_none() {
                self.layout.save();
            }
        }
        // drivers and cars on the controllers
        for (i, (dr, car)) in d.slots.iter().enumerate() {
            self.garage.slot_driver[i] = dr.filter(|&k| k < self.garage.drivers.len());
            self.garage.slot_car[i] = car.filter(|&k| k < self.garage.cars.len());
        }
        // weather and tyres
        self.weather_set.enabled = d.weather;
        self.race.tyres.enabled = d.tyres;
        self.race.tyres.wear = d.wear_pct.min(300) as f32 / 100.0;
        self.race.tyres.change_in_pits = d.change_in_pits;
        if self.screenshot.is_none() {
            self.weather_set.save();
            self.race.tyres.save();
        }
        if d.rain_now != self.weather.raining {
            self.set_rain(d.rain_now);
        }
        // the new session: the old one goes to the statistics, the board starts empty
        let mode = Self::draft_mode(&d);
        let quali = if mode.is_race() { d.quali } else { QualiKind::None };
        if quali == QualiKind::None {
            self.start_session(mode);
        } else {
            // first the qualifying; the race waits for it
            self.start_quali_run(mode, quali, d.quali_mins, d.quali_laps);
        }
        self.garage_changed();
        self.send_all_tunes();
        let msg = if quali == QualiKind::None { format!("New session: {}", mode.label()) } else { format!("New session: {} – qualifying first", mode.label()) };
        self.race_log.push(msg.clone());
        self.push_log(msg);
    }

    /// The assistant window (if open).
    pub(crate) fn setup_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.setup.take() else { return };
        let mut open = true;
        let mut start = false;
        let mut cancel = false;
        egui::Window::new(tr("🏁 Set up a new session"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([760.0, 480.0])
            .show(ctx, |ui| {
                ui.set_width(760.0);
                // ---- the steps
                ui.horizontal(|ui| {
                    for (k, name) in STEPS.iter().enumerate() {
                        let on = d.step == k;
                        let done = d.step > k;
                        let col = if on { ACCENT } else if done { GOOD } else { Color32::from_rgb(52, 58, 74) };
                        let label = RichText::new(format!("{}  {}", if done { "✔".to_string() } else { (k + 1).to_string() }, tr(name)))
                            .size(13.5)
                            .color(if on { Color32::BLACK } else { TEXT });
                        if ui.add(egui::Button::new(label).fill(col)).clicked() {
                            d.step = k;
                            d.confirm = false;
                        }
                    }
                });
                ui.separator();
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt("setup-body").max_height(360.0).auto_shrink([false, false]).show(ui, |ui| match d.step {
                    0 => self.setup_type(ui, &mut d),
                    1 => self.setup_quali(ui, &mut d),
                    2 => self.setup_track(ui, &mut d),
                    3 => self.setup_drivers(ui, &mut d),
                    4 => self.setup_conditions(ui, &mut d),
                    _ => self.setup_summary(ui, &d),
                });
                ui.separator();
                // ---- the confirmation question
                if d.confirm && d.step + 1 >= STEPS.len() {
                    let laps: usize = self.race.cars.iter().map(|c| c.laps.len()).sum();
                    let warn = if laps > 0 {
                        tr(format!("The current session ({laps} laps) is saved to the statistics and the board is cleared."))
                    } else {
                        tr("The board is cleared and the new session begins.")
                    };
                    egui::Frame::new().fill(Color32::from_rgb(60, 50, 20)).corner_radius(6.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(tr("Really start the new session now?")).size(15.0).strong().color(ACCENT));
                        ui.label(RichText::new(warn).size(12.5).color(TEXT));
                    });
                    ui.add_space(4.0);
                }
                // ---- back / next / start
                ui.horizontal(|ui| {
                    if ui.button(tr("Discard")).on_hover_text(tr("Close without changing anything")).clicked() {
                        cancel = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if d.step + 1 < STEPS.len() {
                            if ui.add(egui::Button::new(RichText::new(tr("Next ▶")).strong().color(Color32::WHITE)).fill(Color32::from_rgb(40, 90, 160))).clicked() {
                                d.step += 1;
                            }
                        } else if d.confirm {
                            if ui.add(egui::Button::new(RichText::new(tr("✔ Yes, start now")).size(15.0).strong().color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 70))).clicked() {
                                start = true;
                            }
                            if ui.button(RichText::new(tr("✖ Not yet")).size(15.0)).clicked() {
                                d.confirm = false;
                            }
                        } else if ui.add(egui::Button::new(RichText::new(tr("▶ Start session")).size(16.0).strong().color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 70))).clicked() {
                            d.confirm = true;
                        }
                        if d.step > 0 && ui.button(tr("◀ Back")).clicked() {
                            d.step -= 1;
                            d.confirm = false;
                        }
                    });
                });
            });
        if start {
            self.start_prepared(d);
        } else if open && !cancel {
            self.setup = Some(d);
        }
    }

    fn setup_type(&mut self, ui: &mut egui::Ui, d: &mut Draft) {
        card_head(ui, "SESSION TYPE");
        ui.horizontal_wrapped(|ui| {
            for (k, name, tip) in [
                (Kind::Training, "Training", "Free driving, ordered by the fastest lap"),
                (Kind::Race, "Race", "A fixed number of laps"),
                (Kind::Timed, "Timed", "As many laps as possible in a set time"),
                (Kind::Endurance, "Endurance", "A long timed race with compulsory pit stops"),
                (Kind::Knockout, "Knockout", "The last car is out every few laps"),
                (Kind::Pursuit, "Pursuit", "Two cars start on opposite sides of the track and try to catch each other"),
            ] {
                ui.selectable_value(&mut d.kind, k, RichText::new(tr(name)).size(16.0)).on_hover_text(tr(tip));
            }
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| match d.kind {
            Kind::Training => {
                ui.label(RichText::new(tr("Order by fastest lap. No finish.")).color(DIM));
            }
            Kind::Race => {
                ui.label(tr("Race length"));
                ui.add(egui::DragValue::new(&mut d.laps).range(1..=999).suffix(tr(" laps")));
            }
            Kind::Timed => {
                ui.label(tr("Race time"));
                ui.add(egui::DragValue::new(&mut d.mins).range(1..=180).suffix(tr(" min")));
            }
            Kind::Endurance => {
                ui.label(tr("Time"));
                ui.add(egui::DragValue::new(&mut d.endur_mins).range(5..=600).suffix(tr(" min")));
                ui.label(tr("Pit stops"));
                ui.add(egui::DragValue::new(&mut d.stops).range(0..=20));
            }
            Kind::Knockout => {
                ui.label(tr("Last car out every"));
                ui.add(egui::DragValue::new(&mut d.every).range(1..=50).suffix(tr(" laps")));
            }
            Kind::Pursuit => {
                ui.label(tr("Most laps"));
                ui.add(egui::DragValue::new(&mut d.pursuit_laps).range(0..=999).suffix(tr(" laps"))).on_hover_text(tr("0 = until one car catches the other"));
            }
        });
        if d.kind == Kind::Pursuit {
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(tr("The first car starts at the start/finish line, the second on the opposite side. Whoever gains half a lap has caught the other and wins.")).size(12.0).color(DIM)).wrap());
            let mut pair = d.pursuit;
            if self.pursuit_pickers(ui, &mut pair) {
                d.pursuit = pair;
            }
        }
        ui.add_space(14.0);
        card_head(ui, "TITLE");
        ui.label(RichText::new(tr("Your own name for the event, e.g. \"Friday Night Cup\". Empty = RACE / FREE TRAINING.")).size(12.0).color(DIM));
        ui.add(egui::TextEdit::singleline(&mut d.title).hint_text(tr("RACE")).char_limit(40).desired_width(400.0));
    }

    /// How the qualifying is driven (only before a race).
    fn setup_quali(&mut self, ui: &mut egui::Ui, d: &mut Draft) {
        card_head(ui, "QUALIFYING");
        if d.kind == Kind::Training {
            ui.label(RichText::new(tr("Free training has no qualifying – it is one itself.")).color(DIM));
            return;
        }
        ui.label(RichText::new(tr("How do you want to drive the qualifying? Its result is the starting grid of the race.")).color(DIM));
        ui.add_space(8.0);
        for k in [QualiKind::None, QualiKind::Timed, QualiKind::Laps] {
            let on = d.quali == k;
            let fill = if on { Color32::from_rgb(44, 50, 66) } else { Color32::from_rgb(30, 34, 44) };
            let edge = if on { Stroke::new(2.0_f32, ACCENT) } else { Stroke::new(1.0_f32, CARD_EDGE) };
            let resp = egui::Frame::new()
                .fill(fill)
                .stroke(edge)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut d.quali, k, RichText::new(tr(k.title())).size(16.0).strong());
                        if on {
                            match k {
                                QualiKind::Timed => {
                                    ui.add_space(12.0);
                                    ui.label(tr("Time"));
                                    ui.add(egui::DragValue::new(&mut d.quali_mins).range(1..=60).suffix(tr(" min")));
                                }
                                QualiKind::Laps => {
                                    ui.add_space(12.0);
                                    ui.label(tr("Laps per car"));
                                    ui.add(egui::DragValue::new(&mut d.quali_laps).range(1..=50).suffix(tr(" laps")));
                                }
                                QualiKind::None => {}
                            }
                        }
                    });
                    ui.add(egui::Label::new(RichText::new(tr(k.hint())).size(12.0).color(DIM)).wrap());
                })
                .response;
            if !on && ui.interact(resp.rect, ui.id().with(("quali-card", k as u8)), Sense::click()).clicked() {
                d.quali = k;
            }
            ui.add_space(6.0);
        }
    }

    fn setup_track(&mut self, ui: &mut egui::Ui, d: &mut Draft) {
        card_head(ui, "TRACK");
        if self.tracks.list.is_empty() {
            ui.label(RichText::new(tr("No tracks yet. You can create them on the Tracks page – or race without one.")).color(DIM));
        }
        ui.selectable_value(&mut d.track, None, RichText::new(tr("No track")).size(15.0));
        for t in &self.tracks.list {
            let label = format!("🏁 {}   ·   {:.1} m   ·   {}", t.name, t.length_m, tr(crate::tracks::DIFFICULTY[t.difficulty.min(3) as usize]));
            ui.selectable_value(&mut d.track, Some(t.id), RichText::new(label).size(15.0).color(Color32::from_rgb(t.color[0], t.color[1], t.color[2])));
        }
        if let Some((ms, who, _, _)) = d.track.and_then(|id| self.history.track_record(id, true)) {
            ui.add_space(8.0);
            ui.label(RichText::new(tr(format!("Track record: {} by {}", fmt_ms(ms), who))).color(PURPLE));
        }
    }

    fn setup_drivers(&mut self, ui: &mut egui::Ui, d: &mut Draft) {
        card_head(ui, "WHO DRIVES WHAT");
        ui.label(RichText::new(tr("Controller number = car number on the track")).size(12.0).color(DIM));
        ui.add_space(4.0);
        let drivers = self.garage.drivers.clone();
        let cars: Vec<String> = self.garage.cars.iter().map(|c| c.name.clone()).collect();
        egui::Grid::new("setup-slots").num_columns(3).spacing([12.0, 8.0]).show(ui, |ui| {
            for i in 0..6 {
                let color = CAR_COLORS[i];
                car_badge(ui, i, 26.0, color);
                let (dr, car) = &mut d.slots[i];
                let shown_d = dr.and_then(|k| drivers.get(k).cloned()).unwrap_or_else(|| tr("– none –"));
                egui::ComboBox::from_id_salt(("setup-d", i)).width(220.0).selected_text(shown_d).show_ui(ui, |ui| {
                    ui.selectable_value(dr, None, tr("– none –"));
                    for (k, n) in drivers.iter().enumerate() {
                        ui.selectable_value(dr, Some(k), n);
                    }
                });
                let shown_c = car.and_then(|k| cars.get(k).cloned()).unwrap_or_else(|| tr("– none –"));
                egui::ComboBox::from_id_salt(("setup-c", i)).width(220.0).selected_text(shown_c).show_ui(ui, |ui| {
                    ui.selectable_value(car, None, tr("– none –"));
                    for (k, n) in cars.iter().enumerate() {
                        ui.selectable_value(car, Some(k), n);
                    }
                });
                ui.end_row();
            }
        });
        // a driver or car twice is most likely a slip
        let mut seen_d = Vec::new();
        let mut seen_c = Vec::new();
        let mut twice = false;
        for (dr, car) in d.slots.iter() {
            if let Some(k) = dr {
                twice |= seen_d.contains(k);
                seen_d.push(*k);
            }
            if let Some(k) = car {
                twice |= seen_c.contains(k);
                seen_c.push(*k);
            }
        }
        if twice {
            ui.add_space(6.0);
            ui.label(RichText::new(tr("⚠ A driver or car is on two controllers.")).color(ACCENT));
        }
    }

    fn setup_conditions(&mut self, ui: &mut egui::Ui, d: &mut Draft) {
        card_head(ui, "WEATHER");
        ui.checkbox(&mut d.weather, tr("Dynamic weather (rain starts at random)"));
        ui.checkbox(&mut d.rain_now, tr("Start in the rain"));
        ui.add_space(12.0);
        card_head(ui, "TYRE WEAR");
        ui.checkbox(&mut d.tyres, tr("Tyres wear out"));
        ui.add_enabled_ui(d.tyres, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Wear speed"));
                ui.add(egui::Slider::new(&mut d.wear_pct, 0..=300).step_by(5.0).suffix(" %"));
            });
            ui.checkbox(&mut d.change_in_pits, tr("New tyres when a car stops in the pit lane"));
        });
    }

    fn setup_summary(&mut self, ui: &mut egui::Ui, d: &Draft) {
        card_head(ui, "SUMMARY");
        let mode = Self::draft_mode(d);
        let track = d.track.and_then(|id| self.tracks.get(id)).map(|t| format!("{} ({:.1} m)", t.name, t.length_m)).unwrap_or_else(|| tr("No track"));
        let yes = |b: bool| if b { tr("on") } else { tr("off") };
        egui::Grid::new("setup-summary").num_columns(2).spacing([20.0, 8.0]).show(ui, |ui| {
            ui.label(RichText::new(tr("Session type")).color(DIM));
            ui.label(RichText::new(tr(mode.label())).size(16.0).strong());
            ui.end_row();
            if let Mode::Pursuit { .. } = mode {
                ui.label(RichText::new(tr("Pursuit")).color(DIM));
                let name = |i: usize| self.garage.driver_of(i).map(|s| s.to_string()).unwrap_or_else(|| tr(format!("Controller {}", i + 1)));
                ui.label(tr(format!("{} at the line  ·  {} opposite", name(d.pursuit[0]), name(d.pursuit[1]))));
                ui.end_row();
            }
            if mode.is_race() {
                ui.label(RichText::new(tr("Qualifying")).color(DIM));
                ui.label(match d.quali {
                    QualiKind::None => tr("No qualifying"),
                    QualiKind::Timed => tr(format!("Timed qualifying · {} min", d.quali_mins)),
                    QualiKind::Laps => tr(format!("Qualifying over laps · {} laps each", d.quali_laps)),
                });
                ui.end_row();
            }
            if !d.title.trim().is_empty() {
                ui.label(RichText::new(tr("Title")).color(DIM));
                ui.label(RichText::new(&d.title).strong());
                ui.end_row();
            }
            ui.label(RichText::new(tr("Track")).color(DIM));
            ui.label(track);
            ui.end_row();
            ui.label(RichText::new(tr("Weather")).color(DIM));
            ui.label(format!("{} {}{}", tr("Dynamic weather"), yes(d.weather), if d.rain_now { format!("  ·  {}", tr("☔ Raining")) } else { String::new() }));
            ui.end_row();
            ui.label(RichText::new(tr("Tyres")).color(DIM));
            ui.label(if d.tyres { tr(format!("Tyres wear out · {} %", d.wear_pct)) } else { tr("Tyres don't wear") });
            ui.end_row();
        });
        ui.add_space(8.0);
        card_head(ui, "WHO DRIVES WHAT");
        for (i, (dr, car)) in d.slots.iter().enumerate() {
            let name = dr.and_then(|k| self.garage.drivers.get(k).cloned());
            let car = car.and_then(|k| self.garage.cars.get(k).map(|c| c.name.clone()));
            if name.is_none() && car.is_none() {
                continue;
            }
            ui.horizontal(|ui| {
                car_badge(ui, i, 22.0, CAR_COLORS[i]);
                ui.label(RichText::new(name.unwrap_or_else(|| tr("– no driver –"))).strong());
                ui.label(RichText::new(car.unwrap_or_else(|| tr("– no car –"))).color(DIM));
            });
        }
        ui.add_space(10.0);
        ui.label(RichText::new(tr("Press \"Start session\" when everything is ready. Until then nothing changes.")).color(ACCENT));
    }
}
