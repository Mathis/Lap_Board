//! The Statistics page: past sessions (result and race chart), and the
//! records of every driver and every car.

use super::*;
use crate::stats::{EntryRecord, SessionRecord, Totals};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum StatsTab {
    #[default]
    Sessions,
    Drivers,
    Cars,
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn fmt_opt(t: Option<u32>) -> String {
    t.map(fmt_ms).unwrap_or_else(|| "–".into())
}

impl App {
    /// The current session as a record for the statistics (None if hardly anything was driven).
    pub(crate) fn record_session(&self) -> Option<SessionRecord> {
        let order = self.race.standings();
        let total: usize = order.iter().map(|&i| self.race.cars[i].laps.len()).sum();
        if total < 3 {
            return None;
        }
        let leader = *order.first()?;
        let entries: Vec<EntryRecord> = order
            .iter()
            .filter(|&&i| !self.race.cars[i].laps.is_empty())
            .enumerate()
            .map(|(k, &i)| {
                let c = &self.race.cars[i];
                let col = self.color_of(i);
                EntryRecord {
                    controller: i,
                    driver: c.name.clone(),
                    car: self.car_name(i),
                    color: [col.r(), col.g(), col.b()],
                    pos: k + 1,
                    laps: c.laps.clone(),
                    deleted: c.deleted.clone(),
                    removed: Vec::new(),
                    best: c.best,
                    counted: c.lap_count(),
                    penalty_ms: c.penalty_ms,
                    dsq: c.dsq,
                    pit_stops: c.pit_stops,
                    gap: self.race.gap(leader, i),
                }
            })
            .collect();
        let (kind, is_race, race_laps) = match self.race.mode {
            Mode::Race { laps } if self.champ_phase != champ_page::Phase::Off => (format!("🏆 {}", self.champ.name), true, Some(laps)),
            Mode::Race { laps } => ("Race".to_string(), true, Some(laps)),
            Mode::Training => ("Free training".to_string(), false, None),
            m => (m.label(), true, None),
        };
        Some(SessionRecord {
            at: chrono::Local::now().timestamp(),
            kind,
            is_race,
            race_laps,
            demo: self.demo.is_some(),
            duration_s: self.session_start.elapsed().as_secs(),
            rain: self.session_rain,
            track_id: self.tracks.active,
            track: self.tracks.active_track().map(|t| t.name.clone()).unwrap_or_default(),
            entries,
        })
    }

    /// Save the current session to the statistics once (when it ends or before a new one starts).
    pub(crate) fn save_stats(&mut self) {
        if self.stats_saved || self.screenshot.is_some() {
            return;
        }
        if let Some(rec) = self.record_session() {
            let msg = format!("Saved to statistics: {} – {} cars, {} laps.", rec.kind, rec.entries.len(), rec.total_laps());
            self.stats_sel = Some(rec.at);
            self.history.add(rec);
            self.history.save();
            self.push_log(msg);
            self.stats_saved = true;
        }
    }

    /// Test aid for the picture: a week of made-up races driven by the simulation.
    pub(crate) fn sample_history(&mut self) {
        let saved = std::mem::replace(&mut self.race, Race::new());
        let base = chrono::Local::now().timestamp() - 6 * 86_400;
        for k in 0..7usize {
            let n = 4 + k % 3;
            let mut r = Race::new();
            r.mode = if k == 2 { Mode::Training } else { Mode::Race { laps: 8 + 2 * k as u32 } };
            for i in 0..CARS {
                r.cars[i].name = saved.cars[i].name.clone();
                r.cars[i].active = i < n;
            }
            let mut d = Demo::new(n);
            for i in 0..n {
                d.set_tune(i, 15 - ((i * 7 + k * 5) % 5) as u8, 15, 15);
            }
            let limit = if k == 2 { 60_000 } else { 400_000 };
            let mut t = 0;
            while t < limit && !r.is_over() {
                for f in d.step(500) {
                    r.handle(&f);
                }
                t += 500;
            }
            self.race = r;
            if let Some(mut rec) = self.record_session() {
                rec.at = base + k as i64 * 70_000;
                rec.demo = false;
                rec.rain = k == 4;
                rec.track_id = self.tracks.list.get(k % 3 % 2).map(|t| t.id);
                rec.track = self.tracks.list.get(k % 3 % 2).map(|t| t.name.clone()).unwrap_or_default();
                rec.duration_s = t as u64 / 1000;
                self.history.add(rec);
            }
        }
        self.race = saved;
        self.stats_sel = self.history.sessions.last().map(|s| s.at);
    }

    pub(crate) fn stats_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            page_title(ui, Page::Stats, "Statistics");
            ui.add_space(16.0);
            for (tab, label) in [(StatsTab::Sessions, "Past sessions"), (StatsTab::Drivers, "Drivers"), (StatsTab::Cars, "Cars")] {
                if ui.selectable_label(self.stats_tab == tab, RichText::new(tr(label)).size(16.0)).clicked() {
                    self.stats_tab = tab;
                }
            }
            ui.add_space(16.0);
            // only one track, or all of them
            let shown = match self.stats_track.and_then(|id| self.tracks.get(id)) {
                Some(t) => format!("🏁 {}", t.name),
                None => tr("All tracks"),
            };
            egui::ComboBox::from_id_salt("stats-track").width(150.0).selected_text(shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.stats_track, None, tr("All tracks"));
                for t in &self.tracks.list {
                    ui.selectable_value(&mut self.stats_track, Some(t.id), t.name.clone());
                }
            });
            ui.checkbox(&mut self.stats_demo, tr("Include demo sessions"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let can_save = !self.stats_saved && self.record_session().is_some() && self.screenshot.is_none();
                if ui
                    .add_enabled(can_save, egui::Button::new(tr("💾 Save current session")))
                    .on_hover_text(tr("Sessions are saved by themselves when a race ends or a new session starts"))
                    .clicked()
                {
                    self.save_stats();
                }
                let n = self.history.shown(self.stats_demo, self.stats_track).len();
                ui.label(RichText::new(tr(format!("{n} sessions"))).color(DIM));
            });
        });
        ui.label(RichText::new(tr("Every session is saved by itself when a race ends, a new session starts or the app closes.")).size(12.5).color(DIM));
        ui.add_space(8.0);
        match self.stats_tab {
            StatsTab::Sessions => self.stats_sessions(ui),
            StatsTab::Drivers => {
                let rows = self.history.totals(self.stats_demo, false, self.stats_track);
                self.totals_table(ui, &rows, false);
            }
            StatsTab::Cars => {
                let rows = self.history.totals(self.stats_demo, true, self.stats_track);
                self.totals_table(ui, &rows, true);
            }
        }
    }

    fn stats_sessions(&mut self, ui: &mut egui::Ui) {
        let list: Vec<SessionRecord> = self.history.shown(self.stats_demo, self.stats_track).into_iter().rev().cloned().collect();
        if list.is_empty() {
            card(ui, ui.available_width(), |ui| {
                ui.label(RichText::new(tr("No sessions saved yet.")).size(16.0));
                ui.label(RichText::new(tr("Drive a race (or start the demo): when it ends it shows up here.")).color(DIM));
            });
            return;
        }
        if !list.iter().any(|s| Some(s.at) == self.stats_sel) {
            self.stats_sel = list.first().map(|s| s.at);
        }
        let height = ui.available_height();
        let left_w = 320.0;
        ui.horizontal_top(|ui| {
            // ---- list of sessions, newest first
            ui.allocate_ui_with_layout(Vec2::new(left_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                    ui.set_width(left_w - 20.0);
                    ui.set_min_height(height - 22.0);
                    egui::ScrollArea::vertical().id_salt("stats-list").auto_shrink([false, false]).show(ui, |ui| {
                        for s in &list {
                            let on = self.stats_sel == Some(s.at);
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(left_w - 34.0, 52.0), Sense::click());
                            let p = ui.painter();
                            let fill = if on {
                                Color32::from_rgb(70, 56, 10)
                            } else if resp.hovered() {
                                Color32::from_rgb(44, 49, 64)
                            } else {
                                Color32::from_rgb(32, 36, 47)
                            };
                            p.rect_filled(r, CornerRadius::same(8), fill);
                            if on {
                                p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.5_f32, ACCENT), egui::StrokeKind::Inside);
                            }
                            let mut title = format!("{}  ·  {}", s.short_date(), s.kind);
                            if s.rain {
                                title.push_str("  ☔");
                            }
                            p.text(r.left_top() + Vec2::new(10.0, 15.0), Align2::LEFT_CENTER, tr(title), FontId::proportional(14.5), TEXT);
                            if s.demo {
                                p.text(r.right_top() + Vec2::new(-10.0, 15.0), Align2::RIGHT_CENTER, tr("DEMO"), FontId::proportional(11.0), PURPLE);
                            }
                            let sub = match (s.is_race, s.winner(), s.best()) {
                                (true, Some(w), _) => format!("🏆 {}  ·  {} cars  ·  {} laps", w.driver, s.entries.len(), s.race_laps.unwrap_or(0)),
                                (_, _, Some((e, b))) => format!("Best {} by {}  ·  {} cars", fmt_ms(b), e.driver, s.entries.len()),
                                _ => format!("{} cars", s.entries.len()),
                            };
                            p.text(r.left_top() + Vec2::new(10.0, 36.0), Align2::LEFT_CENTER, tr(sub), FontId::proportional(12.5), DIM);
                            if !s.track.is_empty() {
                                let col = s.track_id.and_then(|id| self.tracks.get(id)).map(|t| Color32::from_rgb(t.color[0], t.color[1], t.color[2])).unwrap_or(DIM);
                                p.text(r.right_top() + Vec2::new(-10.0, 36.0), Align2::RIGHT_CENTER, &s.track, FontId::proportional(11.5), col);
                            }
                            if resp.clicked() {
                                self.stats_sel = Some(s.at);
                                self.stats_del = false;
                            }
                            ui.add_space(2.0);
                        }
                    });
                });
            });
            ui.add_space(12.0);
            // ---- the chosen session
            let w = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                if let Some(s) = list.iter().find(|s| Some(s.at) == self.stats_sel) {
                    egui::ScrollArea::vertical().id_salt("stats-detail").auto_shrink([false, false]).show(ui, |ui| {
                        self.session_detail(ui, s, w - 16.0);
                    });
                }
            });
        });
    }

    fn session_detail(&mut self, ui: &mut egui::Ui, s: &SessionRecord, w: f32) {
        let mut delete = false;
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(format!("{}  ·  {}", s.kind, s.date()))).size(19.0).strong());
                if !s.track.is_empty() {
                    ui.label(RichText::new(format!("🏁 {}", s.track)).color(Color32::from_rgb(40, 200, 200)));
                }
                if s.demo {
                    ui.label(RichText::new(tr("DEMO")).color(PURPLE));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.stats_del {
                        if ui.button(RichText::new(tr("Really delete")).color(BAD)).clicked() {
                            delete = true;
                        }
                        if ui.button(tr("Keep")).clicked() {
                            self.stats_del = false;
                        }
                    } else if ui.small_button(tr("🗑 Delete")).on_hover_text(tr("Remove this session from the statistics")).clicked() {
                        self.stats_del = true;
                    }
                });
            });
            let mins = s.duration_s / 60;
            let mut facts = format!("{} cars  ·  {} laps driven  ·  {} min", s.entries.len(), s.total_laps(), mins.max(1));
            if let Some((e, b)) = s.best() {
                facts.push_str(&format!("  ·  fastest lap {} by {}", fmt_ms(b), e.driver));
            }
            if s.rain {
                facts.push_str("  ·  ☔ rain");
            }
            ui.label(RichText::new(tr(facts)).color(DIM));
            ui.add_space(8.0);
            // result table
            egui::Grid::new(("stats-result", s.at)).striped(true).spacing([18.0, 6.0]).min_col_width(30.0).show(ui, |ui| {
                for h in ["POS", "DRIVER", "CAR", "LAPS", "BEST LAP", "AVERAGE", "PITS", if s.is_race { "GAP" } else { "" }] {
                    ui.label(RichText::new(tr(h)).size(12.0).color(DIM));
                }
                ui.end_row();
                let fastest = s.best().map(|(_, b)| b);
                for e in &s.entries {
                    let pos_col = match e.pos {
                        1 => Color32::from_rgb(255, 196, 0),
                        2 => Color32::from_rgb(200, 205, 215),
                        3 => Color32::from_rgb(205, 127, 50),
                        _ => TEXT,
                    };
                    ui.label(RichText::new(tr(if e.dsq { "DSQ".to_string() } else { e.pos.to_string() })).size(16.0).strong().color(if e.dsq { BAD } else { pos_col }));
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(r, CornerRadius::same(2), rgb(e.color));
                        ui.label(RichText::new(tr(&e.driver)).size(15.0));
                    });
                    ui.label(RichText::new(tr(e.car.clone().unwrap_or_else(|| "–".into()))).color(DIM));
                    ui.label(e.counted.to_string());
                    let best_col = if e.best.is_some() && e.best == fastest { PURPLE } else { TEXT };
                    ui.label(RichText::new(tr(fmt_opt(e.best))).monospace().color(best_col));
                    ui.label(RichText::new(tr(fmt_opt(e.average()))).monospace());
                    ui.label(e.pit_stops.to_string());
                    ui.label(RichText::new(tr(if s.is_race { e.gap.clone() } else { String::new() })).monospace().color(DIM));
                    ui.end_row();
                }
            });
        });
        if delete {
            self.history.sessions.retain(|x| x.at != s.at);
            if self.screenshot.is_none() {
                self.history.save();
            }
            self.stats_del = false;
            self.stats_sel = None;
            return;
        }
        ui.add_space(10.0);
        self.lap_times_card(ui, s, w);
        ui.add_space(10.0);
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.horizontal(|ui| {
                card_head(ui, "RACE HISTORY");
                ui.add_space(10.0);
                if ui.selectable_label(!self.stats_lap_chart, tr("Positions")).clicked() {
                    self.stats_lap_chart = false;
                }
                if ui.selectable_label(self.stats_lap_chart, tr("Lap times")).clicked() {
                    self.stats_lap_chart = true;
                }
            });
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w - 28.0, 250.0), Sense::hover());
            if self.stats_lap_chart {
                lap_chart(ui.painter(), r, s, resp.hover_pos());
            } else {
                position_chart(ui.painter(), r, s);
            }
            // legend
            ui.horizontal_wrapped(|ui| {
                for e in &s.entries {
                    let (b, _) = ui.allocate_exact_size(Vec2::new(14.0, 4.0), Sense::hover());
                    ui.painter().rect_filled(b, CornerRadius::same(2), rgb(e.color));
                    ui.label(RichText::new(tr(&e.driver)).size(12.5));
                    ui.add_space(6.0);
                }
            });
        });
    }

    /// Every lap time of the chosen session. While editing, faulty times can be picked and
    /// deleted for good.
    fn lap_times_card(&mut self, ui: &mut egui::Ui, s: &SessionRecord, w: f32) {
        // the car whose picked times are to be deleted
        let mut delete: Option<usize> = None;
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.horizontal(|ui| {
                card_head(ui, "LAP TIMES");
                ui.add_space(10.0);
                let (label, fill) = if self.stats_edit {
                    ("✔ Done", Color32::from_rgb(40, 130, 70))
                } else {
                    ("✏ Delete times…", Color32::from_rgb(44, 50, 66))
                };
                if ui.add(egui::Button::new(RichText::new(tr(label))).fill(fill)).clicked() {
                    self.stats_edit = !self.stats_edit;
                    self.stats_pick.clear();
                }
                let gone: usize = s.entries.iter().map(|e| e.removed.len()).sum();
                if gone > 0 {
                    ui.label(RichText::new(tr(format!("Deleted times: {gone}"))).size(12.5).color(ACCENT));
                }
            });
            if !self.stats_edit {
                return;
            }
            ui.add(egui::Label::new(RichText::new(tr("Click the faulty time (or several), then press the red button below that driver. Deleted times are gone for good; the race result stays as it was.")).size(12.5).color(DIM)).wrap());
            ui.add_space(4.0);
            for e in &s.entries {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(2), rgb(e.color));
                    ui.label(RichText::new(&e.driver).size(14.5).strong());
                    ui.label(RichText::new(e.car.clone().unwrap_or_default()).size(12.0).color(DIM));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for (k, &t) in e.laps.iter().enumerate() {
                        // a deleted time is not shown at all
                        if e.removed.contains(&k) {
                            continue;
                        }
                        let key = (s.at, e.controller, k);
                        let picked = self.stats_pick.contains(&key);
                        let text = RichText::new(format!("{}:  {}", k + 1, fmt_ms(t))).monospace().size(12.5);
                        let text = if picked {
                            text.color(Color32::WHITE).strong()
                        } else if e.deleted.contains(&k) {
                            // taken away by a penalty
                            text.strikethrough().color(Color32::from_gray(120))
                        } else if e.best == Some(t) {
                            text.color(PURPLE)
                        } else {
                            text.color(TEXT)
                        };
                        let fill = if picked { Color32::from_rgb(170, 50, 50) } else { Color32::from_rgb(36, 40, 52) };
                        if ui.add(egui::Button::new(text).fill(fill)).on_hover_text(tr("Pick this time for deleting")).clicked() {
                            if picked {
                                self.stats_pick.retain(|p| *p != key);
                            } else {
                                self.stats_pick.push(key);
                            }
                        }
                    }
                    if e.removed.len() >= e.laps.len() {
                        ui.label(RichText::new(tr("No times left.")).size(12.5).color(DIM));
                    }
                });
                // the confirm button right under the times that were picked
                let mine: Vec<usize> = self.stats_pick.iter().filter(|p| p.0 == s.at && p.1 == e.controller).map(|p| p.2).collect();
                if !mine.is_empty() {
                    ui.horizontal(|ui| {
                        let times: Vec<String> = mine.iter().filter_map(|&k| e.laps.get(k)).map(|&t| fmt_ms(t)).collect();
                        let label = if times.len() <= 3 { format!("🗑 Delete {} for good", times.join(", ")) } else { format!("🗑 Remove all {} picked times", times.len()) };
                        let button = egui::Button::new(RichText::new(tr(label)).color(Color32::WHITE).strong()).fill(Color32::from_rgb(150, 40, 40));
                        if ui.add(button).clicked() {
                            delete = Some(e.controller);
                        }
                        if ui.button(tr("Keep")).clicked() {
                            self.stats_pick.retain(|p| !(p.0 == s.at && p.1 == e.controller));
                        }
                    });
                }
                ui.add_space(6.0);
            }
        });
        if let Some(controller) = delete {
            let laps: Vec<usize> = self.stats_pick.iter().filter(|p| p.0 == s.at && p.1 == controller).map(|p| p.2).collect();
            for k in laps {
                self.history.remove_time(s.at, controller, k);
            }
            self.stats_pick.retain(|p| !(p.0 == s.at && p.1 == controller));
            if self.screenshot.is_none() {
                self.history.save();
            }
        }
    }

    fn totals_table(&mut self, ui: &mut egui::Ui, rows: &[Totals], by_car: bool) {
        let mut strike: Option<(i64, usize)> = None;
        let w = ui.available_width();
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            if rows.is_empty() {
                let what = if by_car { "No cars yet. Give the drivers a car on the Drivers page – then each race counts for the car too." } else { "No sessions saved yet." };
                ui.label(RichText::new(tr(what)).color(DIM));
                return;
            }
            let title = if by_car { "RECORDS OF EVERY CAR  ·  fastest first" } else { "RECORDS OF EVERY DRIVER  ·  fastest first" };
            card_head(ui, title);
            ui.add_space(6.0);
            egui::ScrollArea::vertical().id_salt(("totals", by_car)).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new(("totals-grid", by_car)).striped(true).spacing([16.0, 8.0]).show(ui, |ui| {
                    let other = if by_car { "BY DRIVER" } else { "WITH CAR" };
                    for h in ["", if by_car { "CAR" } else { "DRIVER" }, "BEST LAP", other, "WHEN", "SESSIONS", "RACES", "WINS", "PODIUMS", "LAPS", "LAST SESSION", "LAST BEST", "LAST AVERAGE", "BEST LAP PER SESSION"] {
                        ui.label(RichText::new(tr(h)).size(11.5).color(DIM));
                    }
                    ui.end_row();
                    let record = rows.first().and_then(|t| t.best.as_ref().map(|b| b.0));
                    for (k, t) in rows.iter().enumerate() {
                        ui.label(RichText::new(tr(format!("{}", k + 1))).color(DIM));
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 18.0), Sense::hover());
                            ui.painter().rect_filled(r, CornerRadius::same(2), rgb(t.color));
                            ui.label(RichText::new(tr(&t.name)).size(15.5).strong());
                        });
                        match &t.best {
                            Some((b, o, when)) => {
                                let col = if Some(*b) == record { PURPLE } else { GOOD };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(tr(fmt_ms(*b))).monospace().size(15.0).color(col));
                                    let Some(at) = t.best_ref else { return };
                                    if self.stats_del_time == Some(at) {
                                        if ui.small_button(RichText::new(tr("Delete")).color(BAD)).clicked() {
                                            strike = Some(at);
                                        }
                                        if ui.small_button(tr("Keep")).clicked() {
                                            self.stats_del_time = None;
                                        }
                                    } else if ui.small_button("✖").on_hover_text(tr("Delete this time from the statistics (e.g. a short cut)")).clicked() {
                                        self.stats_del_time = Some(at);
                                    }
                                });
                                ui.label(if o.is_empty() { "–".to_string() } else { o.clone() });
                                ui.label(RichText::new(tr(when)).color(DIM));
                            }
                            None => {
                                ui.label(tr("–"));
                                ui.label(tr("–"));
                                ui.label(tr("–"));
                            }
                        }
                        ui.label(t.sessions.to_string());
                        ui.label(t.races.to_string());
                        ui.label(RichText::new(tr(t.wins.to_string())).color(if t.wins > 0 { ACCENT } else { TEXT }));
                        ui.label(t.podiums.to_string());
                        ui.label(t.laps.to_string());
                        match &t.last {
                            Some((date, place, best)) => {
                                ui.label(tr(format!("{place}  ·  {date}")));
                                ui.label(RichText::new(tr(fmt_opt(*best))).monospace());
                            }
                            None => {
                                ui.label(tr("–"));
                                ui.label(tr("–"));
                            }
                        }
                        ui.label(RichText::new(tr(fmt_opt(t.last_avg))).monospace());
                        let (r, _) = ui.allocate_exact_size(Vec2::new(120.0, 22.0), Sense::hover());
                        sparkline(ui.painter(), r, &t.trend, rgb(t.color));
                        ui.end_row();
                    }
                });
            });
        });
        if let Some((at, controller)) = strike {
            self.history.remove_best(at, controller);
            if self.screenshot.is_none() {
                self.history.save();
            }
            self.stats_del_time = None;
        }
    }
}

