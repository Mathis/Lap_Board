//! More blocks for the session screen: a big race clock, the duel of the two
//! closest cars and a curve of the latest lap times. Plus the person's own
//! logo and background picture.

use super::*;
use crate::layout::ThemeColors;
use crate::session_view::mmss;

/// "1:02:03" for long races, else "2:03".
fn clock_text(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
    } else {
        mmss(secs)
    }
}

/// A picture filling `r` completely (cropped), for the background.
pub(crate) fn paint_cover(p: &egui::Painter, r: Rect, tex: &egui::TextureHandle) {
    let size = tex.size_vec2();
    if size.x < 1.0 || size.y < 1.0 {
        return;
    }
    let want = r.width() / r.height();
    let have = size.x / size.y;
    let (w, h) = if have > want { (want / have, 1.0) } else { (1.0, have / want) };
    let uv = Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(w, h));
    p.image(tex.id(), r, uv, Color32::WHITE);
}

/// One closest pair of cars: place of the one ahead, the two cars, gap and gap a lap before.
struct Duel {
    place: usize,
    ahead: usize,
    behind: usize,
    gap: String,
    /// Change of the gap on the last lap in ms (negative = closing).
    change: Option<i64>,
}

impl App {
    /// The picture stored as `name` in the photo folder, loaded once and kept.
    pub(crate) fn picture_texture(&mut self, ctx: &egui::Context, name: &str) -> Option<egui::TextureHandle> {
        if name.is_empty() {
            return None;
        }
        if let Some(t) = self.photos.get(name) {
            return t.clone();
        }
        let loaded = self.photo_dir.as_ref().and_then(|dir| garage::load_photo(dir, name)).map(|(size, px)| {
            ctx.load_texture(name.to_string(), egui::ColorImage::from_rgba_unmultiplied(size, &px), egui::TextureOptions::LINEAR)
        });
        self.photos.insert(name.to_string(), loaded.clone());
        loaded
    }

    /// The big clock: time left in timed races, otherwise how long the race has been going.
    pub(crate) fn draw_clock(&self, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, order: &[usize]) {
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let now = Instant::now();
        let accent = self.layout.accent_color();
        let elapsed = self.board_clock_final.unwrap_or_else(|| self.race.clock_start.map(|t| now.saturating_duration_since(t)).unwrap_or_default()).as_secs();
        let quali_left = self.quali.as_ref().filter(|q| !q.done).and_then(|q| q.end).map(|e| e.saturating_duration_since(now).as_secs());
        let lead = order.first().map(|&i| self.race.cars[i].lap_count()).unwrap_or(0);
        // (what it is, the digits, a line below, colour of the digits, share of the time left)
        let (label, digits, below, color, bar): (&str, String, String, Color32, Option<f32>) = if let Some(left) = quali_left {
            ("QUALIFYING", clock_text(left), "TIME LEFT".into(), TEXT, None)
        } else if let Some(mins) = self.race.mode.minutes() {
            let total = mins as u64 * 60;
            if self.race.is_over() {
                ("RACE TIME", clock_text(elapsed), "FINISHED".into(), GOOD, None)
            } else if self.race.flag {
                ("TIME LEFT", "0:00".into(), "LAST LAP".into(), ACCENT, Some(0.0))
            } else {
                match self.race.time_left(now) {
                    Some(left) => {
                        let secs = left.as_secs();
                        let col = if secs < 60 { BAD } else { TEXT };
                        ("TIME LEFT", clock_text(secs), format!("Leader on lap {}", lead + 1), col, Some(secs as f32 / total.max(1) as f32))
                    }
                    None => ("TIME LEFT", clock_text(total), "Starts with the first car over the line".into(), DIM, Some(1.0)),
                }
            }
        } else if let Mode::Training = self.race.mode {
            ("SESSION TIME", clock_text(self.session_start.elapsed().as_secs()), "Free training".into(), TEXT, None)
        } else {
            let below = match self.race.mode {
                _ if self.race.is_over() => "FINISHED".to_string(),
                _ if self.race.flag => "LAST LAP".to_string(),
                Mode::Race { laps } => format!("Lap {} / {}", lead.min(laps as usize), laps),
                _ => format!("Leader on lap {}", lead + 1),
            };
            ("RACE TIME", clock_text(elapsed), below, if self.race.is_over() { GOOD } else { TEXT }, None)
        };
        let head = (r.height() * 0.16).clamp(10.0 * s, 20.0 * s);
        p.text(Pos2::new(r.center().x, r.top() + head * 0.9), Align2::CENTER_CENTER, tr(format!("⏱ {label}")), FontId::proportional(head), DIM);
        // the digits as large as the block allows
        let big = (r.height() * 0.55).min(r.width() * 0.9 / (digits.len() as f32 * 0.6));
        p.text(Pos2::new(r.center().x, r.top() + r.height() * 0.52), Align2::CENTER_CENTER, &digits, FontId::monospace(big), color);
        p.text(Pos2::new(r.center().x, r.bottom() - head * 1.1), Align2::CENTER_CENTER, tr(below), FontId::proportional(head), accent);
        if let Some(share) = bar {
            let line = Rect::from_min_size(Pos2::new(r.left() + 12.0 * s, r.bottom() - 5.0 * s), Vec2::new(r.width() - 24.0 * s, 3.0 * s));
            p.rect_filled(line, CornerRadius::same(2), Color32::from_gray(50));
            p.rect_filled(Rect::from_min_size(line.min, Vec2::new(line.width() * share.clamp(0.0, 1.0), line.height())), CornerRadius::same(2), accent);
        }
    }

