//! Settings page where the session screen is put together and personalised:
//! blocks, standings columns, colours and title, effects, and saved layouts.

use super::*;
use crate::layout::{Layout as ScreenLayout, Place, Size, Theme, ACCENTS};

/// Tabs on the left side of the page.
const TABS: [(&str, &str); 5] = [("📺", "Blocks"), ("☰", "Standings"), ("🎨", "Look"), ("✨", "Effects"), ("💾", "My layouts")];

fn settings_box(ui: &mut egui::Ui, w: f32, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, CARD_EDGE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(w - 24.0);
            card_head(ui, title);
            add(ui);
        });
    ui.add_space(6.0);
}

impl App {
    pub(crate) fn layout_page(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal(|ui| {
            page_title(ui, Page::Layout, "Session screen layout");
            ui.add_space(24.0);
            ui.label(RichText::new(tr("Ready-made:")).color(DIM));
            let presets: [(&str, fn() -> ScreenLayout); 4] = [
                ("Classic", ScreenLayout::classic),
                ("Big screen", ScreenLayout::big_screen),
                ("Race evening", ScreenLayout::race_focus),
                ("Minimal", ScreenLayout::minimal),
            ];
            for (name, make) in presets {
                // a ready-made layout keeps the own logo and background picture
                let mut preset = make();
                preset.logo_file = self.layout.logo_file.clone();
                preset.back_file = self.layout.back_file.clone();
                preset.back_dim = self.layout.back_dim;
                let on = self.layout == preset;
                if ui.selectable_label(on, tr(name)).clicked() {
                    self.layout = preset;
                    changed = true;
                }
            }
            if !self.my_layouts.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new(tr("Mine:")).color(DIM));
                for (name, l) in self.my_layouts.iter().take(4) {
                    let on = self.layout == *l;
                    if ui.selectable_label(on, RichText::new(tr(name)).color(ACCENT)).clicked() {
                        self.layout = l.clone();
                        changed = true;
                    }
                }
            }
        });
        ui.label(
            RichText::new(tr("Everything you change here shows on the session screen right away – see the preview on the right.")).color(DIM),
        );
        ui.add_space(6.0);

        let avail = ui.available_size();
        let list_w = 470.0_f32.min(avail.x * 0.42);
        ui.horizontal_top(|ui| {
            // ---------------- left: tabs with the settings
            ui.allocate_ui_with_layout(Vec2::new(list_w, avail.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (k, (icon, name)) in TABS.iter().enumerate() {
                        let on = self.layout_tab == k as u8;
                        let text = RichText::new(tr(format!("{icon} {name}"))).size(14.0).color(if on { Color32::BLACK } else { TEXT });
                        let b = egui::Button::new(text).fill(if on { PURPLE } else { Color32::from_rgb(42, 47, 61) });
                        if ui.add(b).clicked() {
                            self.layout_tab = k as u8;
                        }
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().id_salt("layout-settings").auto_shrink([false, false]).show(ui, |ui| {
                    let inner_w = list_w - 16.0;
                    ui.set_width(inner_w);
                    changed |= match self.layout_tab {
                        0 => self.layout_blocks(ui, inner_w),
                        1 => self.layout_standings(ui, inner_w),
                        2 => self.layout_look(ui, inner_w),
                        3 => self.layout_effects(ui, inner_w),
                        _ => self.layout_mine(ui, inner_w),
                    };
                });
            });

            ui.add_space(16.0);

            // ---------------- right: live preview
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    card_head(ui, "PREVIEW");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.second_screen { "Close session screen" } else { "📺 Open session screen" };
                        if ui.button(tr(label)).clicked() {
                            self.second_screen = !self.second_screen;
                            self.second_full = false;
                        }
                    });
                });
                let pw = ui.available_width();
                let max_h = ui.available_height() - 30.0;
                let (mut w, mut h) = (pw, pw * 9.0 / 16.0);
                if h > max_h {
                    h = max_h.max(120.0);
                    w = h * 16.0 / 9.0;
                }
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                ui.painter().rect_filled(rect, CornerRadius::same(8), self.layout.theme.colors().bg);
                ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0_f32, Color32::from_gray(70)), egui::StrokeKind::Outside);
                let inner = rect.shrink(w * 0.019);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt("layout-preview"));
                child.set_clip_rect(inner);
                self.session_view(&mut child);
                ui.add_space(4.0);
                ui.label(RichText::new(tr("This is how the session screen looks (shown smaller). Tip: switch the demo on to see it with cars.")).size(12.0).color(DIM));
            });
        });

        if changed && self.screenshot.is_none() {
            self.layout.save();
        }
    }

    /// Blocks: on/off, top strip or side column, size and order.
    fn layout_blocks(&mut self, ui: &mut egui::Ui, inner_w: f32) -> bool {
        let mut changed = false;
        ui.label(RichText::new(tr("Switch blocks on or off and choose where they go, how big they are and in which order.")).size(12.0).color(DIM));
        ui.add_space(4.0);
        let n = self.layout.blocks.len();
        let mut swap: Option<(usize, usize)> = None;
        for k in 0..n {
            let blk = &mut self.layout.blocks[k];
            let fill = if blk.on { PANEL } else { Color32::from_rgb(21, 23, 30) };
            egui::Frame::new().fill(fill).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                ui.set_width(inner_w - 24.0);
                ui.horizontal(|ui| {
                    let title = RichText::new(tr(blk.kind.title())).size(15.0).strong().color(if blk.on { TEXT } else { DIM });
                    changed |= ui.checkbox(&mut blk.on, title).changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(k + 1 < n, egui::Button::new(tr("Down")).small()).on_hover_text(tr("Move down")).clicked() {
                            swap = Some((k, k + 1));
                        }
                        if ui.add_enabled(k > 0, egui::Button::new(tr("Up")).small()).on_hover_text(tr("Move up")).clicked() {
                            swap = Some((k - 1, k));
                        }
                    });
                });
                ui.label(RichText::new(tr(blk.kind.about())).size(11.5).color(DIM));
                if blk.on {
                    ui.horizontal(|ui| {
                        changed |= ui.selectable_value(&mut blk.place, Place::Top, tr("Top strip")).changed();
                        changed |= ui.selectable_value(&mut blk.place, Place::Side, tr("Side column")).changed();
                        ui.add_space(12.0);
                        ui.label(RichText::new(tr("Size")).color(DIM));
                        for (z, t) in [(Size::S, "S"), (Size::M, "M"), (Size::L, "L")] {
                            changed |= ui.selectable_value(&mut blk.size, z, t).changed();
                        }
                    });
                }
            });
            ui.add_space(4.0);
        }
        if let Some((a, b)) = swap {
            self.layout.blocks.swap(a, b);
            changed = true;
        }
        changed
    }

    /// Standings: which columns and details each row shows, how many rows, how round.
    fn layout_standings(&mut self, ui: &mut egui::Ui, w: f32) -> bool {
        let mut changed = false;
        let l = &mut self.layout;
        settings_box(ui, w, "COLUMNS", |ui| {
            egui::Grid::new("stand-cols").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                changed |= ui.checkbox(&mut l.last_col, tr("Last lap")).changed();
                changed |= ui.checkbox(&mut l.best_col, tr("Best lap")).changed();
                ui.end_row();
                changed |= ui.checkbox(&mut l.gap, tr("Gap to the leader")).changed();
                changed |= ui.checkbox(&mut l.tyres, tr("Tyre gauge")).changed();
                ui.end_row();
            });
        });
        settings_box(ui, w, "EACH DRIVER", |ui| {
            egui::Grid::new("stand-row").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                changed |= ui.checkbox(&mut l.photos, tr("Car photo")).changed();
                changed |= ui.checkbox(&mut l.numbers, tr("Controller number")).changed();
                ui.end_row();
                changed |= ui.checkbox(&mut l.car_names, tr("Car name under the driver")).changed();
                changed |= ui.checkbox(&mut l.fuel, tr("Fuel bar")).changed();
                ui.end_row();
            });
        });
        settings_box(ui, w, "ROWS", |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Show"));
                for (v, t) in [(0u8, "All"), (3, "Top 3"), (4, "Top 4"), (6, "Top 6")] {
                    changed |= ui.selectable_value(&mut l.max_rows, v, tr(t)).changed();
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Corners"));
                let mut c = l.corner as f32;
                ui.spacing_mut().slider_width = (w - 200.0).max(80.0);
                if ui.add(egui::Slider::new(&mut c, 0.0..=20.0).step_by(1.0).custom_formatter(|v, _| {
                    match v as u8 {
                        0 => "square".into(),
                        1..=6 => "slightly round".into(),
                        7..=13 => "round".into(),
                        _ => "very round".into(),
                    }
                })).changed()
                {
                    l.corner = c as u8;
                    changed = true;
                }
            });
        });
        changed
    }

    /// Look: own title, accent colour, background theme, sizes.
    fn layout_look(&mut self, ui: &mut egui::Ui, w: f32) -> bool {
        let mut changed = false;
        // ---- own pictures
        let ctx = ui.ctx().clone();
        let (logo_name, back_name) = (self.layout.logo_file.clone(), self.layout.back_file.clone());
        let logo = self.picture_texture(&ctx, &logo_name);
        let back = self.picture_texture(&ctx, &back_name);
        // (background?, remove?)
        let mut picture: Option<(bool, bool)> = None;
        settings_box(ui, w, "OWN PICTURES", |ui| {
            for (is_back, tex, has, name, about) in [
                (false, &logo, !logo_name.is_empty(), "Logo", "e.g. the sign of your racing club – shown in the title."),
                (true, &back, !back_name.is_empty(), "Background picture", "e.g. a photo of your track – behind everything."),
            ] {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(84.0, 48.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(5), Color32::from_rgb(40, 44, 56));
                    if let Some(t) = tex {
                        crate::board_blocks::paint_cover(ui.painter(), r, t);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new(tr(name)).size(14.5).strong());
                        ui.label(RichText::new(tr(about)).size(11.5).color(DIM));
                        ui.horizontal(|ui| {
                            if ui.small_button(tr("📷 Choose picture…")).clicked() {
                                picture = Some((is_back, false));
                            }
                            if has && ui.small_button(tr("Remove")).clicked() {
                                picture = Some((is_back, true));
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
            if !back_name.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(tr("Darken the picture"));
                    ui.spacing_mut().slider_width = (w - 260.0).max(80.0);
                    let mut dim = self.layout.back_dim as u32;
                    if ui.add(egui::Slider::new(&mut dim, 0..=90).suffix(tr(" %")).step_by(5.0)).changed() {
                        self.layout.back_dim = dim as u8;
                        changed = true;
                    }
                });
            }
        });
        match picture {
            Some((is_back, false)) => self.pick_board_picture(is_back),
            Some((is_back, true)) => {
                if is_back {
                    self.layout.back_file.clear();
                } else {
                    self.layout.logo_file.clear();
                }
                changed = true;
            }
            None => {}
        }
        let l = &mut self.layout;
        settings_box(ui, w, "TITLE", |ui| {
            ui.label(RichText::new(tr("Your own name for the event, e.g. \"Friday Night Cup\". Empty = RACE / FREE TRAINING.")).size(12.0).color(DIM));
            ui.horizontal(|ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut l.title).hint_text(tr("RACE")).char_limit(40).desired_width(w - 120.0)).changed();
                if ui.add_enabled(!l.title.is_empty(), egui::Button::new(tr("Clear")).small()).clicked() {
                    l.title.clear();
                    changed = true;
                }
            });
        });
        settings_box(ui, w, "ACCENT COLOUR", |ui| {
            ui.label(RichText::new(tr("Line under the title, race progress bar and the frame around the leader.")).size(12.0).color(DIM));
            ui.horizontal_wrapped(|ui| {
                for (rgb, name) in ACCENTS {
                    let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                    ui.painter().circle_filled(r.center(), 11.0, c);
                    if l.accent == rgb {
                        ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(2.0_f32, TEXT));
                    }
                    if resp.on_hover_text(tr(name)).clicked() {
                        l.accent = rgb;
                        changed = true;
                    }
                }
                ui.add_space(6.0);
                let mut c = l.accent_color();
                if ui.color_edit_button_srgba(&mut c).on_hover_text(tr("Any colour you like")).changed() {
                    l.accent = [c.r(), c.g(), c.b()];
                    changed = true;
                }
            });
        });
        settings_box(ui, w, "BACKGROUND", |ui| {
            ui.horizontal_wrapped(|ui| {
                for t in Theme::ALL {
                    let c = t.colors();
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(44.0, 30.0), Sense::click());
                    let p = ui.painter();
                    p.rect_filled(r, CornerRadius::same(6), c.bg);
                    p.rect_filled(Rect::from_min_size(r.min + Vec2::new(6.0, 7.0), Vec2::new(32.0, 7.0)), CornerRadius::same(2), c.row);
                    p.rect_filled(Rect::from_min_size(r.min + Vec2::new(6.0, 17.0), Vec2::new(32.0, 7.0)), CornerRadius::same(2), c.row_alt);
                    let stroke = if l.theme == t { Stroke::new(2.0_f32, ACCENT) } else { Stroke::new(1.0_f32, Color32::from_gray(80)) };
                    p.rect_stroke(r, CornerRadius::same(6), stroke, egui::StrokeKind::Outside);
                    if resp.on_hover_text(tr(t.name())).clicked() {
                        l.theme = t;
                        changed = true;
                    }
                }
            });
            ui.label(RichText::new(tr(l.theme.name())).color(DIM));
        });
        settings_box(ui, w, "SIZES", |ui| {
            ui.spacing_mut().slider_width = (w - 220.0).max(80.0);
            ui.horizontal(|ui| {
                ui.label(tr("Text size"));
                let mut pct = (l.text_scale * 100.0).round();
                if ui.add(egui::Slider::new(&mut pct, 80.0..=130.0).suffix(tr(" %")).step_by(5.0)).changed() {
                    l.text_scale = pct / 100.0;
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Side column"));
                let mut pct = (l.side_width * 100.0).round();
                if ui.add(egui::Slider::new(&mut pct, 22.0..=45.0).suffix(tr(" % wide")).step_by(1.0)).changed() {
                    l.side_width = pct / 100.0;
                    changed = true;
                }
            });
        });
        changed
    }

    /// Effects: switch each animation and decoration on or off.
    fn layout_effects(&mut self, ui: &mut egui::Ui, w: f32) -> bool {
        let mut changed = false;
        let l = &mut self.layout;
        settings_box(ui, w, "EFFECTS", |ui| {
            for (v, name, about) in [
                (&mut l.medals, "Medals for places 1–3", "Gold, silver and bronze medals instead of plain numbers."),
                (&mut l.flash, "Flash after every lap", "Purple = fastest lap of all, green = own best, white = lap done."),
                (&mut l.arrows, "Arrows for places won or lost", "A green or red arrow for a few seconds after overtaking."),
                (&mut l.glow, "Car colour glow", "Each row glows softly in the colour of the car."),
                (&mut l.car_dots, "Cars on the progress bar", "Every car as a coloured dot along the race distance."),
                (&mut l.logo, "Flag logo in the title", "The little chequered flag in front of the title."),
                (&mut l.backdrop, "Racing background", "Speed stripes and a chequered corner behind everything."),
                (&mut l.hint, "Full screen hint", "The small \"F11 or double-click\" note at the bottom."),
            ] {
                changed |= ui.checkbox(v, RichText::new(tr(name)).size(14.5)).changed();
                ui.label(RichText::new(tr(about)).size(11.5).color(DIM));
                ui.add_space(3.0);
            }
            ui.horizontal(|ui| {
                if ui.small_button(tr("All on")).clicked() {
                    for v in [&mut l.medals, &mut l.flash, &mut l.arrows, &mut l.glow, &mut l.car_dots, &mut l.logo, &mut l.backdrop, &mut l.hint] {
                        *v = true;
                    }
                    changed = true;
                }
                if ui.small_button(tr("All off (calm look)")).clicked() {
                    for v in [&mut l.medals, &mut l.flash, &mut l.arrows, &mut l.glow, &mut l.car_dots, &mut l.logo, &mut l.backdrop, &mut l.hint] {
                        *v = false;
                    }
                    changed = true;
                }
            });
        });
        changed
    }

    /// My layouts: save the current look under a name, load or delete saved ones.
    fn layout_mine(&mut self, ui: &mut egui::Ui, w: f32) -> bool {
        let mut changed = false;
        settings_box(ui, w, "SAVE THIS LAYOUT", |ui| {
            ui.label(RichText::new(tr("Keep the current look under a name, e.g. \"Kids' race\" or \"TV evening\".")).size(12.0).color(DIM));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.layout_name).hint_text(tr("Name")).char_limit(30).desired_width(w - 140.0));
                let name = ScreenLayout::clean_name(&self.layout_name);
                if ui.add_enabled(!name.is_empty() && self.screenshot.is_none(), egui::Button::new(tr("💾 Save"))).clicked() {
                    if self.layout.save_mine(&name) {
                        self.push_log(format!("Layout saved as \"{name}\"."));
                        self.layout_name.clear();
                    } else {
                        self.push_log("The layout could not be saved.".into());
                    }
                    self.my_layouts = ScreenLayout::load_mine();
                }
            });
        });
        let mut load: Option<usize> = None;
        let mut delete: Option<String> = None;
        settings_box(ui, w, "MY LAYOUTS", |ui| {
            if self.my_layouts.is_empty() {
                ui.label(RichText::new(tr("No layouts saved yet.")).color(DIM));
            }
            for (k, (name, l)) in self.my_layouts.iter().enumerate() {
                ui.horizontal(|ui| {
                    // a tiny colour sample of the layout
                    let (r, _) = ui.allocate_exact_size(Vec2::new(34.0, 22.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(4), l.theme.colors().bg);
                    ui.painter().rect_filled(Rect::from_min_size(r.min + Vec2::new(4.0, 15.0), Vec2::new(26.0, 3.0)), CornerRadius::same(1), l.accent_color());
                    let on = self.layout == *l;
                    ui.label(RichText::new(tr(name)).size(15.0).strong().color(if on { ACCENT } else { TEXT }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(tr("🗑")).on_hover_text(tr("Delete this layout")).clicked() {
                            delete = Some(name.clone());
                        }
                        if ui.add_enabled(!on, egui::Button::new(tr("Use")).small()).clicked() {
                            load = Some(k);
                        }
                    });
                });
            }
        });
        if let Some(k) = load {
            self.layout = self.my_layouts[k].1.clone();
            changed = true;
        }
        if let Some(name) = delete {
            ScreenLayout::delete_mine(&name);
            self.my_layouts = ScreenLayout::load_mine();
        }
        changed
    }
}