/// A tiny line of the best lap per session (last 12): lower = faster.
fn sparkline(p: &egui::Painter, r: Rect, values: &[u32], color: Color32) {
    let v: Vec<u32> = values.iter().rev().take(12).rev().copied().collect();
    if v.len() < 2 {
        p.text(r.left_center(), Align2::LEFT_CENTER, tr("–"), FontId::proportional(12.0), DIM);
        return;
    }
    let lo = *v.iter().min().unwrap() as f32;
    let hi = (*v.iter().max().unwrap() as f32).max(lo + 1.0);
    let pts: Vec<Pos2> = v
        .iter()
        .enumerate()
        .map(|(k, &t)| {
            let x = r.left() + r.width() * k as f32 / (v.len() - 1) as f32;
            // faster laps higher up
            let y = r.top() + 2.0 + (r.height() - 4.0) * ((t as f32 - lo) / (hi - lo));
            Pos2::new(x, y)
        })
        .collect();
    p.add(egui::Shape::line(pts.clone(), Stroke::new(2.0_f32, color)));
    if let Some(last) = pts.last() {
        p.circle_filled(*last, 3.0, color);
    }
}

/// Positions after every lap, one line per car (P1 at the top).
fn position_chart(p: &egui::Painter, r: Rect, s: &SessionRecord) {
    let pos = s.positions_by_lap();
    let n = s.entries.len().max(1);
    let most = pos.iter().map(|v| v.len()).max().unwrap_or(0);
    let plot = Rect::from_min_max(r.min + Vec2::new(34.0, 10.0), r.max - Vec2::new(10.0, 22.0));
    p.rect_filled(r, CornerRadius::same(6), Color32::from_rgb(20, 23, 31));
    let y_of = |k: usize| if n == 1 { plot.center().y } else { plot.top() + plot.height() * (k - 1) as f32 / (n - 1) as f32 };
    for k in 1..=n {
        let y = y_of(k);
        p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0_f32, Color32::from_rgb(38, 42, 54)));
        p.text(Pos2::new(r.left() + 8.0, y), Align2::LEFT_CENTER, tr(format!("P{k}")), FontId::proportional(12.0), DIM);
    }
    if most < 1 {
        return;
    }
    let x_of = |lap: usize| if most == 1 { plot.center().x } else { plot.left() + plot.width() * lap as f32 / (most - 1) as f32 };
    let step = (most / 10).max(1);
    for lap in (0..most).step_by(step) {
        p.text(Pos2::new(x_of(lap), r.bottom() - 10.0), Align2::CENTER_CENTER, tr(format!("{}", lap + 1)), FontId::proportional(11.0), DIM);
    }
    // the winner last so its line is on top
    for (k, e) in s.entries.iter().enumerate().rev() {
        let pts: Vec<Pos2> = pos[k].iter().enumerate().filter_map(|(lap, q)| q.map(|q| Pos2::new(x_of(lap), y_of(q)))).collect();
        let col = rgb(e.color);
        if pts.len() >= 2 {
            p.add(egui::Shape::line(pts.clone(), Stroke::new(3.0_f32, col)));
        }
        if let Some(last) = pts.last() {
            p.circle_filled(*last, 4.5, col);
        }
    }
}

