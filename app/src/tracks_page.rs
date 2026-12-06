//! The Tracks page: create track layouts with length and details, pick the
//! one driven today, and see the records driven on each.

use super::*;
use crate::tracks::{Track, DIFFICULTY};

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

const TRACK_COLORS: [[u8; 3]; 8] =
    [[40, 200, 200], [255, 150, 40], [190, 110, 255], [70, 210, 120], [235, 70, 70], [70, 150, 255], [255, 196, 0], [200, 200, 210]];

impl App {
    /// The photo of track `id`, loaded once and kept.
    fn track_texture(&mut self, ctx: &egui::Context, id: u64) -> Option<egui::TextureHandle> {
        let name = self.tracks.get(id)?.photo.clone()?;
        let dir = self.photo_dir.clone()?;
        self.photos
            .entry(name.clone())
            .or_insert_with(|| {
                garage::load_photo(&dir, &name).map(|(size, px)| {
                    ctx.load_texture(name.clone(), egui::ColorImage::from_rgba_unmultiplied(size, &px), egui::TextureOptions::LINEAR)
                })
            })
            .clone()
    }

    fn pick_track_photo(&mut self, id: u64) {
        let Some(src) = rfd::FileDialog::new()
            .set_title(tr("Choose a photo of the track"))
            .add_filter(tr("Pictures"), &["jpg", "jpeg", "png", "webp", "bmp"])
            .pick_file()
        else {
            return;
        };
        let Some(dir) = self.photo_dir.clone() else {
            self.push_log("No place to store photos was found.".into());
            return;
        };
        match garage::import_photo(&src, &dir) {
            Ok(name) => {
                if let Some(t) = self.tracks.list.iter_mut().find(|t| t.id == id) {
                    t.photo = Some(name);
                }
                self.tracks_changed();
            }
            Err(e) => self.push_log(e),
        }
    }

    pub(crate) fn tracks_changed(&mut self) {
        if self.screenshot.is_none() {
            self.tracks.save();
        }
    }

