//! Championship page: set up rounds (qualifying minutes, race laps) and the
//! points, then drive each round: qualifying → race → next round.

use super::*;
use crate::championship::{QualiLine, RaceLine, RoundCfg, RoundRecord};
use std::time::Duration;

/// What the championship is doing right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Off,
    Quali,
    Race,
}

fn mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

impl App {
    // ------------------------------------------------------------ logic

    fn champ_save(&self) {
        if self.screenshot.is_none() {
            self.champ.save();
        }
    }

    fn round_label(&self) -> String {
        let k = self.champ.current;
        format!("Round {}/{}", k + 1, self.champ.rounds.len())
    }

    /// Title for the session screen while a championship session runs.
    pub(crate) fn champ_title(&self, order: &[usize]) -> Option<String> {
        let cfg = self.champ.rounds.get(self.champ.current)?;
        match self.champ_phase {
            Phase::Off => None,
            Phase::Quali => {
                let tail = if self.race.flag {
                    "CHEQUERED FLAG".to_string()
                } else {
                    let left = self.quali_end.map(|e| e.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0);
                    mmss(left)
                };
                Some(format!("{}  ·  QUALIFYING  ·  {}", self.round_label().to_uppercase(), tail))
            }
            Phase::Race => {
                let lead = order.first().map(|&i| self.race.cars[i].lap_count()).unwrap_or(0);
                if self.race.is_over() {
                    return Some(format!("{}  ·  RACE  ·  FINISHED", self.round_label().to_uppercase()));
                }
                if self.race.flag {
                    return Some(format!("{}  ·  RACE  ·  LAST LAP", self.round_label().to_uppercase()));
                }
                Some(format!("{}  ·  RACE  ·  LAP {} / {}", self.round_label().to_uppercase(), lead.min(cfg.race_laps as usize), cfg.race_laps))
            }
        }
    }

    fn champ_event(&mut self, msg: String) {
        self.race_log.push(msg.clone());
        self.push_log(msg);
    }

    fn start_quali(&mut self) {
        let k = self.champ.current;
        let Some(cfg) = self.champ.rounds.get(k).cloned() else { return };
        self.start_session(Mode::Training);
        self.quali_end = Some(Instant::now() + Duration::from_secs(cfg.quali_minutes as u64 * 60));
        self.champ_phase = Phase::Quali;
        self.champ_event(format!("{} {} – qualifying started ({} min)", self.round_label(), cfg.name, cfg.quali_minutes));
    }

    fn finish_quali(&mut self) {
        let k = self.champ.current;
        let order = self.race.standings();
        let lines: Vec<QualiLine> = order
            .iter()
            .filter(|&&i| !self.race.cars[i].dsq)
            .map(|&i| QualiLine {
                car: i,
                driver: self.race.cars[i].name.clone(),
                car_name: self.car_name(i).unwrap_or_default(),
                best: self.race.cars[i].best,
            })
            .collect();
        let pole = lines.iter().find(|l| l.best.is_some()).map(|l| l.driver.clone());
        if let Some(rec) = self.champ.records.get_mut(k) {
            rec.quali = lines;
            rec.pole = pole.clone();
        }
        self.champ_phase = Phase::Off;
        self.quali_end = None;
        self.race.flag = true;
        self.champ_save();
        match pole {
            Some(p) => self.champ_event(format!("Pole position: {p}!")),
            None => self.champ_event("Qualifying finished – nobody set a time.".into()),
        }
    }

    fn start_race(&mut self) {
        let k = self.champ.current;
        let Some(cfg) = self.champ.rounds.get(k).cloned() else { return };
        self.start_session(Mode::Race { laps: cfg.race_laps });
        self.race_laps = cfg.race_laps;
        // Starting grid from the qualifying.
        if let Some(rec) = self.champ.records.get(k) {
            self.race.grid = rec.quali.iter().map(|l| l.car).collect();
            for &i in &self.race.grid {
                self.race.cars[i].active = true;
            }
        }
        self.champ_phase = Phase::Race;
        self.champ_event(format!("{} {} – race started ({} laps)", self.round_label(), cfg.name, cfg.race_laps));
    }

