//! The Announcements page: which events make a tone or are spoken, how loud
//! and fast, and an own text for every announcement.

use super::*;
use crate::sound::{announcement, Cue, SoundSettings};

/// 1250 → "1.25"
fn fmt_secs(ms: i16) -> String {
    format!("{:.2}", ms as f32 / 1000.0)
}

impl App {
    /// Say one of the person's own announcements now (always, even when sounds are switched off).
    fn play_own_announcement(&mut self, k: usize) {
        let Some(c) = self.sound_set.custom.get(k).cloned() else { return };
        if c.text.trim().is_empty() {
            return;
        }
        let mut s = self.sound_set.clone();
        s.enabled = true;
        s.tones = true;
        s.voice = true;
        if c.tone {
            self.sound.tone(&s, Cue::Test);
        }
        self.sound.speak(&s, c.text.trim());
        self.push_log(format!("Announcement played: {}", c.title.trim()));
    }

    pub(crate) fn announce_page(&mut self, ui: &mut egui::Ui) {
        page_header(ui, Page::Announce, "Announcements", "Choose which events make a sound or are spoken – and what is said.");
        ui.add_space(8.0);
        let total = ui.available_width();
        let height = ui.available_height();
        let left_w = 340.0_f32.min(total * 0.32);
        let mut changed = false;
        let mut test: Option<Cue> = None;
        let mut try_count = false;
        let mut play_own: Option<usize> = None;
        ui.horizontal_top(|ui| {
            // ---------------- general settings
            ui.allocate_ui_with_layout(Vec2::new(left_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(left_w - 28.0);
                        ui.set_min_height(height - 30.0);
                        egui::ScrollArea::vertical().id_salt("announce-general").max_height(height - 30.0).show(ui, |ui| {
                        let s = &mut self.sound_set;
                        card_head(ui, "GENERAL");
                        changed |= ui.checkbox(&mut s.enabled, RichText::new(tr("Sounds on")).size(16.0).strong()).changed();
                        ui.add_space(4.0);
                        ui.spacing_mut().slider_width = (left_w - 170.0).max(80.0);
                        egui::Grid::new("announce-general").num_columns(2).spacing([10.0, 10.0]).show(ui, |ui| {
                            ui.label(tr("Volume"));
                            let mut v = s.volume as u32;
                            if ui.add(egui::Slider::new(&mut v, 0..=100).suffix(" %")).changed() {
                                s.volume = v as u8;
                                changed = true;
                            }
                            ui.end_row();
                            ui.label(tr("Speaking speed"));
                            let mut r = s.rate as i32;
                            if ui.add(egui::Slider::new(&mut r, -5..=5)).on_hover_text(tr("0 = normal, minus = slower, plus = faster")).changed() {
                                s.rate = r as i8;
                                changed = true;
                            }
                            ui.end_row();
                            ui.label(tr("Low fuel below"));
                            let mut f = s.fuel_pct as u32;
                            if ui.add(egui::Slider::new(&mut f, 1..=50).suffix(" %")).changed() {
                                s.fuel_pct = f as u8;
                                changed = true;
                            }
                            ui.end_row();
                        });
                        ui.add_space(8.0);
                        changed |= ui.checkbox(&mut s.tones, tr("Signal tones")).changed();
                        changed |= ui
                            .checkbox(&mut s.voice, tr("Spoken announcements"))
                            .on_hover_text(tr("Uses the voice built into Windows, in the app's language if it is installed"))
                            .changed();
                        ui.add_space(12.0);
                        // ---- the spoken start countdown
                        card_head(ui, "START COUNTDOWN");
                        changed |= ui
                            .checkbox(&mut s.countdown, tr("Speak the countdown: 5, 4, 3, 2, 1 – go!"))
                            .on_hover_text(tr("One number for every red light of the Control Unit, \"Go!\" when they go out"))
                            .changed();
                        ui.add_enabled_ui(s.countdown && s.voice, |ui| {
                            ui.label(tr("Voice timing"));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().slider_width = (left_w - 150.0).max(80.0);
                                let mut o = s.count_offset as i32;
                                let m = crate::sound::COUNT_OFFSET_MAX as i32;
                                if ui
                                    .add(egui::Slider::new(&mut o, -m..=m).step_by(25.0).suffix(" ms"))
                                    .on_hover_text(tr("Minus = the voice speaks earlier, plus = later than the lights"))
                                    .changed()
                                {
                                    s.count_offset = o as i16;
                                    changed = true;
                                }
                                if ui.small_button("0").on_hover_text(tr("Exactly with the lights")).clicked() {
                                    s.count_offset = 0;
                                    changed = true;
                                }
                            });
                            let hint = match s.count_offset {
                                0 => tr("The voice speaks when the app sees the light."),
                                o if o < 0 => tr(format!("The voice speaks {} s before the light – for a voice that is slow to start.", fmt_secs(-o))),
                                o => tr(format!("The voice waits {} s after the light.", fmt_secs(o))),
                            };
                            ui.label(RichText::new(hint).size(12.0).color(DIM));
                            if (s.count_offset as i64) < -(self.countdown.pace_ms as i64 / 2) {
                                ui.label(
                                    RichText::new(tr("So early that the first number would already be past: the voice leaves it out and starts with the light that is on now. \"Go!\" still comes when the app sees the lights go out."))
                                        .size(12.0)
                                        .color(ACCENT),
                                );
                            }
                            ui.horizontal(|ui| {
                                if ui.button(tr("▶ Try the countdown")).on_hover_text(tr("Light tones and voice, as at a real start")).clicked() {
                                    try_count = true;
                                }
                                ui.label(RichText::new(tr(format!("Lights every {} s", fmt_secs(self.countdown.pace_ms as i16)))).size(12.0).color(DIM))
                                    .on_hover_text(tr("Measured at the last start of the Control Unit"));
                            });
                            ui.label(
                                RichText::new(tr("Tip: start the lights on the Control Unit and move the slider until the numbers come together with the lights."))
                                    .size(12.0)
                                    .color(DIM),
                            );
                        });
                        ui.add_space(12.0);
                        card_head(ui, "OWN TEXTS");
                        ui.label(RichText::new(tr("Leave a text empty for the app's own sentence. In your own text, {driver} is replaced by the driver's name and {pos} by the position.")).size(12.5).color(DIM));
                        ui.add_space(6.0);
                        ui.label(RichText::new(tr("The low fuel announcement only comes when the track counts fuel (fuel mode on the Control Unit).")).size(12.5).color(DIM));
                        ui.add_space(12.0);
                        if ui.button(tr("Reset all to standard")).clicked() {
                            // the person's own announcements stay
                            let own = std::mem::take(&mut s.custom);
                            *s = SoundSettings::default();
                            s.custom = own;
                            changed = true;
                        }
                        });
                    });
            });
            ui.add_space(14.0);
            // ---------------- every event
            let w = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, CARD_EDGE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(w - 28.0);
                        ui.set_min_height(height - 30.0);
                        card_head(ui, "EVENTS");
                        let text_w = (w - 28.0 - 510.0).max(160.0);
                        egui::ScrollArea::vertical().id_salt("announce-events").max_height((height - 30.0 - 60.0 - 260.0).max(140.0)).auto_shrink([false, false]).show(ui, |ui| {
                            egui::Grid::new("announce-grid").num_columns(6).striped(true).spacing([12.0, 8.0]).show(ui, |ui| {
                                for h in ["EVENT", "ON", "TONE", "VOICE", "WHAT IS SAID", ""] {
                                    ui.label(RichText::new(tr(h)).size(11.5).color(DIM));
                                }
                                ui.end_row();
                                let master = self.sound_set.clone();
                                for c in Cue::ALL {
                                    let default_text = announcement(&SoundSettings::default(), c, c.sample()).unwrap_or_default();
                                    let s = self.sound_set.cue_mut(c);
                                    ui.label(RichText::new(tr(c.title())).size(14.5));
                                    changed |= ui.checkbox(&mut s.on, "").changed();
                                    ui.add_enabled_ui(s.on && master.tones, |ui| {
                                        changed |= ui.checkbox(&mut s.tone, "").changed();
                                    });
                                    ui.add_enabled_ui(s.on && master.voice, |ui| {
                                        changed |= ui.checkbox(&mut s.voice, "").changed();
                                    });
                                    ui.add_enabled_ui(s.on && s.voice && master.voice, |ui| {
                                        let hint = if c == Cue::Light { tr("(only a tone)") } else { default_text };
                                        changed |= ui.add_sized([text_w, 22.0], egui::TextEdit::singleline(&mut s.text).hint_text(hint)).changed();
                                    });
                                    if ui.small_button(tr("▶ Test")).on_hover_text(tr("Play this announcement now")).clicked() {
                                        test = Some(c);
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                        // ---- own announcements, played by hand (always in view below the events)
                        ui.add_space(10.0);
                        ui.separator();
                        egui::ScrollArea::vertical().id_salt("announce-own-scroll").max_height(215.0).auto_shrink([false, true]).show(ui, |ui| {
                            card_head(ui, "MY OWN ANNOUNCEMENTS");
                            ui.add(egui::Label::new(RichText::new(tr("Write your own announcement and play it with the button whenever you like – e.g. \"Drivers, to your cars!\" before the start. They are never played by themselves.")).size(12.5).color(DIM)).wrap());
                            ui.add_space(6.0);
                            let name_w = 170.0;
                            let own_w = (w - 28.0 - name_w - 240.0).max(160.0);
                            let mut remove: Option<usize> = None;
                            if self.sound_set.custom.is_empty() {
                                ui.label(RichText::new(tr("No own announcements yet.")).color(DIM));
                            }
                            egui::Grid::new("announce-own").num_columns(5).spacing([10.0, 8.0]).show(ui, |ui| {
                                for (k, c) in self.sound_set.custom.iter_mut().enumerate() {
                                    changed |= ui.add_sized([name_w, 24.0], egui::TextEdit::singleline(&mut c.title).hint_text(tr("Name")).char_limit(30)).changed();
                                    changed |= ui.add_sized([own_w, 24.0], egui::TextEdit::singleline(&mut c.text).hint_text(tr("What is said")).char_limit(200)).changed();
                                    changed |= ui.checkbox(&mut c.tone, tr("with signal tone")).changed();
                                    let can_play = !c.text.trim().is_empty();
                                    let play = egui::Button::new(RichText::new(tr("▶ Play")).strong().color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 70));
                                    if ui.add_enabled(can_play, play).on_hover_text(tr("Say it now")).clicked() {
                                        play_own = Some(k);
                                    }
                                    if ui.small_button(tr("🗑")).on_hover_text(tr("Delete this announcement")).clicked() {
                                        remove = Some(k);
                                    }
                                    ui.end_row();
                                }
                            });
                            if let Some(k) = remove {
                                self.sound_set.custom.remove(k);
                                changed = true;
                            }
                            ui.add_space(6.0);
                            if self.sound_set.custom.len() < crate::sound::CUSTOM_MAX
                                && ui.button(tr("+ New announcement")).clicked()
                            {
                                let n = self.sound_set.custom.len() + 1;
                                self.sound_set.custom.push(crate::sound::CustomCue { title: tr(format!("Announcement {n}")), text: String::new(), tone: true });
                                changed = true;
                            }
                        });
                    });
            });
        });
        if changed && self.screenshot.is_none() {
            self.sound_set.save();
        }
        if let Some(k) = play_own {
            self.play_own_announcement(k);
        }
        if try_count {
            self.try_countdown();
        }
        if let Some(c) = test {
            // a test always plays, even when the event or all sounds are switched off
            let mut s = self.sound_set.clone();
            s.enabled = true;
            s.tones = true;
            s.voice = true;
            s.cue_mut(c).on = true;
            self.sound.cue(&s, c, c.sample());
        }
    }
}