    /// Small track picker for the tab strip: which track is driven today.
    pub(crate) fn track_picker(&mut self, ui: &mut egui::Ui) {
        let shown = match self.tracks.active_track() {
            Some(t) => format!("🏁 {}", t.name),
            None => tr("🏁 No track chosen"),
        };
        let mut pick = self.tracks.active;
        egui::ComboBox::from_id_salt("today-track").width(140.0).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut pick, None, tr("No track"));
            for t in &self.tracks.list {
                ui.selectable_value(&mut pick, Some(t.id), format!("{}  ({:.1} m)", t.name, t.length_m));
            }
        })
        .response
        .on_hover_text(tr("The track you drive on today. Every session is saved with it."));
        if pick != self.tracks.active {
            self.tracks.active = pick;
            self.tracks_changed();
        }
    }

    pub(crate) fn tracks_page(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            Page::Tracks,
            "Tracks",
            "Create your track layouts with length and details. Choose the one you drive today – every session is saved with it.",
        );
        ui.add_space(8.0);
        if self.track_sel.is_none_or(|id| self.tracks.get(id).is_none()) {
            self.track_sel = self.tracks.active.or(self.tracks.list.first().map(|t| t.id));
        }
        let height = ui.available_height();
        let left_w = 300.0;
        ui.horizontal_top(|ui| {
            // ---- list of tracks
            ui.allocate_ui_with_layout(Vec2::new(left_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(left_w - 24.0);
                        ui.set_min_height(height - 26.0);
                        card_head(ui, "MY TRACKS");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.new_track).hint_text(tr("Name of the track")).desired_width(left_w - 130.0));
                            if ui.add_enabled(!self.new_track.trim().is_empty(), egui::Button::new(tr("+ Add"))).clicked() {
                                let id = self.tracks.add(self.new_track.trim());
                                if self.tracks.active.is_none() {
                                    self.tracks.active = Some(id);
                                }
                                self.track_sel = Some(id);
                                self.new_track.clear();
                                self.tracks_changed();
                            }
                        });
                        ui.add_space(6.0);
                        if self.tracks.list.is_empty() {
                            ui.label(RichText::new(tr("No tracks yet. Give your first layout a name and press Add.")).color(DIM));
                        }
                        egui::ScrollArea::vertical().id_salt("track-list").auto_shrink([false, false]).show(ui, |ui| {
                            let list = self.tracks.list.clone();
                            for t in &list {
                                let on = self.track_sel == Some(t.id);
                                let today = self.tracks.active == Some(t.id);
                                let (r, resp) = ui.allocate_exact_size(Vec2::new(left_w - 40.0, 56.0), Sense::click());
                                let p = ui.painter();
                                let fill = if on {
                                    Color32::from_rgb(44, 50, 66)
                                } else if resp.hovered() {
                                    Color32::from_rgb(38, 43, 57)
                                } else {
                                    Color32::from_rgb(32, 36, 47)
                                };
                                p.rect_filled(r, CornerRadius::same(8), fill);
                                p.rect_filled(Rect::from_min_size(r.min, Vec2::new(6.0, r.height())), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, rgb(t.color));
                                if on {
                                    p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.5_f32, rgb(t.color)), egui::StrokeKind::Inside);
                                }
                                p.text(r.left_top() + Vec2::new(16.0, 17.0), Align2::LEFT_CENTER, &t.name, FontId::proportional(16.0), TEXT);
                                let sub = tr(format!("{:.1} m  ·  {} curves  ·  {}", t.length_m, t.curves, DIFFICULTY[t.difficulty.min(3) as usize]));
                                p.text(r.left_top() + Vec2::new(16.0, 39.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), DIM);
                                if today {
                                    let badge = tr("TODAY");
                                    let g = p.layout_no_wrap(badge, FontId::proportional(11.0), Color32::BLACK);
                                    let b = Rect::from_min_size(Pos2::new(r.right() - g.size().x - 18.0, r.top() + 8.0), g.size() + Vec2::new(10.0, 4.0));
                                    p.rect_filled(b, CornerRadius::same(4), ACCENT);
                                    p.galley(b.min + Vec2::new(5.0, 2.0), g, Color32::BLACK);
                                }
                                if resp.clicked() {
                                    self.track_sel = Some(t.id);
                                    self.track_del = false;
                                }
                                ui.add_space(4.0);
                            }
                        });
                    });
            });
            ui.add_space(14.0);
            // ---- the chosen track
            let w = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                let Some(id) = self.track_sel else {
                    return;
                };
                egui::ScrollArea::vertical().id_salt("track-detail").auto_shrink([false, false]).show(ui, |ui| {
                    self.track_detail(ui, id, w - 16.0);
                });
            });
        });
    }

    fn track_detail(&mut self, ui: &mut egui::Ui, id: u64, w: f32) {
        let ctx = ui.ctx().clone();
        let tex = self.track_texture(&ctx, id);
        let Some(mut t) = self.tracks.get(id).cloned() else { return };
        let before = t.clone();
        let mut photo_click = false;
        let mut delete = false;
        let edit_w = (w * 0.56).floor();
        let rec_w = w - edit_w - 14.0;
        ui.horizontal_top(|ui| {
            // ---- details
            ui.vertical(|ui| {
            egui::Frame::new()
                .fill(PANEL)
                .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(edit_w - 28.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut t.name).font(FontId::proportional(20.0)).desired_width(edit_w - 230.0));
                        let today = self.tracks.active == Some(id);
                        if today {
                            ui.label(RichText::new(tr("✔ Today's track")).color(GOOD).strong());
                        } else if ui.button(tr("🏁 Drive here today")).on_hover_text(tr("Every new session is saved with this track")).clicked() {
                            self.tracks.active = Some(id);
                            self.tracks_changed();
                        }
                    });
                    ui.add_space(8.0);
                    // photo (click to change)
                    let ph_w = (edit_w - 28.0).min(420.0);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(ph_w, ph_w * 0.42), Sense::click());
                    match &tex {
                        Some(tx) => {
                            let size = tx.size_vec2();
                            let scale = (r.width() / size.x).max(r.height() / size.y);
                            let uv_w = (r.width() / (size.x * scale)).min(1.0);
                            let uv_h = (r.height() / (size.y * scale)).min(1.0);
                            let uv = Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(uv_w, uv_h));
                            ui.painter().with_clip_rect(r).image(tx.id(), r, uv, Color32::WHITE);
                        }
                        None => {
                            ui.painter().rect_filled(r, CornerRadius::same(8), Color32::from_rgb(30, 34, 45));
                            paint_track_sketch(ui.painter(), r.shrink(18.0), rgb(t.color), t.lanes);
                            ui.painter().text(r.center_bottom() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, tr("Click to add a photo of the track"), FontId::proportional(12.0), DIM);
                        }
                    }
                    if resp.on_hover_text(tr("Import a photo of this track")).clicked() {
                        photo_click = true;
                    }
                    if t.photo.is_some() && ui.small_button(tr("Remove the photo")).clicked() {
                        t.photo = None;
                    }
                    ui.add_space(8.0);
                    card_head(ui, "DETAILS");
                    egui::Grid::new("track-grid").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                        ui.label(tr("Length of one lap"));
                        ui.add(egui::DragValue::new(&mut t.length_m).range(0.5..=500.0).speed(0.05).fixed_decimals(1).suffix(" m"))
                            .on_hover_text(tr("Measured along the lane, in metres"));
                        ui.end_row();
                        ui.label(tr("Lanes"));
                        ui.add(egui::DragValue::new(&mut t.lanes).range(1..=8));
                        ui.end_row();
                        ui.label(tr("Curves"));
                        ui.add(egui::DragValue::new(&mut t.curves).range(0..=200));
                        ui.end_row();
                        ui.label(tr("Lane changes"));
                        ui.add(egui::DragValue::new(&mut t.lane_changes).range(0..=50));
                        ui.end_row();
                        ui.label(tr("Extras"));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut t.pit_lane, tr("Pit lane"));
                            ui.checkbox(&mut t.bridge, tr("Bridge / crossing"));
                        });
                        ui.end_row();
                        ui.label(tr("Difficulty"));
                        ui.horizontal(|ui| {
                            for (k, name) in DIFFICULTY.iter().enumerate() {
                                ui.selectable_value(&mut t.difficulty, k as u8, tr(name));
                            }
                        });
                        ui.end_row();
                        ui.label(tr("Where"));
                        ui.add(egui::TextEdit::singleline(&mut t.place).hint_text(tr("e.g. basement, living room")).desired_width(edit_w - 200.0));
                        ui.end_row();
                        ui.label(tr("Colour"));
                        ui.horizontal(|ui| {
                            for c in TRACK_COLORS {
                                let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                ui.painter().circle_filled(r.center(), 9.0, rgb(c));
                                if t.color == c {
                                    ui.painter().circle_stroke(r.center(), 11.0, Stroke::new(2.0_f32, TEXT));
                                }
                                if resp.clicked() {
                                    t.color = c;
                                }
                            }
                        });
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new(tr("Notes")).strong());
                    ui.add(
                        egui::TextEdit::multiline(&mut t.notes)
                            .hint_text(tr("Anything worth knowing: tricky corners, how it is set up, which pieces are used…"))
                            .desired_rows(4)
                            .desired_width(edit_w - 28.0),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if self.track_del {
                            if ui.button(RichText::new(tr("Really delete")).color(BAD)).clicked() {
                                delete = true;
                            }
                            if ui.button(tr("Keep")).clicked() {
                                self.track_del = false;
                            }
                        } else if ui.small_button(tr("🗑 Delete this track")).on_hover_text(tr("Saved sessions keep the track's name")).clicked() {
                            self.track_del = true;
                        }
                    });
                });
            });
            ui.add_space(14.0);
            // ---- records on this track
            ui.vertical(|ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(rec_w - 28.0);
                        self.track_records(ui, &t, rec_w - 28.0);
                    });
            });
        });
        if delete {
            self.tracks.remove(id);
            self.track_del = false;
            self.track_sel = None;
            self.tracks_changed();
            return;
        }
        if t != before {
            if let Some(slot) = self.tracks.list.iter_mut().find(|x| x.id == id) {
                *slot = t;
            }
            self.tracks_changed();
        }
        if photo_click {
            self.pick_track_photo(id);
        }
    }

    fn track_records(&mut self, ui: &mut egui::Ui, t: &Track, w: f32) {
        card_head(ui, "TRACK RECORD");
        match self.history.track_record(t.id, self.stats_demo) {
            Some((ms, driver, car, date)) => {
                ui.label(RichText::new(fmt_ms(ms)).monospace().size(34.0).color(PURPLE).strong());
                let who = match car {
                    Some(c) => format!("{driver}  ·  {c}"),
                    None => driver,
                };
                ui.label(RichText::new(who).size(16.0));
                ui.label(RichText::new(date).color(DIM));
                if let (Some(v), Some(sv)) = (t.kmh(ms), t.scale_kmh(ms)) {
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr(format!("{:.1} km/h on the track  ·  like {:.0} km/h in a real car (1:32)", v, sv))).color(ACCENT));
                }
            }
            None => {
                ui.label(RichText::new(tr("No laps on this track yet. Choose it as today's track and drive a race.")).color(DIM));
            }
        }
        let sessions = self.history.shown(self.stats_demo, Some(t.id));
        let laps: usize = sessions.iter().map(|s| s.total_laps()).sum();
        ui.add_space(8.0);
        ui.label(RichText::new(tr(format!("{} sessions  ·  {} laps driven  ·  {:.1} km in total", sessions.len(), laps, laps as f32 * t.length_m / 1000.0))).color(DIM));
        ui.add_space(10.0);
        card_head(ui, "BEST LAP OF EVERY DRIVER");
        let rows = self.history.totals(self.stats_demo, false, Some(t.id));
        if rows.is_empty() {
            ui.label(RichText::new(tr("Nobody has driven here yet.")).color(DIM));
            return;
        }
        egui::Grid::new(("track-drivers", t.id)).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
            for (k, r) in rows.iter().take(8).enumerate() {
                let medal = match k {
                    0 => Color32::from_rgb(255, 196, 0),
                    1 => Color32::from_rgb(196, 202, 214),
                    2 => Color32::from_rgb(205, 127, 50),
                    _ => DIM,
                };
                ui.label(RichText::new(format!("{}", k + 1)).color(medal).strong());
                ui.horizontal(|ui| {
                    let (b, _) = ui.allocate_exact_size(Vec2::new(5.0, 16.0), Sense::hover());
                    ui.painter().rect_filled(b, CornerRadius::same(2), Color32::from_rgb(r.color[0], r.color[1], r.color[2]));
                    ui.label(RichText::new(&r.name).strong());
                });
                match &r.best {
                    Some((ms, _, _)) => {
                        ui.label(RichText::new(fmt_ms(*ms)).monospace().color(if k == 0 { PURPLE } else { TEXT }));
                        ui.label(RichText::new(t.kmh(*ms).map(|v| format!("{v:.1} km/h")).unwrap_or_default()).color(DIM));
                    }
                    None => {
                        ui.label("–");
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
        let _ = w;
    }
}

/// A simple drawn track (an oval with lanes) when there is no photo.
fn paint_track_sketch(p: &egui::Painter, r: Rect, color: Color32, lanes: u8) {
    let lanes = lanes.clamp(1, 4) as usize;
    let tarmac = Color32::from_rgb(52, 56, 66);
    let h = r.height();
    let rad = h / 2.0;
    // the road
    p.rect_filled(r, CornerRadius::same(rad.min(120.0) as u8), tarmac);
    let inner = r.shrink(h * 0.28);
    p.rect_filled(inner, CornerRadius::same((inner.height() / 2.0).min(120.0) as u8), Color32::from_rgb(30, 34, 45));
    // lane lines
    for k in 1..lanes {
        let f = k as f32 / lanes as f32;
        let lr = r.shrink(h * 0.28 * f);
        p.rect_stroke(lr, CornerRadius::same((lr.height() / 2.0).min(120.0) as u8), Stroke::new(1.0_f32, Color32::from_gray(120)), egui::StrokeKind::Middle);
    }
    // kerbs in the track colour
    p.rect_stroke(r, CornerRadius::same(rad.min(120.0) as u8), Stroke::new(3.0_f32, color), egui::StrokeKind::Inside);
    // start / finish line
    let x = r.center().x;
    let sq = (h * 0.28 / 4.0).max(2.0);
    for row in 0..4 {
        for col in 0..2 {
            let c = if (row + col) % 2 == 0 { Color32::WHITE } else { Color32::BLACK };
            p.rect_filled(Rect::from_min_size(Pos2::new(x + col as f32 * sq, r.bottom() - (row + 1) as f32 * sq), Vec2::splat(sq)), 0.0, c);
        }
    }
}
