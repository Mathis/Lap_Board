//! The WEATHER section of the Session page: dynamic weather on/off, rain by
//! hand, and sliders for how often it rains and how fast cars are in the wet.

use super::*;
use crate::tyres_page::RAIN_BLUE;
use crate::weather::WeatherSettings;

const SUN: Color32 = Color32::from_rgb(255, 196, 0);

fn mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

impl App {
    pub(crate) fn weather_settings(&mut self, ui: &mut egui::Ui, col_w: f32) {
        let now = Instant::now();
        let mut changed = ui
            .checkbox(&mut self.weather_set.enabled, tr("Dynamic weather (rain starts at random)"))
            .changed();
        if changed && !self.weather_set.enabled && self.weather.raining {
            self.set_rain(false);
        }
        // the weather right now, with buttons to change it by hand
        ui.horizontal(|ui| {
            let (txt, col) = if self.weather.raining {
                let left = self.weather.rain_left(now).map(|s| format!(" · {} left", mmss(s))).unwrap_or_default();
                (format!("☔ Raining{left}"), RAIN_BLUE)
            } else if let Some(s) = self.weather.coming_in(now) {
                (format!("☔ Rain in {s} s"), TEXT)
            } else {
                ("☀ Dry".to_string(), SUN)
            };
            ui.label(RichText::new(tr(txt)).size(15.0).color(col).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(tr("⟲")).on_hover_text(tr("Reset the weather sliders to the standard values")).clicked() {
                    let enabled = self.weather_set.enabled;
                    self.weather_set = WeatherSettings { enabled, ..WeatherSettings::default() };
                    changed = true;
                }
                if self.weather.raining {
                    if ui.small_button(tr("☀ Dry now")).clicked() {
                        self.set_rain(false);
                    }
                } else if ui.small_button(tr("☔ Rain now")).clicked() {
                    self.set_rain(true);
                }
            });
        });
        ui.add_space(2.0);
        let slider_w = (col_w - 28.0 - 150.0 - 70.0).max(60.0);
        let set = &mut self.weather_set;
        egui::Grid::new("weather_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.spacing_mut().slider_width = slider_w;
            let dynamic = set.enabled;
            ui.add_enabled(dynamic, egui::Label::new(tr("How often it rains")));
            changed |= ui.add_enabled(dynamic, egui::Slider::new(&mut set.chance, 0..=100).suffix(tr(" %"))).changed();
            ui.end_row();
            ui.add_enabled(dynamic, egui::Label::new(tr("Rain lasts about")));
            changed |= ui.add_enabled(dynamic, egui::Slider::new(&mut set.rain_min, 1..=20).suffix(tr(" min"))).changed();
            ui.end_row();
            ui.label(tr("Slicks in the rain"));
            changed |= ui.add(egui::Slider::new(&mut set.slick_wet, 10..=100).suffix(tr(" %"))).on_hover_text(tr("Speed of a car on dry tyres when it rains")).changed();
            ui.end_row();
            ui.label(tr("Rain tyres in the rain"));
            changed |= ui.add(egui::Slider::new(&mut set.rain_wet, 10..=100).suffix(tr(" %"))).on_hover_text(tr("Speed of a car on rain tyres when it rains")).changed();
            ui.end_row();
            ui.label(tr("Rain tyres when dry"));
            changed |= ui.add(egui::Slider::new(&mut set.rain_dry, 10..=100).suffix(tr(" %"))).on_hover_text(tr("Speed of a car still on rain tyres after the rain stops")).changed();
            ui.end_row();
        });
        let often = match (set.enabled, set.dry_minutes()) {
            (false, _) => "Rain only by the \"Rain now\" button".to_string(),
            (true, None) => "It never rains by itself".to_string(),
            (true, Some(m)) => format!("Rain about every {m} min ({} s warning)", crate::weather::WARN_SECS),
        };
        ui.label(RichText::new(tr(format!("{often} · 100 % = full speed. Pit stops fit the tyres for the weather."))).size(12.0).color(DIM));
        if changed && self.screenshot.is_none() {
            self.weather_set.save();
        }
    }
}