    fn finish_race(&mut self) {
        let k = self.champ.current;
        // No more laps count from now on.
        self.race.end_race();
        let order = self.race.standings();
        let leader = order.first().copied();
        let mut place = 0;
        let mut lines = Vec::new();
        for &i in &order {
            let c = &self.race.cars[i];
            if c.crossings.is_empty() && !self.race.grid.contains(&i) {
                continue; // never on track
            }
            let points = if c.dsq {
                0
            } else {
                let p = self.champ.points_for(place);
                place += 1;
                p
            };
            lines.push(RaceLine {
                car: i,
                driver: c.name.clone(),
                car_name: self.car_name(i).unwrap_or_default(),
                laps: c.lap_count() as u32,
                gap: leader.map(|l| self.race.gap(l, i)).unwrap_or_default(),
                best: c.best,
                dsq: c.dsq,
                points,
            });
        }
        let fastest = self.race.best_overall.map(|(i, _)| self.race.cars[i].name.clone());
        let winner = lines.first().map(|l| l.driver.clone());
        if let Some(rec) = self.champ.records.get_mut(k) {
            rec.race = lines;
            rec.fastest = fastest;
        }
        self.champ_phase = Phase::Off;
        self.champ_save();
        if let Some(w) = winner {
            self.champ_event(format!("{} wins {}!", w, self.champ.rounds[k].name));
        }
    }

    fn next_round(&mut self) {
        if self.champ.current + 1 < self.champ.rounds.len() {
            self.champ.current += 1;
            self.champ_save();
        }
    }

    /// Called every frame: qualifying clock, automatic end of sessions.
    pub(crate) fn champ_tick(&mut self) {
        match self.champ_phase {
            Phase::Quali => {
                if !self.race.flag && self.quali_end.is_some_and(|e| Instant::now() >= e) {
                    self.race.flag = true;
                    self.champ_event("Chequered flag – finish your lap!".into());
                }
                if self.race.flag && self.race.all_finished() {
                    self.finish_quali();
                }
            }
            Phase::Race => {
                // Over when every car has driven the full distance.
                if self.race.is_over() {
                    self.finish_race();
                }
            }
            Phase::Off => {}
        }
    }

    /// Test aid for the screenshot: round 1 driven, round 2 race running.
    pub(crate) fn sample_championship(&mut self) {
        self.champ = championship::Championship::default();
        let order = self.race.standings();
        let rec = |app: &App, rev: bool| {
            let mut o = order.clone();
            if rev {
                o.reverse();
            }
            let quali: Vec<QualiLine> = o
                .iter()
                .map(|&i| QualiLine { car: i, driver: app.race.cars[i].name.clone(), car_name: app.car_name(i).unwrap_or_default(), best: app.race.cars[i].best })
                .collect();
            let race: Vec<RaceLine> = o
                .iter()
                .enumerate()
                .map(|(p, &i)| RaceLine {
                    car: i,
                    driver: app.race.cars[i].name.clone(),
                    car_name: app.car_name(i).unwrap_or_default(),
                    laps: 15,
                    gap: String::new(),
                    best: app.race.cars[i].best,
                    dsq: false,
                    points: app.champ.points_for(p),
                })
                .collect();
            RoundRecord { pole: quali.first().map(|l| l.driver.clone()), fastest: race.get(1).map(|l| l.driver.clone()), quali, race }
        };
        let r0 = rec(self, true);
        let mut r1 = rec(self, false);
        r1.race.clear();
        r1.fastest = None;
        self.champ.records[0] = r0;
        self.champ.records[1] = r1;
        self.champ.current = 1;
        self.champ_phase = Phase::Race;
        self.race.mode = Mode::Race { laps: self.champ.rounds[1].race_laps };
    }

    // ------------------------------------------------------------ page

