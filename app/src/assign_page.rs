//! The Assign page: put drivers and cars on the six controllers with
//! pictures. Drag a car photo or a driver onto a controller – or tap a
//! controller first and then a car or driver.

use super::*;

/// What is being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    Car(usize),
    Driver(usize),
}

impl App {
    /// Put car `k` (or no car) on controller `slot`; a car can only be on one controller.
    pub(crate) fn assign_car(&mut self, slot: usize, k: Option<usize>) {
        if let Some(k) = k {
            for s in self.garage.slot_car.iter_mut() {
                if *s == Some(k) {
                    *s = None;
                }
            }
        }
        self.garage.slot_car[slot] = k;
        self.garage_changed();
    }

    /// Put driver `k` (or nobody) on controller `slot`; a driver can only be on one controller.
    pub(crate) fn assign_driver(&mut self, slot: usize, k: Option<usize>) {
        if let Some(k) = k {
            for s in self.garage.slot_driver.iter_mut() {
                if *s == Some(k) {
                    *s = None;
                }
            }
        }
        self.garage.slot_driver[slot] = k;
        self.garage_changed();
    }

    pub(crate) fn assign_page(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            Page::Assign,
            "Assign",
            "Drag a car or a driver onto a controller – or tap a controller and then a picture.",
        );
        ui.add_space(8.0);
        let ctx = ui.ctx().clone();
        let total = ui.available_width();
        let height = ui.available_height();
        let side_w = (total * 0.30).clamp(290.0, 440.0);
        // a narrow column next to it: the cars of whoever is on the chosen controller
        let owned_w = (total * 0.17).clamp(190.0, 260.0);
        let grid_w = total - side_w - owned_w - 32.0 - 5.0 * ui.spacing().item_spacing.x;
        let mut drop: Option<(usize, Drag)> = None;
        let mut clear: Option<(usize, bool)> = None;
        ui.horizontal_top(|ui| {
            // ---------------- the six controllers
            ui.allocate_ui_with_layout(Vec2::new(grid_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                let gap = 12.0;
                // compact cards: not wider than 240 px
                let cw = ((grid_w - 2.0 * gap) / 3.0).floor().min(240.0);
                let ch = ((height - gap) / 2.0).min(cw * 0.86).max(160.0);
                for row in 0..2 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for col in 0..3 {
                            let i = row * 3 + col;
                            if let Some(d) = self.slot_card(ui, &ctx, i, Vec2::new(cw, ch), &mut clear) {
                                drop = Some((i, d));
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            });
            ui.add_space(16.0);
            // ---------------- cars and drivers to choose from
            ui.allocate_ui_with_layout(Vec2::new(side_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(side_w - 24.0);
                        ui.set_min_height(height - 26.0);
                        egui::ScrollArea::vertical().id_salt("assign-side").auto_shrink([false, false]).show(ui, |ui| {
                            if let Some(d) = self.gallery(ui, &ctx, side_w - 40.0) {
                                drop = Some((self.assign_sel, d));
                            }
                        });
                    });
            });
            ui.add_space(16.0);
            // ---------------- the cars that belong to the driver on the chosen controller
            ui.allocate_ui_with_layout(Vec2::new(owned_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(owned_w - 24.0);
                        ui.set_min_height(height - 26.0);
                        egui::ScrollArea::vertical().id_salt("assign-owned").auto_shrink([false, false]).show(ui, |ui| {
                            if let Some(d) = self.owned_cars(ui, &ctx, owned_w - 36.0) {
                                drop = Some((self.assign_sel, d));
                            }
                        });
                    });
            });
        });
        if let Some((slot, d)) = drop {
            match d {
                Drag::Car(k) => self.assign_car(slot, Some(k)),
                Drag::Driver(k) => self.assign_driver(slot, Some(k)),
            }
        }
        if let Some((slot, car)) = clear {
            if car {
                self.assign_car(slot, None);
            } else {
                self.assign_driver(slot, None);
            }
        }
    }

    /// One controller as a big card (also a drop zone). Returns what was dropped on it.
    fn slot_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, i: usize, size: Vec2, clear: &mut Option<(usize, bool)>) -> Option<Drag> {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        let color = self.color_of(i);
        let selected = self.assign_sel == i;
        let hover = resp.dnd_hover_payload::<Drag>().is_some();
        let p = ui.painter().clone();
        p.rect_filled(r, CornerRadius::same(12), PANEL);
        crate::paint_fade(&p, Rect::from_min_size(r.min + Vec2::new(0.0, 4.0), Vec2::new(r.width(), r.height() * 0.5)), color.gamma_multiply(0.18), Color32::TRANSPARENT);
        let edge = if hover {
            Stroke::new(3.0_f32, GOOD)
        } else if selected {
            Stroke::new(2.5_f32, ACCENT)
        } else {
            Stroke::new(1.0_f32, CARD_EDGE)
        };
        p.rect_stroke(r, CornerRadius::same(12), edge, egui::StrokeKind::Inside);
        // controller number
        let badge = Rect::from_min_size(r.min + Vec2::splat(10.0), Vec2::splat(38.0));
        p.rect_filled(badge, CornerRadius::same(8), color);
        p.text(badge.center(), Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(24.0), ink_on(color));
        p.text(Pos2::new(badge.right() + 10.0, badge.top() + 9.0), Align2::LEFT_CENTER, tr("CONTROLLER"), FontId::proportional(11.0), DIM);
        // driver
        let driver = self.garage.driver_of(i).map(|s| s.to_string());
        let dcol = if driver.is_some() { TEXT } else { DIM };
        let dname = driver.clone().unwrap_or_else(|| tr("– no driver –"));
        p.text(Pos2::new(badge.right() + 10.0, badge.top() + 27.0), Align2::LEFT_CENTER, &dname, FontId::proportional(18.0), dcol);
        // the driver's profile picture, left of the button that takes the driver off
        if let (Some(k), Some(name)) = (self.garage.slot_driver[i], driver.as_ref()) {
            if let Some(face) = self.driver_texture(ctx, k) {
                let a = Rect::from_center_size(Pos2::new(r.right() - 58.0, r.top() + 29.0), Vec2::splat(40.0));
                paint_avatar(&p, a, Some(&face), name, color);
            }
        }
        // car picture
        let tex = self.slot_texture(ctx, i);
        let ph_h = (r.height() - 110.0).max(40.0);
        let ph_w = (r.width() - 24.0).min(ph_h * 1.55);
        let photo = Rect::from_center_size(Pos2::new(r.center().x, badge.bottom() + 10.0 + ph_h / 2.0), Vec2::new(ph_w, ph_h));
        let car = self.garage.car_of(i).map(|c| c.name.clone());
        if car.is_some() {
            paint_photo(ui, photo, tex.as_ref(), self.car_color_of(i), 10);
        } else {
            p.rect_stroke(photo, CornerRadius::same(10), Stroke::new(1.5_f32, Color32::from_gray(70)), egui::StrokeKind::Inside);
            p.text(photo.center(), Align2::CENTER_CENTER, tr("Drop a car here"), FontId::proportional(13.0), DIM);
        }
        let cname = car.clone().unwrap_or_else(|| tr("– no car –"));
        p.text(Pos2::new(r.center().x, photo.bottom() + 16.0), Align2::CENTER_CENTER, &cname, FontId::proportional(15.0), if car.is_some() { TEXT } else { DIM });
        // little buttons to take driver or car off again
        let mut over_button = false;
        if driver.is_some() {
            let b = Rect::from_min_size(Pos2::new(r.right() - 34.0, r.top() + 10.0), Vec2::splat(24.0));
            let br = ui.interact(b, ui.id().with(("clear-driver", i)), Sense::click()).on_hover_text(tr("Take the driver off this controller"));
            over_button |= br.hovered();
            p.circle_filled(b.center(), 11.0, if br.hovered() { BAD } else { Color32::from_rgb(50, 54, 66) });
            p.text(b.center(), Align2::CENTER_CENTER, "👤", FontId::proportional(11.0), TEXT);
            if br.clicked() {
                *clear = Some((i, false));
            }
        }
        if car.is_some() {
            let b = Rect::from_min_size(Pos2::new(photo.right() - 26.0, photo.top() + 4.0), Vec2::splat(22.0));
            let br = ui.interact(b, ui.id().with(("clear-car", i)), Sense::click()).on_hover_text(tr("Take the car off this controller"));
            over_button |= br.hovered();
            p.circle_filled(b.center(), 10.0, if br.hovered() { BAD } else { Color32::from_black_alpha(160) });
            p.text(b.center(), Align2::CENTER_CENTER, "✖", FontId::proportional(11.0), Color32::WHITE);
            if br.clicked() {
                *clear = Some((i, true));
            }
        }
        if resp.clicked() && !over_button {
            self.assign_sel = i;
        }
        resp.dnd_release_payload::<Drag>().map(|d| *d)
    }

    /// The cars that belong to the driver on the chosen controller (their owner on the
    /// Vehicles page). Tap or drag one to put it on a controller.
    fn owned_cars(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, w: f32) -> Option<Drag> {
        let mut picked = None;
        let sel = self.assign_sel;
        card_head(ui, "OWN CARS");
        let Some(name) = self.garage.driver_of(sel).map(|s| s.to_string()) else {
            ui.add(egui::Label::new(RichText::new(tr(format!("No driver on controller {}. Put a driver on it to see their cars.", sel + 1))).size(12.5).color(DIM)).wrap());
            return None;
        };
        let face = self.garage.slot_driver[sel].and_then(|k| self.driver_texture(ctx, k));
        ui.horizontal(|ui| {
            let color = self.color_of(sel);
            car_badge(ui, sel, 24.0, color);
            if let Some(face) = &face {
                let (a, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                paint_avatar(ui.painter(), a, Some(face), &name, color);
            }
            ui.add(egui::Label::new(RichText::new(&name).size(17.0).strong()).truncate());
        });
        ui.add_space(6.0);
        let person = name.trim().to_lowercase();
        let own: Vec<usize> = (0..self.garage.cars.len()).filter(|&k| self.garage.cars[k].owner.trim().to_lowercase() == person).collect();
        if own.is_empty() {
            ui.add(egui::Label::new(RichText::new(tr("No car belongs to this driver yet. The owner of a car is set on the Vehicles page.")).size(12.5).color(DIM)).wrap());
            ui.add_space(6.0);
            if ui.button(tr("Open Vehicles  ▶")).clicked() {
                self.page = Page::Vehicles;
            }
            return None;
        }
        ui.label(RichText::new(tr(format!("Tap to put it on controller {}", sel + 1))).size(12.0).color(ACCENT));
        ui.add_space(4.0);
        let tw = w.min(190.0);
        for k in own {
            let tex = self.model_texture(ctx, k);
            let car = &self.garage.cars[k];
            let (car_name, brand, color) = (car.name.clone(), car.brand.clone(), car.color);
            let on_slot = self.garage.slot_car.iter().take(6).position(|s| *s == Some(k));
            let resp = ui
                .dnd_drag_source(egui::Id::new(("drag-own", k)), Drag::Car(k), |ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(tw, tw / 1.9 + 38.0), Sense::hover());
                    let photo = Rect::from_min_size(r.min, Vec2::new(tw, tw / 1.9));
                    paint_photo(ui, photo, tex.as_ref(), color, 8);
                    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                    p.text(Pos2::new(r.left() + 4.0, photo.bottom() + 11.0), Align2::LEFT_CENTER, &car_name, FontId::proportional(14.0), TEXT);
                    p.text(Pos2::new(r.left() + 4.0, photo.bottom() + 28.0), Align2::LEFT_CENTER, &brand, FontId::proportional(11.5), DIM);
                    if let Some(s) = on_slot {
                        let b = Rect::from_min_size(photo.left_top() + Vec2::splat(4.0), Vec2::splat(22.0));
                        let c = self.color_of(s);
                        p.rect_filled(b, CornerRadius::same(5), c);
                        p.text(b.center(), Align2::CENTER_CENTER, format!("{}", s + 1), FontId::proportional(13.0), ink_on(c));
                    }
                    // the one already on the chosen controller is framed
                    if on_slot == Some(sel) {
                        p.rect_stroke(photo, CornerRadius::same(8), Stroke::new(2.5_f32, ACCENT), egui::StrokeKind::Inside);
                    }
                })
                .response;
            let tap = ui.interact(resp.rect, egui::Id::new(("tap-own", k)), Sense::click()).on_hover_text(tr("Drag onto a controller, or tap"));
            if tap.clicked() {
                picked = Some(Drag::Car(k));
            }
            ui.add_space(8.0);
        }
        picked
    }

    /// Cars (with pictures) and drivers to drag or tap. Returns the one tapped (for the selected controller).
    fn gallery(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, w: f32) -> Option<Drag> {
        let mut picked = None;
        let sel = self.assign_sel;
        ui.label(RichText::new(tr(format!("Tap to put it on controller {}", sel + 1))).color(ACCENT));
        ui.add_space(6.0);
        card_head(ui, "DRIVERS");
        if self.garage.drivers.is_empty() {
            ui.label(RichText::new(tr("No drivers yet.")).color(DIM));
        } else {
            search_box(ui, &mut self.find_assign_driver, "Search drivers…", w.min(320.0));
            ui.add_space(4.0);
        }
        let drivers = self.garage.drivers.clone();
        let hits: Vec<usize> = (0..drivers.len()).filter(|&k| search_hit(&self.find_assign_driver, &[&drivers[k]])).collect();
        if hits.is_empty() && !drivers.is_empty() {
            ui.label(RichText::new(tr(format!("No driver matches \"{}\".", self.find_assign_driver.trim()))).color(DIM));
        }
        // split the driver chips into rows that fit (drag sources don't wrap by themselves)
        let widths: Vec<f32> = drivers.iter().map(|n| ui.painter().layout_no_wrap(n.clone(), FontId::proportional(15.0), TEXT).size().x + 62.0).collect();
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        let mut used = 0.0;
        for &k in &hits {
            let cw = widths[k];
            if used + cw > w && !rows.last().unwrap().is_empty() {
                rows.push(Vec::new());
                used = 0.0;
            }
            rows.last_mut().unwrap().push(k);
            used += cw + 8.0;
        }
        let faces: Vec<_> = (0..drivers.len()).map(|k| self.driver_texture(ctx, k)).collect();
        for row in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for k in row {
                let name = &drivers[k];
                let on_slot = self.garage.slot_driver.iter().take(6).position(|s| *s == Some(k));
                let c = self.garage.driver_color(k).unwrap_or(Color32::from_rgb(70, 76, 92));
                let text_w = widths[k] - 62.0;
                let resp = ui
                    .dnd_drag_source(egui::Id::new(("drag-driver", k)), Drag::Driver(k), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(text_w + 62.0, 36.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, CornerRadius::same(18), Color32::from_rgb(36, 40, 52));
                        match &faces[k] {
                            Some(face) => paint_avatar(p, Rect::from_center_size(Pos2::new(r.left() + 18.0, r.center().y), Vec2::splat(30.0)), Some(face), name, c),
                            None => {
                                p.circle_filled(Pos2::new(r.left() + 18.0, r.center().y), 11.0, c);
                                p.text(Pos2::new(r.left() + 18.0, r.center().y), Align2::CENTER_CENTER, "👤", FontId::proportional(11.0), ink_on(c));
                            }
                        }
                        p.text(Pos2::new(r.left() + 36.0, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(15.0), TEXT);
                        if let Some(s) = on_slot {
                            let b = Rect::from_center_size(Pos2::new(r.right() - 14.0, r.center().y), Vec2::splat(18.0));
                            let sc = self.color_of(s);
                            p.rect_filled(b, CornerRadius::same(4), sc);
                            p.text(b.center(), Align2::CENTER_CENTER, format!("{}", s + 1), FontId::proportional(11.0), ink_on(sc));
                        }
                    })
                    .response;
                let tap = ui.interact(resp.rect, egui::Id::new(("tap-driver", k)), Sense::click()).on_hover_text(tr("Drag onto a controller, or tap"));
                if tap.clicked() {
                    picked = Some(Drag::Driver(k));
                }
            }
        });
        ui.add_space(6.0);
        }
        card_head(ui, "CARS");
        if self.garage.cars.is_empty() {
            ui.label(RichText::new(tr("No cars yet. Add them on the Vehicles page.")).color(DIM));
        } else {
            search_box(ui, &mut self.find_assign_car, "Search name, brand, owner…", w.min(320.0));
            ui.add_space(4.0);
        }
        let cols = 3;
        let tw = ((w - 10.0) / cols as f32).floor();
        let th = tw / 1.55 + 26.0;
        let thumbs: Vec<_> = (0..self.garage.cars.len()).map(|k| self.model_texture(ctx, k)).collect();
        let cars: Vec<(String, Color32)> = self.garage.cars.iter().map(|c| (c.name.clone(), c.color)).collect();
        let car_hits: Vec<usize> = (0..cars.len())
            .filter(|&k| {
                let c = &self.garage.cars[k];
                search_hit(&self.find_assign_car, &[&c.name, &c.brand, &c.owner])
            })
            .collect();
        if car_hits.is_empty() && !cars.is_empty() {
            ui.label(RichText::new(tr(format!("No car matches \"{}\".", self.find_assign_car.trim()))).color(DIM));
        }
        for chunk in car_hits.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for &k in chunk {
                    let on_slot = self.garage.slot_car.iter().take(6).position(|s| *s == Some(k));
                    let resp = ui
                        .dnd_drag_source(egui::Id::new(("drag-car", k)), Drag::Car(k), |ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(tw, th), Sense::hover());
                            let photo = Rect::from_min_size(r.min, Vec2::new(tw, tw / 1.55));
                            paint_photo(ui, photo, thumbs[k].as_ref(), cars[k].1, 8);
                            ui.painter().text(Pos2::new(r.left() + 4.0, photo.bottom() + 13.0), Align2::LEFT_CENTER, &cars[k].0, FontId::proportional(13.5), TEXT);
                            if let Some(s) = on_slot {
                                let b = Rect::from_min_size(photo.left_top() + Vec2::splat(4.0), Vec2::splat(22.0));
                                let c = self.color_of(s);
                                ui.painter().rect_filled(b, CornerRadius::same(5), c);
                                ui.painter().text(b.center(), Align2::CENTER_CENTER, format!("{}", s + 1), FontId::proportional(13.0), ink_on(c));
                            }
                        })
                        .response;
                    let resp = ui.interact(resp.rect, egui::Id::new(("tap-car", k)), Sense::click()).on_hover_text(tr("Drag onto a controller, or tap"));
                    if resp.clicked() {
                        picked = Some(Drag::Car(k));
                    }
                }
            });
            ui.add_space(8.0);
        }
        ui.add_space(10.0);
        ui.label(RichText::new(tr("A car or driver can only be on one controller – assigning moves it. Photos are added on the Vehicles page.")).size(12.0).color(DIM));
        picked
    }
}
