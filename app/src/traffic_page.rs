//! The "Bluetooth / USB traffic" view of the Data page: a live list of every
//! message between the laptop and the track.

use super::*;
use crate::traffic::{hex, readable, Dir};

impl App {
    /// Switch between the decoded messages and the raw traffic.
    pub(crate) fn data_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (on, label) in [(false, "Messages from the track"), (true, "📶 Everything sent and received (Bluetooth / USB)")] {
                if ui.selectable_label(self.traffic_view == on, RichText::new(tr(label)).size(15.0)).clicked() {
                    self.traffic_view = on;
                }
            }
        });
    }

    pub(crate) fn traffic_page(&mut self, ui: &mut egui::Ui) {
        // keep the list moving while it is looked at
        if self.link.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let shared = self.traffic.clone();
        let mut save = false;
        {
            let Ok(mut t) = shared.lock() else { return };
            ui.horizontal(|ui| {
                let (label, fill) = if t.paused {
                    ("▶ Continue", Color32::from_rgb(40, 130, 70))
                } else {
                    ("⏸ Pause", Color32::from_rgb(44, 50, 66))
                };
                if ui.add(egui::Button::new(RichText::new(tr(label))).fill(fill)).clicked() {
                    t.paused = !t.paused;
                }
                if ui.button(tr("Clear")).clicked() {
                    t.clear();
                }
                if ui.button(tr("💾 Save log…")).on_hover_text(tr("Save every message as a table (CSV) you can open in Excel")).clicked() {
                    save = true;
                }
                ui.separator();
                ui.checkbox(&mut self.traffic_show[0], tr("Laptop ▶ track"));
                ui.checkbox(&mut self.traffic_show[1], tr("Track ▶ laptop"));
                ui.checkbox(&mut self.traffic_show[2], tr("Connection info"));
                ui.separator();
                ui.checkbox(&mut t.every, tr("List every repeat"))
                    .on_hover_text(tr("Off: a message that comes again and again is one line with a counter"));
            });
            let online = match &self.conn {
                Conn::Online(s) => tr(format!("Connected · {s}")),
                _ => tr("Not connected – connect with Bluetooth or USB (top right). The demo sends nothing."),
            };
            ui.label(RichText::new(format!("{}    ·    {}", online, tr(format!("{} sent  ·  {} received", t.sent, t.received)))).color(DIM));
            ui.add_space(6.0);

            let cols = [("TIME", 100.0), ("DIRECTION", 120.0), ("MESSAGE", 200.0), ("BYTES (HEX)", 270.0), ("TIMES", 60.0), ("WHAT IT MEANS", 0.0)];
            ui.horizontal(|ui| {
                for (name, w) in cols {
                    let label = egui::Label::new(RichText::new(tr(name)).size(12.0).color(DIM));
                    if w > 0.0 {
                        cell(ui, w, label);
                    } else {
                        ui.add(label);
                    }
                }
            });
            ui.separator();
            let rows: Vec<usize> = (0..t.entries.len())
                .rev()
                .filter(|&k| match t.entries[k].dir {
                    Dir::Sent => self.traffic_show[0],
                    Dir::Received => self.traffic_show[1],
                    Dir::Info => self.traffic_show[2],
                })
                .collect();
            if rows.is_empty() {
                ui.label(RichText::new(tr("Nothing recorded yet. Everything appears here as soon as the track is connected.")).color(DIM));
            }
            // newest on top; only the visible lines are drawn
            egui::ScrollArea::vertical().id_salt("traffic").auto_shrink([false, false]).show_rows(ui, 18.0, rows.len(), |ui, range| {
                for &k in &rows[range] {
                    let e = &t.entries[k];
                    let (dir, color) = match e.dir {
                        Dir::Sent => ("Laptop ▶ track", Color32::from_rgb(90, 170, 255)),
                        Dir::Received => ("Track ▶ laptop", GOOD),
                        Dir::Info => ("Info", ACCENT),
                    };
                    ui.horizontal(|ui| {
                        let mono = |s: String| egui::Label::new(RichText::new(s).monospace().size(12.5)).truncate();
                        cell(ui, cols[0].1, mono(e.at.format("%H:%M:%S%.3f").to_string()));
                        cell(ui, cols[1].1, egui::Label::new(RichText::new(tr(dir)).size(12.5).color(color)).truncate());
                        cell(ui, cols[2].1, mono(readable(&e.raw)));
                        cell(ui, cols[3].1, egui::Label::new(RichText::new(hex(&e.raw)).monospace().size(11.5).color(DIM)).truncate());
                        let times = if e.count > 1 { format!("×{}", e.count) } else { String::new() };
                        cell(ui, cols[4].1, mono(times));
                        let meaning = tr(&e.text);
                        ui.add(egui::Label::new(RichText::new(meaning).size(12.5)).truncate());
                    });
                }
            });
        }
        if save {
            self.save_traffic();
        }
    }

    fn save_traffic(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Save the connection log")
            .set_file_name("bluetooth-log.csv")
            .add_filter("Table (CSV)", &["csv"])
            .save_file()
        else {
            return;
        };
        let text = self.traffic.lock().map(|t| t.csv()).unwrap_or_default();
        match std::fs::write(&path, text) {
            Ok(()) => self.push_log(format!("Log saved: {}", path.display())),
            Err(e) => self.push_log(format!("Could not save the log: {e}")),
        }
    }

    /// Test aid for the screenshot: a short made-up conversation with a track.
    pub(crate) fn sample_traffic(&mut self) {
        use crate::traffic::{describe_received, describe_sent};
        let Ok(mut t) = self.traffic.lock() else { return };
        t.push(Dir::Info, b"", "Looking for the track via Bluetooth…".into());
        t.push(Dir::Info, b"", "Connected: Bluetooth (AppConnect)".into());
        t.push(Dir::Sent, b"0", describe_sent(b"0"));
        t.push(Dir::Received, b"5337$", "Firmware version 5337".into());
        for _ in 0..40 {
            t.push(Dir::Sent, b"?", describe_sent(b"?"));
            t.push(Dir::Received, b":???????0500807$", "Status: start lights 0 · fuel 15 15 14 15 12 15 · in the pits – · mode 5".into());
        }
        let power = protocol::set_word(protocol::WORD_SPEED, 0, 8, 2);
        t.push(Dir::Sent, &power, describe_sent(&power));
        t.push(Dir::Received, b"J01825$", describe_received(b"J", true));
        let timer = protocol::encode_timer(2, 84_512, 1);
        t.push(Dir::Sent, b"?", describe_sent(b"?"));
        t.push(Dir::Received, &timer[1..], describe_received(&timer, false));
    }
}

/// A table cell of fixed width, text on the left.
fn cell(ui: &mut egui::Ui, w: f32, label: egui::Label) {
    ui.allocate_ui_with_layout(Vec2::new(w, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(w);
        ui.add(label);
    });
}
