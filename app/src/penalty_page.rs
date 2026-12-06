//! Settings page to give penalties to drivers during a session, with an
//! editable penalty catalogue.

use super::*;
use crate::penalties::{Given, Penalty, PenaltyKind};

impl App {
    /// Give penalty `p` to the driver on controller `car`.
    pub(crate) fn give_penalty(&mut self, car: usize, p: &Penalty, reason: &str) {
        let (kind, amount) = self.catalog.effective(p);
        let lap_idx = self.race.apply_penalty(car, kind, amount);
        if let Some(d) = self.demo.as_mut() {
            // Simulated drivers obey: they come into the pits on their next lap.
            match kind {
                PenaltyKind::DriveThrough => d.request_pit(car),
                PenaltyKind::StopAndGo => d.request_stop(car, amount),
                _ => {}
            }
        }
        let g = Given {
            at_s: self.session_start.elapsed().as_secs(),
            car,
            driver: self.race.cars[car].name.clone(),
            name: p.name.clone(),
            kind,
            amount,
            reason: reason.trim().to_string(),
            lap_idx,
            undone: false,
        };
        let msg = format!("Penalty: {}", g.text());
        self.race_log.push(msg.clone());
        self.push_log(msg);
        self.given.push(g);
    }

    /// Pick (or un-pick) penalty `idx`; it is only given after "Confirm".
    fn pick_penalty(&mut self, idx: usize) {
        self.pen_pick = if self.pen_pick == Some(idx) { None } else { Some(idx) };
    }

