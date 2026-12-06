//! Qualifying before a race, chosen in the new-session assistant: none, a
//! timed qualifying (fastest lap in a few minutes) or a set number of laps for
//! every car. When it is over the result becomes the starting grid, and the
//! race starts after a confirmation.

use super::*;
use crate::race::fmt_gap;
use std::time::Duration;

/// How the qualifying is driven.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum QualiKind {
    /// Straight into the race.
    None,
    /// Everyone together for a few minutes; the fastest lap counts.
    Timed,
    /// Every car drives a set number of laps; its fastest lap counts.
    Laps,
}

impl QualiKind {
    pub fn title(self) -> &'static str {
        match self {
            QualiKind::None => "No qualifying",
            QualiKind::Timed => "Timed qualifying",
            QualiKind::Laps => "Qualifying over laps",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            QualiKind::None => "The race starts straight away. The starting order is the controller number.",
            QualiKind::Timed => "All cars drive together for a few minutes. The fastest lap decides the starting grid. When time is up, everyone finishes the lap they are on.",
            QualiKind::Laps => "Every car drives the same number of laps. The fastest of them decides the starting grid. A car is done after its laps.",
        }
    }
}

/// A qualifying that runs now (or is over and waits for its race).
#[derive(Clone, Debug)]
pub(crate) struct QualiRun {
    /// The race that follows.
    pub race: Mode,
    pub kind: QualiKind,
    pub laps: u32,
    /// Timed qualifying: when the time is up.
    pub end: Option<Instant>,
    /// Over: the grid (car, best lap) is known.
    pub done: bool,
    pub grid: Vec<(usize, Option<u32>)>,
    /// "Start race" was pressed once: ask again.
    pub confirm: bool,
}

/// Settings of the pursuit race and qualifying, kept with the assistant.
impl App {
    /// Start the qualifying; the race `race` follows when it is over.
    pub(crate) fn start_quali_run(&mut self, race: Mode, kind: QualiKind, mins: u32, laps: u32) {
        self.start_session(Mode::Training);
        let now = Instant::now();
        let end = (kind == QualiKind::Timed).then(|| now + Duration::from_secs(mins.max(1) as u64 * 60));
        if kind == QualiKind::Laps {
            self.race.quali_laps = Some(laps.max(1));
        }
        self.quali_hidden = false;
        self.quali = Some(QualiRun { race, kind, laps, end, done: false, grid: Vec::new(), confirm: false });
        let msg = match kind {
            QualiKind::Laps => format!("Qualifying started – {} laps each, the fastest lap counts", laps.max(1)),
            _ => format!("Qualifying started – {} min, the fastest lap counts", mins.max(1)),
        };
        self.race_log.push(msg.clone());
        self.push_log(msg);
    }

    /// Every frame: the qualifying clock and its end.
    pub(crate) fn quali_tick(&mut self) {
        let Some((kind, end, done)) = self.quali.as_ref().map(|q| (q.kind, q.end, q.done)) else { return };
        if done {
            return;
        }
        if kind == QualiKind::Timed && !self.race.flag && end.is_some_and(|e| Instant::now() >= e) {
            self.race.flag = true;
            let m = "Chequered flag – finish your lap!".to_string();
            self.race_log.push(m.clone());
            self.push_log(m);
        }
        let over = match kind {
            QualiKind::Timed => self.race.flag && self.race.all_finished(),
            _ => self.race.all_finished(),
        };
        if over {
            self.finish_quali_run();
        }
    }

    /// The qualifying is over (by itself or by hand): its order becomes the starting grid.
    pub(crate) fn finish_quali_run(&mut self) {
        let grid: Vec<(usize, Option<u32>)> =
            self.race.standings().into_iter().filter(|&i| !self.race.cars[i].dsq).map(|i| (i, self.race.cars[i].best)).collect();
        // no more laps count in the qualifying
        self.race.end_race();
        let pole = grid.iter().find(|g| g.1.is_some()).map(|g| self.race.cars[g.0].name.clone());
        if let Some(q) = self.quali.as_mut() {
            q.done = true;
            q.grid = grid;
            q.confirm = false;
        }
        let msg = match pole {
            Some(p) => format!("Qualifying over – pole position: {p}!"),
            None => "Qualifying over – nobody set a time.".into(),
        };
        self.race_log.push(msg.clone());
        self.push_log(msg);
    }

