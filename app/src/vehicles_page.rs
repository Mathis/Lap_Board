//! The Vehicles page: every car with photo, name, brand, owner, colour and
//! notes – plus what it is set up with and its best lap.

use super::*;
use crate::garage::CarModel;

/// Brands to pick from quickly (any other name can be typed).
const BRANDS: [&str; 16] = [
    "Audi", "BMW", "Chevrolet", "Dodge", "Ferrari", "Ford", "Lamborghini", "McLaren", "Mercedes-AMG", "Mini", "Nissan", "Porsche", "Subaru", "Toyota",
    "Volkswagen", "Aston Martin",
];

impl App {
    pub(crate) fn vehicles_page(&mut self, ui: &mut egui::Ui) {
        page_header(ui, Page::Vehicles, "Vehicles", "Your cars with brand, owner and photo. Tap a car to edit it.");
        ui.add_space(8.0);
        let ctx = ui.ctx().clone();
        if self.vehicle_sel.is_none_or(|k| k >= self.garage.cars.len()) {
            self.vehicle_sel = (!self.garage.cars.is_empty()).then_some(0);
        }
        let height = ui.available_height();
        let left_w = 360.0;
        let mut changed = false;
        ui.horizontal_top(|ui| {
            // ---------------- list of cars
            ui.allocate_ui_with_layout(Vec2::new(left_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(left_w - 24.0);
                        ui.set_min_height(height - 26.0);
                        card_head(ui, "CARS");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.new_car).hint_text(tr("Name of the car")).desired_width(left_w - 150.0));
                            if ui.add_enabled(!self.new_car.trim().is_empty(), egui::Button::new(tr("+ Add"))).clicked() {
                                let color = CAR_COLORS[self.garage.cars.len() % 6];
                                self.garage.cars.push(CarModel::new(self.new_car.trim(), color));
                                self.new_car.clear();
                                self.vehicle_sel = Some(self.garage.cars.len() - 1);
                                changed = true;
                            }
                        });
                        ui.add_space(6.0);
                        search_box(ui, &mut self.find_vehicle, "Search name, brand, owner…", left_w - 30.0);
                        ui.add_space(6.0);
                        if self.garage.cars.is_empty() {
                            ui.label(RichText::new(tr("No cars yet.")).color(DIM));
                        }
                        let hits: Vec<usize> = (0..self.garage.cars.len())
                            .filter(|&k| {
                                let c = &self.garage.cars[k];
                                search_hit(&self.find_vehicle, &[&c.name, &c.brand, &c.owner, &c.notes])
                            })
                            .collect();
                        // the car being edited is hidden by the search: show the first one found instead
                        if let Some(&first) = hits.first() {
                            if self.vehicle_sel.is_none_or(|s| !hits.contains(&s)) {
                                self.vehicle_sel = Some(first);
                                self.vehicle_del = false;
                            }
                        }
                        if hits.is_empty() && !self.garage.cars.is_empty() {
                            ui.label(RichText::new(tr(format!("No car matches \"{}\".", self.find_vehicle.trim()))).color(DIM));
                        }
                        let thumbs: Vec<_> = (0..self.garage.cars.len()).map(|k| self.model_texture(&ctx, k)).collect();
                        egui::ScrollArea::vertical().id_salt("vehicle-list").auto_shrink([false, false]).show(ui, |ui| {
                            for k in hits {
                                let c = &self.garage.cars[k];
                                let on = self.vehicle_sel == Some(k);
                                let (r, resp) = ui.allocate_exact_size(Vec2::new(left_w - 44.0, 66.0), Sense::click());
                                let fill = if on {
                                    Color32::from_rgb(44, 50, 66)
                                } else if resp.hovered() {
                                    Color32::from_rgb(38, 43, 57)
                                } else {
                                    Color32::from_rgb(32, 36, 47)
                                };
                                ui.painter().rect_filled(r, CornerRadius::same(8), fill);
                                if on {
                                    ui.painter().rect_stroke(r, CornerRadius::same(8), Stroke::new(1.5_f32, c.color), egui::StrokeKind::Inside);
                                }
                                let photo = Rect::from_min_size(r.min + Vec2::splat(6.0), Vec2::new(54.0 * 1.55, 54.0));
                                paint_photo(ui, photo, thumbs[k].as_ref(), c.color, 6);
                                let x = photo.right() + 10.0;
                                ui.painter().text(Pos2::new(x, r.top() + 18.0), Align2::LEFT_CENTER, &c.name, FontId::proportional(16.0), TEXT);
                                let brand = if c.brand.is_empty() { "–".to_string() } else { c.brand.clone() };
                                ui.painter().text(Pos2::new(x, r.top() + 37.0), Align2::LEFT_CENTER, brand, FontId::proportional(12.5), c.color);
                                if !c.owner.is_empty() {
                                    ui.painter().text(Pos2::new(x, r.top() + 54.0), Align2::LEFT_CENTER, format!("👤 {}", c.owner), FontId::proportional(12.0), DIM);
                                }
                                if let Some(s) = self.garage.slot_car.iter().take(6).position(|s| *s == Some(k)) {
                                    let b = Rect::from_min_size(Pos2::new(r.right() - 28.0, r.top() + 8.0), Vec2::splat(20.0));
                                    let sc = self.color_of(s);
                                    ui.painter().rect_filled(b, CornerRadius::same(4), sc);
                                    ui.painter().text(b.center(), Align2::CENTER_CENTER, format!("{}", s + 1), FontId::proportional(12.0), ink_on(sc));
                                }
                                if resp.clicked() {
                                    self.vehicle_sel = Some(k);
                                    self.vehicle_del = false;
                                }
                                ui.add_space(4.0);
                            }
                        });
                    });
            });
            ui.add_space(14.0);
            // ---------------- the chosen car
            let w = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                if let Some(k) = self.vehicle_sel {
                    egui::ScrollArea::vertical().id_salt("vehicle-detail").auto_shrink([false, false]).show(ui, |ui| {
                        changed |= self.vehicle_detail(ui, &ctx, k, w - 16.0);
                    });
                }
            });
        });
        if changed {
            self.garage_changed();
        }
    }

    /// Edit one car. Returns true when something changed.
    fn vehicle_detail(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, k: usize, w: f32) -> bool {
        let mut changed = false;
        let mut pick_photo = false;
        let mut delete = false;
        let tex = self.model_texture(ctx, k);
        let drivers = self.garage.drivers.clone();
        let slot = self.garage.slot_car.iter().take(6).position(|s| *s == Some(k));
        let best = self.history.totals(true, true, None).into_iter().find(|t| Some(&t.name) == self.garage.cars.get(k).map(|c| &c.name));
        let edit_w = (w * 0.58).floor();
        let info_w = w - edit_w - 14.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(edit_w - 28.0);
                        let c = &mut self.garage.cars[k];
                        // photo (click to change)
                        let ph_w = (edit_w - 28.0).min(360.0);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ph_w, ph_w / 1.55), Sense::click());
                        paint_photo(ui, r, tex.as_ref(), c.color, 10);
                        if c.photo.is_none() {
                            ui.painter().text(r.center_bottom() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, tr("Click to add a photo"), FontId::proportional(12.0), DIM);
                        }
                        if resp.on_hover_text(tr("Import a photo of this car")).clicked() {
                            pick_photo = true;
                        }
                        if c.photo.is_some() && ui.small_button(tr("Remove the photo")).clicked() {
                            c.photo = None;
                            changed = true;
                        }
                        ui.add_space(8.0);
                        card_head(ui, "DETAILS");
                        egui::Grid::new(("vehicle-grid", k)).num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                            ui.label(tr("Name"));
                            changed |= ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(edit_w - 170.0)).changed();
                            ui.end_row();
                            ui.label(tr("Brand"));
                            ui.horizontal(|ui| {
                                changed |= ui.add(egui::TextEdit::singleline(&mut c.brand).hint_text(tr("e.g. Porsche")).desired_width(edit_w - 230.0)).changed();
                                egui::ComboBox::from_id_salt(("brand", k)).width(30.0).selected_text("").show_ui(ui, |ui| {
                                    for b in BRANDS {
                                        if ui.selectable_label(c.brand == b, b).clicked() {
                                            c.brand = b.to_string();
                                            changed = true;
                                        }
                                    }
                                });
                            });
                            ui.end_row();
                            ui.label(tr("Owner"));
                            ui.horizontal(|ui| {
                                changed |= ui.add(egui::TextEdit::singleline(&mut c.owner).hint_text(tr("Who it belongs to")).desired_width(edit_w - 230.0)).changed();
                                egui::ComboBox::from_id_salt(("owner", k)).width(30.0).selected_text("").show_ui(ui, |ui| {
                                    for d in &drivers {
                                        if ui.selectable_label(&c.owner == d, d).clicked() {
                                            c.owner = d.clone();
                                            changed = true;
                                        }
                                    }
                                });
                            });
                            ui.end_row();
                            ui.label(tr("Colour"));
                            changed |= ui.color_edit_button_srgba(&mut c.color).changed();
                            ui.end_row();
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new(tr("Notes")).strong());
                        changed |= ui
                            .add(egui::TextEdit::multiline(&mut c.notes).hint_text(tr("e.g. new tyres in May, magnet removed, scale 1:32…")).desired_rows(3).desired_width(edit_w - 28.0))
                            .changed();
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if self.vehicle_del {
                                if ui.button(RichText::new(tr("Really delete")).color(BAD)).clicked() {
                                    delete = true;
                                }
                                if ui.button(tr("Keep")).clicked() {
                                    self.vehicle_del = false;
                                }
                            } else if ui.small_button(tr("🗑 Delete this car")).clicked() {
                                self.vehicle_del = true;
                            }
                        });
                    });
            });
            ui.add_space(14.0);
            // ---- what it is set up with, and how fast it was
            ui.vertical(|ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(info_w - 28.0);
                        let c = &self.garage.cars[k];
                        card_head(ui, "ON THE TRACK");
                        match slot {
                            Some(s) => {
                                let driver = self.garage.driver_of(s).map(|d| d.to_string()).unwrap_or_else(|| tr("– no driver –"));
                                ui.label(RichText::new(tr(format!("Controller {} · {}", s + 1, driver))).size(16.0).strong());
                            }
                            None => {
                                ui.label(RichText::new(tr("Not on a controller – assign it on the Assign page.")).color(DIM));
                            }
                        }
                        ui.add_space(8.0);
                        card_head(ui, "TUNING");
                        for (label, v, col) in [
                            ("Engine power", c.tune.speed, Color32::from_rgb(235, 80, 60)),
                            ("Brake", c.tune.brake, Color32::from_rgb(70, 150, 255)),
                            ("Fuel tank", c.tune.fuel, Color32::from_rgb(255, 170, 40)),
                        ] {
                            ui.horizontal(|ui| {
                                ui.add_sized([96.0, 18.0], egui::Label::new(tr(label)));
                                let (r, _) = ui.allocate_exact_size(Vec2::new((info_w - 190.0).max(60.0), 10.0), Sense::hover());
                                ui.painter().rect_filled(r, CornerRadius::same(5), Color32::from_rgb(44, 48, 60));
                                ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * v as f32 / 15.0, r.height())), CornerRadius::same(5), col);
                                ui.label(RichText::new(format!("{v}")).monospace());
                            });
                        }
                        ui.add_space(8.0);
                        card_head(ui, "RECORD");
                        match best.as_ref().and_then(|t| t.best.clone().map(|b| (t, b))) {
                            Some((t, (ms, by, when))) => {
                                ui.label(RichText::new(fmt_ms(ms)).monospace().size(28.0).strong().color(PURPLE));
                                ui.label(RichText::new(tr(format!("by {by} · {when}"))).color(DIM));
                                ui.label(RichText::new(tr(format!("{} sessions  ·  {} laps driven", t.sessions, t.laps))).color(DIM));
                            }
                            None => {
                                ui.label(RichText::new(tr("No laps with this car yet.")).color(DIM));
                            }
                        }
                    });
            });
        });
        if pick_photo {
            self.pick_photo(k);
        }
        if delete {
            self.garage.remove_car(k);
            self.vehicle_sel = None;
            self.vehicle_del = false;
            changed = true;
        }
        changed
    }
}