    /// The confirm step: shows the picked penalty with "Confirm" and "Cancel".
    fn confirm_bar(&mut self, ui: &mut egui::Ui, w: f32, big: bool) {
        let (Some(idx), Some(car)) = (self.pen_pick, self.pen_car) else {
            return;
        };
        let Some(p) = self.catalog.items.get(idx).cloned() else {
            self.pen_pick = None;
            return;
        };
        let (kind, amount) = self.catalog.effective(&p);
        let mut confirm = false;
        let mut cancel = false;
        egui::Frame::new()
            .fill(Color32::from_rgb(52, 44, 16))
            .stroke(Stroke::new(1.0_f32, ACCENT))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(w - 18.0);
                let size = if big { 15.0 } else { 13.0 };
                ui.add(
                    egui::Label::new(
                        RichText::new(tr(format!("{}: {} ({})?", self.race.cars[car].name, p.name, kind.effect(amount)))).size(size).color(TEXT),
                    )
                    .wrap(),
                );
                ui.horizontal(|ui| {
                    let h = if big { 32.0 } else { 26.0 };
                    let b = egui::Button::new(RichText::new(tr("✔ Confirm")).size(size).color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 70));
                    if ui.add(b.min_size(Vec2::new(110.0, h))).on_hover_text(tr("Give this penalty now")).clicked() {
                        confirm = true;
                    }
                    if ui.add(egui::Button::new(RichText::new(tr("✖ Cancel")).size(size)).min_size(Vec2::new(90.0, h))).clicked() {
                        cancel = true;
                    }
                });
            });
        if confirm {
            let reason = std::mem::take(&mut self.pen_reason);
            self.give_penalty(car, &p, &reason);
            self.pen_pick = None;
        } else if cancel {
            self.pen_pick = None;
        }
    }

    pub(crate) fn undo_penalty(&mut self, k: usize) {
        let Some(g) = self.given.get(k).cloned() else { return };
        if g.undone {
            return;
        }
        self.race.revert_penalty(g.car, g.kind, g.amount, g.lap_idx);
        self.given[k].undone = true;
        let msg = format!("Penalty withdrawn: {}", g.text());
        self.race_log.push(msg.clone());
        self.push_log(msg);
    }

    /// Test aid for the screenshot: a few penalties already given.
    pub(crate) fn sample_penalties(&mut self) {
        let items = self.catalog.items.clone();
        if items.len() >= 4 {
            self.give_penalty(1, &items[1], "Started before the lights went out");
            self.give_penalty(2, &items[0], "");
            self.give_penalty(3, &items[3], "Pushed Sam off in turn 2");
            // Alex is already waiting in the box (shows the countdown).
            let c = &mut self.race.cars[3];
            if !c.stop_go.is_empty() {
                c.in_pit = true;
                c.serving_since = Instant::now().checked_sub(std::time::Duration::from_secs(3));
            }
        }
        self.pen_car = Some(0);
        self.pen_pick = Some(1);
    }

    /// Compact penalty panel for the Session page: pick a driver, click a penalty.
    pub(crate) fn quick_penalties(&mut self, ui: &mut egui::Ui, w: f32) {
        let mut cars: Vec<usize> = self.race.standings();
        for i in 0..6 {
            if !cars.contains(&i) && self.garage.slot_driver[i].is_some() {
                cars.push(i);
            }
        }
        if cars.is_empty() {
            ui.label(RichText::new(tr("No drivers yet – assign drivers on the Drivers page or start the demo.")).size(12.5).color(DIM));
            return;
        }
        let gap = ui.spacing().item_spacing.x;
        // 1. driver chips
        let chip_w = ((w - 2.0 * gap) / 3.0).floor();
        for row in cars.chunks(3) {
            ui.horizontal(|ui| {
                for &i in row {
                    let color = self.color_of(i);
                    let on = self.pen_car == Some(i);
                    let car = &self.race.cars[i];
                    let tag = car.penalty_tag();
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(chip_w, 30.0), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(r, CornerRadius::same(6), if on { Color32::from_rgb(70, 56, 10) } else { Color32::from_rgb(34, 38, 50) });
                    if on {
                        p.rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        p.rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0_f32, Color32::from_gray(110)), egui::StrokeKind::Inside);
                    }
                    let badge = Rect::from_min_size(r.min + Vec2::new(5.0, 5.0), Vec2::splat(20.0));
                    p.rect_filled(badge, CornerRadius::same(4), color);
                    p.text(badge.center(), Align2::CENTER_CENTER, tr(format!("{}", i + 1)), FontId::proportional(13.0), ink_on(color));
                    let mut name = car.name.clone();
                    let max = ((chip_w - 36.0) / 8.0) as usize;
                    if name.chars().count() > max.max(3) {
                        name = name.chars().take(max.max(3) - 1).collect::<String>() + "…";
                    }
                    p.text(Pos2::new(badge.right() + 6.0, r.center().y), Align2::LEFT_CENTER, tr(name), FontId::proportional(14.0), TEXT);
                    if tag.is_some() {
                        // a small dot: this driver already has a penalty
                        p.circle_filled(Pos2::new(r.right() - 7.0, r.top() + 7.0), 3.5, if car.dsq { BAD } else { ACCENT });
                    }
                    let resp = match tag {
                        Some(t) => resp.on_hover_text(tr(format!("{}: {t}", car.name))),
                        None => resp,
                    };
                    if resp.clicked() {
                        self.pen_car = if on { None } else { Some(i) };
                    }
                }
            });
        }
        // 2. the penalty buttons
        let enabled = self.pen_car.is_some();
        ui.add_space(2.0);
        let hint = match self.pen_car {
            Some(i) => format!("Penalty for {} – pick one, then confirm:", self.race.cars[i].name),
            None => "Pick a driver, then a penalty, then confirm.".to_string(),
        };
        ui.label(RichText::new(tr(hint)).size(12.5).color(if enabled { TEXT } else { ACCENT }));
        let bw = ((w - gap) / 2.0).floor();
        let items = self.catalog.items.clone();
        let mut give: Option<usize> = None;
        for (row_k, row) in items.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                for (k, p) in row.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(bw, 38.0), if enabled { Sense::click() } else { Sense::hover() });
                    let painter = ui.painter();
                    let (kind, amount) = self.catalog.effective(p);
                    let accent = match kind {
                        PenaltyKind::Warning => ACCENT,
                        PenaltyKind::Disqualify => BAD,
                        PenaltyKind::DeleteBestLap => PURPLE,
                        PenaltyKind::DriveThrough | PenaltyKind::StopAndGo => Color32::from_rgb(70, 150, 255),
                        _ => Color32::from_rgb(235, 110, 60),
                    };
                    let picked = enabled && self.pen_pick == Some(row_k * 2 + k);
                    let fill = if picked {
                        Color32::from_rgb(70, 56, 10)
                    } else if enabled && resp.hovered() {
                        Color32::from_rgb(48, 53, 70)
                    } else {
                        Color32::from_rgb(34, 38, 50)
                    };
                    painter.rect_filled(r, CornerRadius::same(6), fill);
                    painter.rect_filled(Rect::from_min_size(r.min, Vec2::new(4.0, r.height())), CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, accent);
                    if picked {
                        painter.rect_stroke(r, CornerRadius::same(6), Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
                    }
                    let alpha = if enabled { 1.0 } else { 0.45 };
                    let clip = painter.with_clip_rect(r.shrink(2.0));
                    clip.text(Pos2::new(r.left() + 11.0, r.top() + 12.0), Align2::LEFT_CENTER, tr(&p.name), FontId::proportional(14.0), TEXT.gamma_multiply(alpha));
                    clip.text(Pos2::new(r.left() + 11.0, r.top() + 28.0), Align2::LEFT_CENTER, tr(kind.effect(amount)), FontId::proportional(11.5), accent.gamma_multiply(alpha));
                    if resp.clicked() {
                        give = Some(row_k * 2 + k);
                    }
                }
            });
        }
        if let (Some(idx), Some(_)) = (give, self.pen_car) {
            self.pick_penalty(idx);
        }
        ui.add_space(2.0);
        self.confirm_bar(ui, w, false);
        // 3. the last penalty, with undo, and a way to the full page
        ui.add_space(2.0);
        let last = self.given.iter().enumerate().rev().find(|(_, g)| !g.undone).map(|(k, g)| (k, g.text()));
        let mut undo = None;
        let open = self.given.iter().filter(|g| !g.undone).count();
        ui.horizontal(|ui| {
            if let Some((k, text)) = &last {
                if ui.small_button(tr("Undo")).on_hover_text(tr("Take the last penalty back")).clicked() {
                    undo = Some(*k);
                }
                ui.add(egui::Label::new(RichText::new(tr(format!("Last: {text}"))).size(12.0).color(DIM)).truncate());
            } else {
                ui.label(RichText::new(tr("No penalties yet.")).size(12.0).color(DIM));
            }
        });
        if let Some(k) = undo {
            self.undo_penalty(k);
        }
        if ui.small_button(tr(format!("⚖ All penalties ({open}) & catalogue…"))).on_hover_text(tr("Reasons, stop & go status and editing the list")).clicked() {
            self.page = Page::Penalties;
        }
    }

    pub(crate) fn penalties_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            page_title(ui, Page::Penalties, "Penalties");
            ui.add_space(12.0);
            ui.label(RichText::new(tr("Pick a driver and a penalty, then press Confirm. It counts in the standings right away and shows on the session screen.")).color(DIM));
        });
        ui.horizontal(|ui| {
            let r = ui.checkbox(&mut self.catalog.serve_in_box, tr("Time penalties are served in the box (stop & go)")).on_hover_text(
                "The driver drives into the pit lane on their own and waits there until the time is up. \
                 Leaving early does not count. Not served by the finish = the time is added to the race time.",
            );
            if r.changed() && self.screenshot.is_none() {
                self.catalog.save();
            }
            // Serving in the box needs the pit lane to report cars (pit lane adapter).
            let pit_lane = self.demo.is_some() || (self.race.has_status && self.race.status.mode & protocol::MODE_PIT_LANE != 0);
            if matches!(self.conn, Conn::Online(_)) && self.race.has_status && !pit_lane {
                ui.label(
                    RichText::new(tr("⚠ Your track doesn't report a pit lane – stop & go can't be checked automatically. Use \"Served\" in the list."))
                        .color(ACCENT),
                );
            }
        });
        ui.add_space(4.0);
        let total = ui.available_width();
        let left_w = (total * 0.58).floor();
        let right_w = total - left_w - 18.0 - ui.spacing().item_spacing.x * 2.0;
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(left_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("pen-left").auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(left_w - 14.0);
                    self.pick_driver_card(ui, left_w - 14.0);
                    ui.add_space(10.0);
                    self.catalog_card(ui, left_w - 14.0);
                });
            });
            ui.add_space(18.0);
            ui.allocate_ui_with_layout(Vec2::new(right_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                self.given_list(ui, right_w);
            });
        });
    }

    fn pick_driver_card(&mut self, ui: &mut egui::Ui, w: f32) {
        let mut cars: Vec<usize> = self.race.standings();
        for i in 0..6 {
            if !cars.contains(&i) && self.garage.slot_driver[i].is_some() {
                cars.push(i);
            }
        }
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            card_head(ui, "1.  WHO GETS THE PENALTY?");
            ui.add_space(6.0);
            if cars.is_empty() {
                ui.label(RichText::new(tr("No drivers yet – assign drivers on the Drivers page or start the demo.")).color(DIM));
                return;
            }
            let chip_w = ((w - 28.0 - 2.0 * 8.0) / 3.0).floor();
            for row in cars.chunks(3) {
                ui.horizontal(|ui| {
                    for &i in row {
                        let color = self.color_of(i);
                        let on = self.pen_car == Some(i);
                        let car = &self.race.cars[i];
                        let tag = car.penalty_tag();
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(chip_w, 46.0), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(r, CornerRadius::same(8), if on { Color32::from_rgb(70, 56, 10) } else { Color32::from_rgb(34, 38, 50) });
                        if on {
                            p.rect_stroke(r, CornerRadius::same(8), Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
                        } else if resp.hovered() {
                            p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0_f32, Color32::from_gray(110)), egui::StrokeKind::Inside);
                        }
                        let badge = Rect::from_min_size(r.min + Vec2::new(10.0, 8.0), Vec2::splat(30.0));
                        p.rect_filled(badge, CornerRadius::same(6), color);
                        p.text(badge.center(), Align2::CENTER_CENTER, tr(format!("{}", i + 1)), FontId::proportional(17.0), ink_on(color));
                        let name_y = if tag.is_some() { r.top() + 15.0 } else { r.center().y };
                        p.text(Pos2::new(badge.right() + 10.0, name_y), Align2::LEFT_CENTER, tr(&car.name), FontId::proportional(17.0), TEXT);
                        if let Some(t) = tag {
                            let col = if car.dsq { BAD } else { ACCENT };
                            p.text(Pos2::new(badge.right() + 10.0, r.top() + 33.0), Align2::LEFT_CENTER, tr(t), FontId::proportional(12.0), col);
                        }
                        if resp.clicked() {
                            self.pen_car = if on { None } else { Some(i) };
                        }
                    }
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                card_head(ui, "2.  REASON");
                ui.add(egui::TextEdit::singleline(&mut self.pen_reason).hint_text(tr("optional, e.g. \"pushed car 3 off in turn 2\"")).desired_width(w - 160.0));
            });
        });
    }

    fn catalog_card(&mut self, ui: &mut egui::Ui, w: f32) {
        let mut give: Option<usize> = None;
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.horizontal(|ui| {
                card_head(ui, "3.  CHOOSE THE PENALTY");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.edit_catalog { "Done editing" } else { "✏ Edit catalogue" };
                    if ui.button(label).clicked() {
                        self.edit_catalog = !self.edit_catalog;
                    }
                });
            });
            ui.add_space(6.0);
            if self.edit_catalog {
                self.catalog_editor(ui, w - 28.0);
                return;
            }
            let enabled = self.pen_car.is_some();
            if !enabled {
                ui.label(RichText::new(tr("Pick a driver first, then a penalty, then confirm.")).color(ACCENT));
            }
            let bw = ((w - 28.0 - 2.0 * 8.0) / 3.0).floor();
            let items = self.catalog.items.clone();
            for (row_k, row) in items.chunks(3).enumerate() {
                ui.horizontal(|ui| {
                    for (k, p) in row.iter().enumerate() {
                        let idx = row_k * 3 + k;
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(bw, 46.0), if enabled { Sense::click() } else { Sense::hover() });
                        let painter = ui.painter();
                        let (kind, amount) = self.catalog.effective(p);
                        let accent = match kind {
                            PenaltyKind::Warning => ACCENT,
                            PenaltyKind::Disqualify => BAD,
                            PenaltyKind::DeleteBestLap => PURPLE,
                            PenaltyKind::DriveThrough | PenaltyKind::StopAndGo => Color32::from_rgb(70, 150, 255),
                            _ => Color32::from_rgb(235, 110, 60),
                        };
                        let picked = enabled && self.pen_pick == Some(idx);
                        let fill = if picked {
                            Color32::from_rgb(70, 56, 10)
                        } else if enabled && resp.hovered() {
                            Color32::from_rgb(48, 53, 70)
                        } else {
                            Color32::from_rgb(34, 38, 50)
                        };
                        painter.rect_filled(r, CornerRadius::same(8), fill);
                        painter.rect_filled(Rect::from_min_size(r.min, Vec2::new(5.0, r.height())), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, accent);
                        if picked {
                            painter.rect_stroke(r, CornerRadius::same(8), Stroke::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
                        }
                        let alpha = if enabled { 1.0 } else { 0.45 };
                        painter.text(Pos2::new(r.left() + 16.0, r.top() + 15.0), Align2::LEFT_CENTER, tr(&p.name), FontId::proportional(16.0), TEXT.gamma_multiply(alpha));
                        painter.text(Pos2::new(r.left() + 16.0, r.top() + 33.0), Align2::LEFT_CENTER, tr(kind.effect(amount)), FontId::proportional(13.0), accent.gamma_multiply(alpha));
                        if resp.clicked() {
                            give = Some(idx);
                        }
                    }
                });
            }
            if let (Some(idx), Some(_)) = (give, self.pen_car) {
                self.pick_penalty(idx);
            }
            ui.add_space(6.0);
            self.confirm_bar(ui, w - 28.0, true);
        });
    }

    fn catalog_editor(&mut self, ui: &mut egui::Ui, w: f32) {
        let mut changed = false;
        let mut remove = None;
        for (k, p) in self.catalog.items.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(w * 0.36)).changed();
                egui::ComboBox::from_id_salt(("pen-kind", k)).width(w * 0.3).selected_text(p.kind.label()).show_ui(ui, |ui| {
                    for kind in PenaltyKind::ALL {
                        changed |= ui.selectable_value(&mut p.kind, kind, kind.label()).changed();
                    }
                });
                if p.kind.uses_amount() {
                    let suffix = if p.kind == PenaltyKind::Laps { " laps" } else { " s" };
                    changed |= ui.add(egui::DragValue::new(&mut p.amount).range(1..=120).suffix(tr(suffix))).changed();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("Remove")).clicked() {
                        remove = Some(k);
                    }
                });
            });
        }
        if let Some(k) = remove {
            self.catalog.items.remove(k);
            changed = true;
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.new_pen.name).hint_text(tr("New penalty, e.g. \"Pit lane speeding\"")).desired_width(w * 0.36));
            egui::ComboBox::from_id_salt("pen-new-kind").width(w * 0.3).selected_text(self.new_pen.kind.label()).show_ui(ui, |ui| {
                for kind in PenaltyKind::ALL {
                    ui.selectable_value(&mut self.new_pen.kind, kind, kind.label());
                }
            });
            if self.new_pen.kind.uses_amount() {
                let suffix = if self.new_pen.kind == PenaltyKind::Laps { " laps" } else { " s" };
                ui.add(egui::DragValue::new(&mut self.new_pen.amount).range(1..=120).suffix(tr(suffix)));
            }
            if ui.add_enabled(!self.new_pen.name.trim().is_empty(), egui::Button::new(tr("+ Add"))).clicked() {
                let mut p = self.new_pen.clone();
                p.name = p.name.trim().to_string();
                if p.amount == 0 {
                    p.amount = 1;
                }
                self.catalog.items.push(p);
                self.new_pen.name.clear();
                changed = true;
            }
        });
        ui.add_space(4.0);
        if ui.small_button(tr("Back to the standard catalogue")).clicked() {
            self.catalog = penalties::Catalog::default_list();
            changed = true;
        }
        if changed && self.screenshot.is_none() {
            self.catalog.save();
        }
    }

    fn given_list(&mut self, ui: &mut egui::Ui, w: f32) {
        let mut undo = None;
        let mut serve: Option<usize> = None;
        let now = Instant::now();
        egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.set_min_height(ui.available_height() - 4.0);
            card_head(ui, "PENALTIES THIS SESSION");
            ui.add_space(6.0);
            if self.given.is_empty() {
                ui.label(RichText::new(tr("No penalties yet. Clean racing so far!")).color(DIM));
                return;
            }
            egui::ScrollArea::vertical().id_salt("pen-given").auto_shrink([false, false]).show(ui, |ui| {
                for (k, g) in self.given.iter().enumerate().rev() {
                    let color = self.color_of(g.car);
                    egui::Frame::new().fill(Color32::from_rgb(32, 36, 47)).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.set_width(w - 70.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(tr(format!("{}:{:02}", g.at_s / 60, g.at_s % 60))).monospace().color(DIM));
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                            ui.painter().rect_filled(r, CornerRadius::same(5), color);
                            ui.painter().text(r.center(), Align2::CENTER_CENTER, tr(format!("{}", g.car + 1)), FontId::proportional(13.0), ink_on(color));
                            let name = RichText::new(tr(&g.driver)).size(16.0).strong();
                            ui.label(if g.undone { name.strikethrough().color(DIM) } else { name });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if g.undone {
                                    ui.label(RichText::new(tr("withdrawn")).size(12.0).color(DIM));
                                } else if ui.small_button(tr("Undo")).on_hover_text(tr("Take this penalty back")).clicked() {
                                    undo = Some(k);
                                }
                            });
                        });
                        let mut line = RichText::new(tr(format!("{}  ·  {}", g.name, g.kind.effect(g.amount)))).size(14.0);
                        line = if g.undone { line.strikethrough().color(DIM) } else { line.color(ACCENT) };
                        ui.label(line);
                        if !g.reason.is_empty() {
                            ui.label(RichText::new(tr(&g.reason)).size(12.5).color(DIM));
                        }
                        if g.kind == PenaltyKind::DriveThrough && !g.undone {
                            let open = self.race.cars[g.car].drive_through > 0;
                            let (t, c) = if open { ("Waiting – must drive through the pit lane", ACCENT) } else { ("✔ Served", GOOD) };
                            ui.label(RichText::new(tr(t)).size(12.0).color(c));
                        }
                        if g.kind == PenaltyKind::StopAndGo && !g.undone {
                            // Which of this car's stop & go penalties is this one?
                            let ordinal = self.given[..k].iter().filter(|o| o.car == g.car && o.kind == PenaltyKind::StopAndGo && !o.undone).count() as u32;
                            let car = &self.race.cars[g.car];
                            let done = car.stop_go_served;
                            let conv = car.stop_go_converted;
                            if ordinal < done {
                                ui.label(RichText::new(tr("✔ Served in the box")).size(12.5).color(GOOD));
                            } else if ordinal < done + conv {
                                ui.label(RichText::new(tr("Not served – added as time at the finish")).size(12.5).color(BAD));
                            } else if let (true, Some(left)) = (ordinal == done + conv, car.stop_go_left(now)) {
                                ui.label(RichText::new(tr(format!("In the box – {} s to wait", left.ceil() as u32))).size(15.0).strong().color(Color32::from_rgb(70, 150, 255)));
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(tr(format!("Waiting – must stop in the pits for {} s", g.amount))).size(12.5).color(ACCENT));
                                    if ordinal == done + conv
                                        && ui.small_button(tr("Served")).on_hover_text(tr("Mark as served by hand (e.g. without pit lane adapter)")).clicked()
                                    {
                                        serve = Some(g.car);
                                    }
                                });
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            });
        });
        if let Some(k) = undo {
            self.undo_penalty(k);
        }
        if let Some(car) = serve {
            if let Some(m) = self.race.serve_stop_go(car) {
                self.race_log.push(m.clone());
                self.push_log(m);
            }
        }
    }
}