    /// The two neighbours in the standings with the smallest gap.
    fn closest_pair(&self, order: &[usize]) -> Option<Duel> {
        let cars: Vec<usize> = order.iter().copied().filter(|&i| !self.race.cars[i].dsq && self.race.cars[i].out_at.is_none()).collect();
        let mut best: Option<(u32, Duel)> = None;
        for (place, pair) in cars.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let (ms, change) = match self.race.mode {
                // training: how far the best laps are apart
                Mode::Training => match (self.race.cars[a].best, self.race.cars[b].best) {
                    (Some(x), Some(y)) => (y.saturating_sub(x), None),
                    _ => continue,
                },
                _ => match self.race.interval(a, b, 0) {
                    Some(ms) => (ms, self.race.interval(a, b, 1).map(|prev| ms as i64 - prev as i64)),
                    None => continue,
                },
            };
            if best.as_ref().is_none_or(|(old, _)| ms < *old) {
                best = Some((ms, Duel { place: place + 1, ahead: a, behind: b, gap: format!("{} s", race::fmt_gap(ms)), change }));
            }
        }
        best.map(|(_, d)| d)
    }

    /// Duel: the two closest cars side by side with their gap.
    pub(crate) fn draw_duel(&self, ui: &egui::Ui, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, order: &[usize], tex: &HashMap<usize, Option<egui::TextureHandle>>) {
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let head = (r.height() * 0.11).clamp(11.0 * s, 18.0 * s);
        let pad = 10.0 * s;
        p.text(r.left_top() + Vec2::splat(pad), Align2::LEFT_TOP, tr("⚔ DUEL"), FontId::proportional(head), DIM);
        let Some(d) = self.closest_pair(order) else {
            p.text(r.center(), Align2::CENTER_CENTER, tr("No duel yet"), FontId::proportional(head), DIM);
            return;
        };
        p.text(Pos2::new(r.right() - pad, r.top() + pad), Align2::RIGHT_TOP, tr(format!("for P{}", d.place)), FontId::proportional(head), self.layout.accent_color());
        let body = Rect::from_min_max(Pos2::new(r.left() + pad, r.top() + pad + head * 1.4), Pos2::new(r.right() - pad, r.bottom() - pad));
        let side = body.width() * 0.31;
        // the two cars left and right
        for (k, (i, place)) in [(d.ahead, d.place), (d.behind, d.place + 1)].into_iter().enumerate() {
            let col = self.color_of(i);
            let x = if k == 0 { body.left() } else { body.right() - side };
            let photo_h = (body.height() * 0.55).min(side / 1.55);
            let photo = Rect::from_center_size(Pos2::new(x + side / 2.0, body.top() + body.height() * 0.3), Vec2::new(photo_h * 1.55, photo_h));
            paint_photo(ui, photo, tex.get(&i).and_then(|t| t.as_ref()), self.car_color_of(i), 6);
            if let Some(face) = self.board_faces.get(&i) {
                let size = (photo.height() * 0.6).min(48.0 * s);
                let a = Rect::from_center_size(Pos2::new(photo.right() - size * 0.2, photo.bottom() - size * 0.2), Vec2::splat(size));
                paint_avatar(p, a, Some(face), &self.race.cars[i].name, col);
            }
            let name_y = (photo.bottom() + head).min(body.bottom() - head * 0.6);
            let name = format!("P{place}  {}", self.race.cars[i].name);
            let size = head.min(side * 1.7 / name.chars().count().max(1) as f32);
            p.text(Pos2::new(x + side / 2.0, name_y), Align2::CENTER_CENTER, tr(name), FontId::proportional(size), TEXT);
            let line = Rect::from_min_size(Pos2::new(x + side * 0.15, name_y + head * 0.75), Vec2::new(side * 0.7, 3.0 * s));
            if line.bottom() <= r.bottom() {
                p.rect_filled(line, CornerRadius::same(2), col);
            }
        }
        // the gap in the middle
        let mid = Pos2::new(body.center().x, body.top() + body.height() * 0.34);
        let big = (body.height() * 0.24).min(body.width() * 0.34 / (d.gap.len().max(1) as f32 * 0.6));
        p.text(mid, Align2::CENTER_CENTER, &d.gap, FontId::monospace(big), TEXT);
        let (trend, col) = match d.change {
            Some(c) if c < -20 => (format!("closing −{}", race::fmt_gap((-c) as u32)), GOOD),
            Some(c) if c > 20 => (format!("pulling away +{}", race::fmt_gap(c as u32)), BAD),
            Some(_) => ("unchanged".to_string(), ACCENT),
            None => (String::new(), DIM),
        };
        if !trend.is_empty() {
            p.text(mid + Vec2::new(0.0, big * 0.95), Align2::CENTER_CENTER, tr(trend), FontId::proportional((head * 0.9).min(body.width() * 0.05)), col);
        }
    }

    /// The latest lap times of every car as lines; faster laps are higher up.
    pub(crate) fn draw_lap_curve(&self, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, order: &[usize]) {
        const SHOWN: usize = 15;
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let head = (r.height() * 0.09).clamp(11.0 * s, 17.0 * s);
        let pad = 10.0 * s;
        p.text(r.left_top() + Vec2::splat(pad), Align2::LEFT_TOP, tr("📈 LAP TIMES"), FontId::proportional(head), DIM);
        let cars: Vec<usize> = order.iter().copied().take(6).collect();
        // (lap number from 0, time) of every car, without struck laps
        let laps = |i: usize| {
            let c = &self.race.cars[i];
            c.laps.iter().enumerate().filter(|(k, _)| !c.deleted.contains(k)).map(|(k, &t)| (k, t)).collect::<Vec<_>>()
        };
        let most = cars.iter().map(|&i| self.race.cars[i].laps.len()).max().unwrap_or(0);
        let from = most.saturating_sub(SHOWN);
        let mut all: Vec<u32> = cars.iter().flat_map(|&i| laps(i)).filter(|&(k, _)| k >= from).map(|(_, t)| t).collect();
        if all.is_empty() || most < 1 {
            p.text(r.center(), Align2::CENTER_CENTER, tr("No laps yet"), FontId::proportional(head), DIM);
            return;
        }
        all.sort_unstable();
        // slides and pit stops would squash everything else: cap at 1.25 × the middle value
        let lo = all[0] as f32;
        let hi = (all[all.len() - 1] as f32).min(all[all.len() / 2] as f32 * 1.25).max(lo + 200.0);
        // names as a legend
        let legend_y = r.top() + pad + head * 2.0;
        let each = (r.width() - 2.0 * pad) / cars.len().max(1) as f32;
        for (k, &i) in cars.iter().enumerate() {
            let x = r.left() + pad + each * k as f32;
            p.rect_filled(Rect::from_min_size(Pos2::new(x, legend_y - 2.0 * s), Vec2::new(10.0 * s, 4.0 * s)), CornerRadius::same(1), self.color_of(i));
            let max = ((each - 14.0 * s) / (head * 0.5)).max(2.0) as usize;
            let name: String = self.race.cars[i].name.chars().take(max).collect();
            p.text(Pos2::new(x + 13.0 * s, legend_y), Align2::LEFT_CENTER, tr(name), FontId::proportional(head * 0.85), TEXT);
        }
        let plot = Rect::from_min_max(Pos2::new(r.left() + pad + head * 3.0, legend_y + head), Pos2::new(r.right() - pad, r.bottom() - pad - head));
        if plot.height() < 20.0 || plot.width() < 40.0 {
            return;
        }
        let y_of = |t: u32| plot.top() + plot.height() * ((t as f32).clamp(lo, hi) - lo) / (hi - lo);
        let span = (most - from).max(2) - 1;
        let x_of = |lap: usize| plot.left() + plot.width() * (lap - from) as f32 / span as f32;
        for k in 0..=3 {
            let t = lo + (hi - lo) * k as f32 / 3.0;
            let y = plot.top() + plot.height() * k as f32 / 3.0;
            p.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0_f32, Color32::from_white_alpha(14)));
            p.text(Pos2::new(plot.left() - 4.0 * s, y), Align2::RIGHT_CENTER, format!("{:.1}", t / 1000.0), FontId::monospace(head * 0.75), DIM);
        }
        for lap in [from, most - 1] {
            let align = if lap == from { Align2::LEFT_TOP } else { Align2::RIGHT_TOP };
            p.text(Pos2::new(x_of(lap), plot.bottom() + 2.0 * s), align, tr(format!("Lap {}", lap + 1)), FontId::proportional(head * 0.75), DIM);
        }
        // the leader last, so its line is on top
        for &i in cars.iter().rev() {
            let col = self.color_of(i);
            let pts: Vec<Pos2> = laps(i).into_iter().filter(|&(k, _)| k >= from).map(|(k, t)| Pos2::new(x_of(k), y_of(t))).collect();
            if pts.len() >= 2 {
                p.add(egui::Shape::line(pts.clone(), Stroke::new((2.0 * s).max(1.5), col)));
            }
            if let Some(last) = pts.last() {
                p.circle_filled(*last, (3.5 * s).max(2.5), col);
            }
        }
    }

    /// Import a picture as the logo or the background of the session screen.
    pub(crate) fn pick_board_picture(&mut self, background: bool) {
        let Some(src) = rfd::FileDialog::new()
            .set_title(if background { "Choose a background picture" } else { "Choose your logo" })
            .add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "bmp"])
            .pick_file()
        else {
            return;
        };
        let Some(dir) = self.photo_dir.clone() else {
            self.push_log("No place to store photos was found.".into());
            return;
        };
        let (max, prefix) = if background { ((1920, 1080), "background") } else { ((600, 300), "logo") };
        match garage::import_picture(&src, &dir, max, prefix) {
            Ok(name) => {
                if background {
                    self.layout.back_file = name;
                } else {
                    self.layout.logo_file = name;
                }
                self.layout.save();
                self.push_log("Picture added to the session screen.".into());
            }
            Err(e) => self.push_log(e),
        }
    }
}