    /// Start the race that follows the qualifying, with its starting grid.
    pub(crate) fn start_race_after_quali(&mut self) {
        let Some(q) = self.quali.take() else { return };
        self.start_session(q.race);
        self.race.grid = q.grid.iter().map(|g| g.0).collect();
        for &i in &self.race.grid {
            self.race.cars[i].active = true;
        }
        let msg = format!("Race started from the qualifying grid: {}", q.race.label());
        self.race_log.push(msg.clone());
        self.push_log(msg);
    }

    /// Title for the race board while the qualifying runs.
    pub(crate) fn quali_title(&self) -> Option<String> {
        let q = self.quali.as_ref()?;
        let tail = if q.done {
            "FINISHED".to_string()
        } else if self.race.flag {
            "CHEQUERED FLAG".to_string()
        } else {
            match q.kind {
                QualiKind::Timed => {
                    let left = q.end.map(|e| e.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0);
                    format!("{} LEFT", crate::session_view::mmss(left))
                }
                _ => format!("{} LAPS EACH", q.laps),
            }
        };
        Some(format!("QUALIFYING  ·  {tail}"))
    }

    /// Bar on the Session page while a qualifying runs or waits for its race.
    pub(crate) fn quali_banner(&mut self, ui: &mut egui::Ui) {
        let Some(q) = self.quali.clone() else { return };
        let mut finish = false;
        let mut show = false;
        egui::Frame::new()
            .fill(Color32::from_rgb(40, 34, 14))
            .stroke(Stroke::new(1.0_f32, ACCENT))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("⏱ QUALIFYING")).size(16.0).strong().color(ACCENT));
                    let state = if q.done {
                        tr("over – the race is waiting for your start")
                    } else {
                        match q.kind {
                            QualiKind::Timed => {
                                let left = q.end.map(|e| e.saturating_duration_since(Instant::now()).as_secs()).unwrap_or(0);
                                if self.race.flag { tr("chequered flag – everyone finishes the lap") } else { tr(format!("{} left", crate::session_view::mmss(left))) }
                            }
                            _ => tr(format!("{} laps each – the fastest lap counts", q.laps)),
                        }
                    };
                    ui.label(RichText::new(state).size(14.0).color(TEXT));
                    ui.label(RichText::new(tr(format!("Then: {}", q.race.label()))).size(13.0).color(DIM));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if q.done {
                            if ui.add(egui::Button::new(RichText::new(tr("🏁 Starting grid & race start…")).strong()).fill(Color32::from_rgb(40, 130, 70))).clicked() {
                                show = true;
                            }
                        } else if ui.button(tr("Finish qualifying now")).on_hover_text(tr("The times so far decide the starting grid")).clicked() {
                            finish = true;
                        }
                    });
                });
            });
        ui.add_space(6.0);
        if finish {
            self.finish_quali_run();
        }
        if show {
            self.quali_hidden = false;
        }
    }

    /// When the qualifying is over: the starting grid and the button to start the race.
    pub(crate) fn quali_window(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.quali.clone() else { return };
        if !q.done || self.quali_hidden {
            return;
        }
        let mut start = false;
        let mut later = false;
        let mut drop = false;
        egui::Window::new(tr("🏁 Qualifying over – starting grid"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([520.0, 420.0])
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(RichText::new(tr(format!("Next: {}", q.race.label()))).size(16.0).strong());
                ui.add_space(6.0);
                card_head(ui, "STARTING GRID");
                egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                    if q.grid.is_empty() {
                        ui.label(RichText::new(tr("Nobody drove a lap – the controller number decides.")).color(DIM));
                    }
                    let pole = q.grid.first().and_then(|g| g.1);
                    for (p, &(i, best)) in q.grid.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let medal = match p {
                                0 => Color32::from_rgb(255, 196, 0),
                                1 => Color32::from_rgb(200, 205, 215),
                                2 => Color32::from_rgb(205, 127, 50),
                                _ => Color32::from_rgb(60, 66, 82),
                            };
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 12.0, medal);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{}", p + 1), FontId::proportional(14.0), ink_on(medal));
                            car_badge(ui, i, 24.0, self.color_of(i));
                            ui.allocate_ui_with_layout(Vec2::new(170.0, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_width(170.0);
                                ui.add(egui::Label::new(RichText::new(&self.race.cars[i].name).size(16.0)).truncate());
                            });
                            let time = best.map(fmt_ms).unwrap_or_else(|| "–".into());
                            ui.label(RichText::new(time).monospace().size(15.0).color(if p == 0 { PURPLE } else { TEXT }));
                            if let (Some(b), Some(pb)) = (best, pole) {
                                if p > 0 {
                                    ui.label(RichText::new(format!("+{}", fmt_gap(b.saturating_sub(pb)))).monospace().size(13.0).color(DIM));
                                }
                            }
                        });
                    }
                });
                ui.add_space(8.0);
                if q.confirm {
                    egui::Frame::new().fill(Color32::from_rgb(60, 50, 20)).corner_radius(6.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(tr("Really start the race now?")).size(15.0).strong().color(ACCENT));
                        ui.label(RichText::new(tr("The qualifying is saved to the statistics and the board is cleared for the race.")).size(12.5));
                    });
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Later")).on_hover_text(tr("Close this – start the race from the Session page")).clicked() {
                        later = true;
                    }
                    if ui.button(tr("No race")).on_hover_text(tr("Keep the qualifying result, but don't start the race")).clicked() {
                        drop = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if q.confirm {
                            if ui.add(egui::Button::new(RichText::new(tr("✔ Yes, start now")).size(15.0).strong().color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 70))).clicked() {
                                start = true;
                            }
                            if ui.button(RichText::new(tr("✖ Not yet")).size(15.0)).clicked() {
                                q.confirm = false;
                            }
                        } else if ui.add(egui::Button::new(RichText::new(tr("▶ Start race")).size(16.0).strong().color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 70))).clicked() {
                            q.confirm = true;
                        }
                    });
                });
            });
        if start {
            self.start_race_after_quali();
        } else if drop {
            self.quali = None;
        } else {
            if later {
                self.quali_hidden = true;
            }
            self.quali = Some(q);
        }
    }

    /// Which car starts at the line and which opposite (pursuit race). Returns true when changed.
    pub(crate) fn pursuit_pickers(&self, ui: &mut egui::Ui, pair: &mut [usize; 2]) -> bool {
        let mut changed = false;
        let name = |i: usize| -> String {
            match self.garage.driver_of(i) {
                Some(d) => format!("{} · {}", i + 1, d),
                None => tr(format!("Controller {}", i + 1)),
            }
        };
        egui::Grid::new(("pursuit-pair", pair[0], pair[1])).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            for (k, label) in [(0usize, "Starts at the start/finish line"), (1, "Starts on the opposite side")] {
                ui.label(RichText::new(tr(label)).color(DIM));
                egui::ComboBox::from_id_salt(("pursuit-car", k)).width(190.0).selected_text(name(pair[k])).show_ui(ui, |ui| {
                    for i in 0..6 {
                        if ui.selectable_label(pair[k] == i, name(i)).clicked() && pair[k] != i {
                            // the same controller can't start in both places: swap
                            if pair[1 - k] == i {
                                pair[1 - k] = pair[k];
                            }
                            pair[k] = i;
                            changed = true;
                        }
                    }
                });
                ui.end_row();
            }
        });
        changed
    }
}