    pub(crate) fn champ_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            page_icon(ui, Page::Championship);
            let r = ui.add(egui::TextEdit::singleline(&mut self.champ.name).font(FontId::proportional(22.0)).desired_width(320.0));
            if r.lost_focus() {
                self.champ_save();
            }
            ui.add_space(10.0);
            let done = self.champ.records.iter().filter(|r| r.race_done()).count();
            ui.label(RichText::new(tr(format!("{} of {} rounds driven", done, self.champ.rounds.len()))).color(DIM));
        });
        ui.add_space(8.0);
        let total = ui.available_width();
        let left_w = (total * 0.5).floor();
        let right_w = total - left_w - 18.0 - ui.spacing().item_spacing.x * 2.0;
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(left_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("champ-left").auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(left_w - 14.0);
                    self.now_card(ui, left_w - 14.0);
                    ui.add_space(10.0);
                    self.table_card(ui, left_w - 14.0);
                });
            });
            ui.add_space(18.0);
            ui.allocate_ui_with_layout(Vec2::new(right_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("champ-right").auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(right_w - 14.0);
                    self.rounds_card(ui, right_w - 14.0);
                    ui.add_space(10.0);
                    self.points_card(ui, right_w - 14.0);
                });
            });
        });
    }

    fn card_frame() -> egui::Frame {
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14))
    }

    /// The round being driven now: qualifying → race → next round.
    fn now_card(&mut self, ui: &mut egui::Ui, w: f32) {
        let k = self.champ.current;
        let Some(cfg) = self.champ.rounds.get(k).cloned() else {
            Self::card_frame().show(ui, |ui| {
                ui.set_width(w - 28.0);
                ui.label(RichText::new(tr("Add a round on the right to start.")).color(DIM));
            });
            return;
        };
        let rec = self.champ.records.get(k).cloned().unwrap_or_default();
        let mut action: Option<&str> = None;
        Self::card_frame().show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.horizontal(|ui| {
                card_head(ui, &format!("NOW  ·  {}", self.round_label().to_uppercase()));
                ui.label(RichText::new(tr(&cfg.name)).size(18.0).strong());
            });
            ui.add_space(8.0);

            // ---- step 1: qualifying
            let step = |ui: &mut egui::Ui, n: &str, title: String, state: (&str, Color32)| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 13.0, state.1);
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, tr(n), FontId::proportional(14.0), Color32::BLACK);
                    ui.label(RichText::new(tr(title)).size(16.0).strong());
                    ui.label(RichText::new(tr(state.0)).color(state.1));
                });
            };
            let has_quali = cfg.quali_minutes > 0;
            if has_quali {
                let state = match (self.champ_phase, rec.quali_done()) {
                    (Phase::Quali, _) => ("running", ACCENT),
                    (_, true) => ("✔ done", GOOD),
                    _ => ("not started", DIM),
                };
                step(ui, "1", format!("Qualifying  ·  {} min", cfg.quali_minutes), state);
                ui.indent("q", |ui| {
                    if self.champ_phase == Phase::Quali {
                        let left = self.quali_end.map(|e| e.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0);
                        if self.race.flag {
                            ui.label(RichText::new(tr("🏁 Chequered flag – every car finishes its lap")).size(15.0).color(ACCENT));
                        } else {
                            ui.label(RichText::new(tr(format!("{} left", mmss(left)))).size(26.0).strong().monospace());
                        }
                        ui.horizontal(|ui| {
                            if !self.race.flag && ui.button(tr("Show the chequered flag now")).clicked() {
                                action = Some("flag");
                            }
                            if ui.button(tr("Finish qualifying and save")).clicked() {
                                action = Some("finish_q");
                            }
                        });
                    } else if rec.quali_done() {
                        let pole = rec.pole.clone().unwrap_or_else(|| "–".into());
                        ui.label(RichText::new(tr(format!("Pole position: {pole}"))).color(PURPLE));
                        let grid: Vec<String> = rec.quali.iter().enumerate().map(|(p, l)| format!("{}. {}", p + 1, l.driver)).collect();
                        ui.label(RichText::new(tr(format!("Grid: {}", grid.join("   ")))).size(12.5).color(DIM));
                    } else if self.champ_phase == Phase::Off && !rec.race_done()
                        && ui.add(egui::Button::new(RichText::new(tr("▶ Start qualifying")).size(15.0)).min_size(Vec2::new(200.0, 32.0))).clicked()
                    {
                        action = Some("start_q");
                    }
                });
                ui.add_space(6.0);
            }

            // ---- step 2: race
            let state = match (self.champ_phase, rec.race_done()) {
                (Phase::Race, _) => ("running", ACCENT),
                (_, true) => ("✔ done", GOOD),
                _ => ("not started", DIM),
            };
            step(ui, if has_quali { "2" } else { "1" }, format!("Race  ·  {} laps", cfg.race_laps), state);
            ui.indent("r", |ui| {
                if self.champ_phase == Phase::Race {
                    let lead = self.race.standings().first().map(|&i| self.race.cars[i].lap_count()).unwrap_or(0);
                    ui.label(RichText::new(tr(format!("Lap {} / {}", lead.min(cfg.race_laps as usize), cfg.race_laps))).size(26.0).strong().monospace());
                    let home = self.race.finish_order.len();
                    let racing = self.race.standings().len();
                    if home > 0 {
                        let names: Vec<String> =
                            self.race.finish_order.iter().enumerate().map(|(p, &i)| format!("{}. {}", p + 1, self.race.cars[i].name)).collect();
                        ui.label(RichText::new(tr(format!("🏁 {home} of {racing} cars home: {}", names.join("   ")))).color(ACCENT));
                    }
                    ui.label(
                        RichText::new(tr("The race ends by itself: the first has all laps, the others finish their lap – or end it here (e.g. after a crash)."))
                            .size(12.0)
                            .color(DIM),
                    );
                    let b = egui::Button::new(RichText::new(tr("🏁 End race now and save result")).size(15.0)).fill(Color32::from_rgb(120, 40, 40));
                    if ui.add(b).on_hover_text(tr("Cars still on track are ranked by laps driven")).clicked() {
                        action = Some("finish_r");
                    }
                } else if rec.race_done() {
                    for l in rec.race.iter().take(6) {
                        let pts = self.champ.round_points(k, &l.driver).unwrap_or(0);
                        let txt = if l.dsq { format!("DSQ  {}", l.driver) } else { format!("{}  ·  {}  ·  {} pts", l.driver, l.gap, pts) };
                        ui.label(RichText::new(tr(txt)).size(13.5));
                    }
                } else if self.champ_phase == Phase::Off {
                    let ready = !has_quali || rec.quali_done();
                    let b = egui::Button::new(RichText::new(tr("▶ Start race")).size(15.0)).min_size(Vec2::new(200.0, 32.0));
                    if ui.add_enabled(ready, b).on_disabled_hover_text(tr("Drive the qualifying first")).clicked() {
                        action = Some("start_r");
                    }
                    if has_quali && !rec.quali_done() {
                        ui.label(RichText::new(tr("First drive the qualifying.")).size(12.5).color(DIM));
                    }
                }
            });

            // ---- next round
            if rec.race_done() && self.champ_phase == Phase::Off {
                ui.add_space(8.0);
                if k + 1 < self.champ.rounds.len() {
                    let next = self.champ.rounds[k + 1].name.clone();
                    if ui.add(egui::Button::new(RichText::new(tr(format!("Next: {next}  →"))).size(15.0)).min_size(Vec2::new(200.0, 32.0))).clicked() {
                        action = Some("next");
                    }
                } else if self.champ.finished() {
                    let champ = self.champ.table().first().map(|l| l.driver.clone()).unwrap_or_default();
                    ui.label(RichText::new(tr(format!("🏆 Championship finished – {champ} is the champion!"))).size(18.0).strong().color(ACCENT));
                }
            }
            if self.demo.is_none() && !matches!(self.conn, Conn::Online(_)) {
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Not connected – connect to the track (top right) or start the demo.")).size(12.5).color(ACCENT));
            }
        });
        match action {
            Some("start_q") => self.start_quali(),
            Some("flag") => {
                self.race.flag = true;
                self.champ_event("Chequered flag – finish your lap!".into());
            }
            Some("finish_q") => self.finish_quali(),
            Some("start_r") => self.start_race(),
            Some("finish_r") => self.finish_race(),
            Some("next") => self.next_round(),
            _ => {}
        }
    }

    /// Colour of the car a driver is using now (by name), for the table.
    fn driver_color(&self, name: &str) -> Color32 {
        (0..CARS).find(|&i| self.race.cars[i].name == name).map(|i| self.color_of(i)).unwrap_or(Color32::GRAY)
    }

    fn table_card(&mut self, ui: &mut egui::Ui, w: f32) {
        let table = self.champ.table();
        Self::card_frame().show(ui, |ui| {
            ui.set_width(w - 28.0);
            card_head(ui, "CHAMPIONSHIP STANDINGS");
            ui.add_space(6.0);
            if table.is_empty() {
                ui.label(RichText::new(tr("No results yet – drive the first round.")).color(DIM));
                return;
            }
            let n = self.champ.rounds.len();
            egui::Grid::new("champ-table").striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new(tr("POS")).size(11.5).color(DIM));
                ui.label(RichText::new(tr("DRIVER")).size(11.5).color(DIM));
                for k in 0..n {
                    ui.label(RichText::new(tr(format!("R{}", k + 1))).size(11.5).color(DIM));
                }
                ui.label(RichText::new(tr("WINS")).size(11.5).color(DIM));
                ui.label(RichText::new(tr("POLES")).size(11.5).color(DIM));
                ui.label(RichText::new(tr("POINTS")).size(11.5).color(DIM));
                ui.end_row();
                for (p, l) in table.iter().enumerate() {
                    let pos_col = match p {
                        0 => ACCENT,
                        _ => TEXT,
                    };
                    ui.label(RichText::new(tr(format!("{}", p + 1))).size(16.0).strong().color(pos_col));
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(r, CornerRadius::same(2), self.driver_color(&l.driver));
                        ui.label(RichText::new(tr(&l.driver)).size(15.0));
                    });
                    for v in &l.per_round {
                        match v {
                            Some(x) => ui.label(RichText::new(tr(x.to_string())).monospace()),
                            None => ui.label(RichText::new(tr("–")).color(DIM)),
                        };
                    }
                    ui.label(RichText::new(tr(l.wins.to_string())).monospace().color(DIM));
                    ui.label(RichText::new(tr(l.poles.to_string())).monospace().color(DIM));
                    ui.label(RichText::new(tr(l.total.to_string())).size(17.0).strong().monospace());
                    ui.end_row();
                }
            });
        });
    }

    fn rounds_card(&mut self, ui: &mut egui::Ui, w: f32) {
        let mut changed = false;
        let mut remove = None;
        let running = self.champ_phase != Phase::Off;
        Self::card_frame().show(ui, |ui| {
            ui.set_width(w - 28.0);
            card_head(ui, "ROUNDS");
            ui.label(RichText::new(tr("Each round: a qualifying (minutes, 0 = none) and a race (laps).")).size(12.0).color(DIM));
            ui.add_space(4.0);
            let current = self.champ.current;
            egui::Grid::new("champ-rounds").spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tr(""));
                ui.label(RichText::new(tr("NAME")).size(11.5).color(DIM));
                ui.label(RichText::new(tr("QUALIFYING")).size(11.5).color(DIM));
                ui.label(RichText::new(tr("RACE")).size(11.5).color(DIM));
                ui.label(tr(""));
                ui.end_row();
                let n = self.champ.rounds.len();
                for k in 0..n {
                    let done = self.champ.records.get(k).is_some_and(|r| r.race_done());
                    let mark = if done {
                        RichText::new(tr("✔")).color(GOOD)
                    } else if k == current {
                        RichText::new(tr("▶")).color(ACCENT)
                    } else {
                        RichText::new(tr(format!("{}", k + 1))).color(DIM)
                    };
                    ui.label(mark);
                    let r = &mut self.champ.rounds[k];
                    changed |= ui.add_sized([w * 0.34, 22.0], egui::TextEdit::singleline(&mut r.name)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut r.quali_minutes).range(0..=60).suffix(tr(" min"))).changed();
                    changed |= ui.add(egui::DragValue::new(&mut r.race_laps).range(1..=500).suffix(tr(" laps"))).changed();
                    if ui.add_enabled(!running && n > 1, egui::Button::new(tr("Remove")).small()).clicked() {
                        remove = Some(k);
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(tr("+ Add round")).clicked() {
                    let n = self.champ.rounds.len() + 1;
                    let last = self.champ.rounds.last().cloned();
                    self.champ.rounds.push(RoundCfg {
                        name: format!("Round {n}"),
                        quali_minutes: last.as_ref().map(|l| l.quali_minutes).unwrap_or(3),
                        race_laps: last.as_ref().map(|l| l.race_laps).unwrap_or(20),
                    });
                    changed = true;
                }
                if ui
                    .add_enabled(!running, egui::Button::new(tr("Start over (clear all results)")))
                    .on_hover_text(tr("Keeps the rounds and points, removes all results"))
                    .clicked()
                {
                    self.champ.restart();
                    changed = true;
                }
            });
        });
        if let Some(k) = remove {
            self.champ.rounds.remove(k);
            if k < self.champ.records.len() {
                self.champ.records.remove(k);
            }
            changed = true;
        }
        if changed {
            self.champ.fix();
            self.champ_save();
        }
    }

    fn points_card(&mut self, ui: &mut egui::Ui, w: f32) {
        let mut changed = false;
        Self::card_frame().show(ui, |ui| {
            ui.set_width(w - 28.0);
            card_head(ui, "POINTS");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (p, v) in self.champ.points.iter_mut().enumerate() {
                    ui.label(RichText::new(tr(format!("{}.", p + 1))).color(DIM));
                    changed |= ui.add(egui::DragValue::new(v).range(0..=100)).changed();
                    ui.add_space(6.0);
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Pole position bonus"));
                changed |= ui.add(egui::DragValue::new(&mut self.champ.pole_bonus).range(0..=10)).changed();
                ui.add_space(14.0);
                ui.label(tr("Fastest lap bonus"));
                changed |= ui.add(egui::DragValue::new(&mut self.champ.fastest_bonus).range(0..=10)).changed();
            });
            ui.label(RichText::new(tr("Disqualified drivers get no points.")).size(12.0).color(DIM));
        });
        if changed {
            self.champ_save();
        }
    }
}