/// Lap times of every car, one line per car (faster = higher).
fn lap_chart(p: &egui::Painter, r: Rect, s: &SessionRecord, hover: Option<Pos2>) {
    p.rect_filled(r, CornerRadius::same(6), Color32::from_rgb(20, 23, 31));
    // struck times are left out of the lap time chart
    let mut all: Vec<u32> = s.entries.iter().flat_map(|e| e.good_laps()).collect();
    if all.is_empty() {
        return;
    }
    all.sort_unstable();
    let lo = all[0] as f32;
    // ignore slides and pit stops when scaling: cap at 1.35 × the median
    let median = all[all.len() / 2] as f32;
    let hi = (*all.last().unwrap() as f32).min(median * 1.35).max(lo + 100.0);
    let most = s.entries.iter().map(|e| e.laps.len()).max().unwrap_or(0);
    let plot = Rect::from_min_max(r.min + Vec2::new(56.0, 10.0), r.max - Vec2::new(10.0, 22.0));
    let y_of = |t: u32| plot.top() + plot.height() * ((t as f32).min(hi) - lo) / (hi - lo);
    for k in 0..=4 {
        let t = lo + (hi - lo) * k as f32 / 4.0;
        let y = plot.top() + plot.height() * k as f32 / 4.0;
        p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0_f32, Color32::from_rgb(38, 42, 54)));
        p.text(Pos2::new(r.left() + 6.0, y), Align2::LEFT_CENTER, tr(fmt_ms(t as u32)), FontId::monospace(11.0), DIM);
    }
    let x_of = |lap: usize| if most <= 1 { plot.center().x } else { plot.left() + plot.width() * lap as f32 / (most - 1) as f32 };
    let step = (most / 10).max(1);
    for lap in (0..most).step_by(step) {
        p.text(Pos2::new(x_of(lap), r.bottom() - 10.0), Align2::CENTER_CENTER, tr(format!("{}", lap + 1)), FontId::proportional(11.0), DIM);
    }
    for e in s.entries.iter().rev() {
        let pts: Vec<Pos2> = e.laps.iter().enumerate().filter(|(lap, _)| e.counts(*lap)).map(|(lap, &t)| Pos2::new(x_of(lap), y_of(t))).collect();
        let col = rgb(e.color);
        if pts.len() >= 2 {
            p.add(egui::Shape::line(pts.clone(), Stroke::new(2.0_f32, col)));
        }
        for q in &pts {
            p.circle_filled(*q, 2.5, col);
        }
    }
    // hover: show the lap times of that lap
    if let (Some(h), true) = (hover, most > 1) {
        if plot.expand(6.0).contains(h) {
            let lap = (((h.x - plot.left()) / plot.width()) * (most - 1) as f32).round().clamp(0.0, (most - 1) as f32) as usize;
            let x = x_of(lap);
            p.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0_f32, Color32::from_gray(120)));
            let mut y = plot.top() + 4.0;
            let tx = if x > plot.center().x { x - 8.0 } else { x + 8.0 };
            let align = if x > plot.center().x { Align2::RIGHT_TOP } else { Align2::LEFT_TOP };
            p.text(Pos2::new(tx, y), align, tr(format!("Lap {}", lap + 1)), FontId::proportional(12.0), TEXT);
            y += 16.0;
            for e in &s.entries {
                if let Some(&t) = e.laps.get(lap).filter(|_| e.counts(lap)) {
                    p.text(Pos2::new(tx, y), align, tr(format!("{}  {}", e.driver, fmt_ms(t))), FontId::monospace(12.0), rgb(e.color));
                    y += 15.0;
                }
            }
        }
    }
}
