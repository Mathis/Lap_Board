//! The session screen: built from the blocks chosen on the layout page.

use super::*;
use crate::layout::{Block, BlockKind, Place, ThemeColors};

type Textures = HashMap<usize, Option<egui::TextureHandle>>;

const GOLD: Color32 = Color32::from_rgb(255, 196, 0);
const SILVER: Color32 = Color32::from_rgb(196, 202, 214);
const BRONZE: Color32 = Color32::from_rgb(205, 127, 50);

/// Height of a block placed in the top strip, before scaling.
fn top_height(b: &Block) -> f32 {
    let z = b.size;
    match b.kind {
        BlockKind::Header => z.pick(40.0, 52.0, 72.0),
        BlockKind::Progress => z.pick(18.0, 26.0, 38.0),
        BlockKind::FastestLap => z.pick(36.0, 62.0, 104.0),
        BlockKind::Leader => z.pick(60.0, 92.0, 140.0),
        BlockKind::Podium => z.pick(110.0, 150.0, 200.0),
        BlockKind::SessionInfo => z.pick(46.0, 64.0, 88.0),
        BlockKind::Ticker => z.pick(30.0, 46.0, 72.0),
        BlockKind::LapTable => z.pick(140.0, 210.0, 300.0),
        BlockKind::RaceControl => z.pick(34.0, 70.0, 110.0),
        BlockKind::Championship => z.pick(60.0, 110.0, 170.0),
        BlockKind::Clock => z.pick(70.0, 110.0, 160.0),
        BlockKind::Duel => z.pick(80.0, 120.0, 170.0),
        BlockKind::LapCurve => z.pick(110.0, 170.0, 250.0),
    }
}

/// One line of text, left-aligned and vertically centred on `pos`, shortened
/// with "…" when it is wider than `max_w`.
fn text_fit(p: &egui::Painter, pos: Pos2, text: impl AsRef<str>, font: FontId, color: Color32, max_w: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.as_ref().to_string(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = p.layout_job(job);
    let h = galley.size().y;
    p.galley(pos - Vec2::new(0.0, h / 2.0), galley, color);
}

pub(crate) fn mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// How long a "gained / lost a place" arrow and a new-lap flash stay on the board.
const MOVE_SECS: f32 = 5.0;
const FLASH_SECS: f32 = 1.6;

/// A rectangle filled with a colour that fades from top to bottom.
fn paint_vfade(p: &egui::Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.right_bottom(), bottom);
    mesh.colored_vertex(r.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}

/// Lighten a colour a bit (towards white).
fn lighten(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 + (255.0 - v as f32) * k) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

/// A round medal with a shine and the place number on it.
fn paint_medal(p: &egui::Painter, c: Pos2, r: f32, color: Color32, place: usize) {
    p.circle_filled(c + Vec2::new(0.0, r * 0.08), r, Color32::from_black_alpha(90));
    p.circle_filled(c, r, color);
    p.circle_stroke(c, r * 0.82, Stroke::new((r * 0.08).max(1.0), lighten(color, 0.45)));
    // shine on the upper left
    p.circle_filled(c + Vec2::new(-r * 0.32, -r * 0.36), r * 0.28, Color32::from_white_alpha(70));
    p.text(c, Align2::CENTER_CENTER, tr(format!("{place}")), FontId::proportional(r * 1.15), Color32::from_rgb(30, 24, 10));
}

/// How long the big green "GO!" stays after the start lights went out.
const GO_SECS: f32 = 1.5;

/// A light that glows when it is on.
fn paint_lamp(p: &egui::Painter, c: Pos2, r: f32, on: bool, color: Color32) {
    if on {
        for k in 1..=3 {
            p.circle_filled(c, r * (1.0 + 0.35 * k as f32), color.gamma_multiply(0.12));
        }
        p.circle_filled(c, r, color);
        p.circle_filled(c + Vec2::new(-r * 0.3, -r * 0.3), r * 0.3, Color32::from_white_alpha(120));
    } else {
        p.circle_filled(c, r, Color32::from_rgb(48, 26, 26));
        p.circle_stroke(c, r, Stroke::new(1.5_f32, Color32::from_gray(70)));
    }
}

/// An icon and colour for a ticker message.
fn ticker_icon(msg: &str) -> (&'static str, Color32) {
    let m = msg.to_lowercase();
    if m.contains("penalty") || m.contains("stop & go") || m.contains("drive-through") || m.contains("disqualif") {
        ("⚖", BAD)
    } else if m.contains("rain") && !m.contains("rain tyres fitted") && !m.contains("new rain tyres") {
        ("☔", Color32::from_rgb(70, 150, 255))
    } else if m.contains("dry") || m.contains("stopped") {
        ("☀", GOLD)
    } else if m.contains("tyre") || m.contains("slicks") {
        ("◎", GOOD)
    } else if m.contains("finish") || m.contains("wins") || m.contains("ended") {
        ("🏁", TEXT)
    } else if m.contains("pit") || m.contains("box") {
        ("🔧", ACCENT)
    } else if m.contains("fastest") || m.contains("best") {
        ("⏱", PURPLE)
    } else {
        ("•", DIM)
    }
}

/// Background of the board: a soft glow from the top, speed stripes and a chequered corner.
fn paint_board_backdrop(p: &egui::Painter, full: Rect, bg: Color32) {
    let area = full.expand(40.0);
    p.rect_filled(area, CornerRadius::ZERO, bg);
    paint_vfade(p, Rect::from_min_size(area.min, Vec2::new(area.width(), area.height() * 0.45)), lighten(bg, 0.07), bg);
    // diagonal speed stripes on the right
    let h = area.height();
    for k in 0..7 {
        let x = area.right() - 120.0 - k as f32 * 46.0;
        let w = 14.0 + k as f32 * 2.0;
        let pts = vec![
            Pos2::new(x, area.top()),
            Pos2::new(x + w, area.top()),
            Pos2::new(x + w - h * 0.35, area.bottom()),
            Pos2::new(x - h * 0.35, area.bottom()),
        ];
        let c = Color32::from_white_alpha(3 + (k % 2) as u8 * 2);
        let mut mesh = egui::Mesh::default();
        for q in &pts {
            mesh.colored_vertex(*q, c);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(mesh));
    }
    // chequered corner, fading out
    let sq = 14.0;
    for y in 0..5 {
        for x in 0..14 {
            if (x + y) % 2 == 0 {
                let a = ((x as f32 / 14.0) * (1.0 - y as f32 / 5.0) * 16.0) as u8;
                let r = Rect::from_min_size(Pos2::new(area.right() - 40.0 - (14 - x) as f32 * sq, area.top() + 40.0 + y as f32 * sq), Vec2::splat(sq));
                p.rect_filled(r, 0.0, Color32::from_white_alpha(a));
            }
        }
    }
}

impl App {
    /// Notice places gained or lost and laps just completed, for the arrows and flashes.
    fn track_board_changes(&mut self, order: &[usize]) {
        let now = Instant::now();
        let first = self.board_prev.is_empty();
        if !first && self.board_prev != order {
            for (new_pos, &i) in order.iter().enumerate() {
                if let Some(old_pos) = self.board_prev.iter().position(|&x| x == i) {
                    let d = old_pos as i32 - new_pos as i32;
                    if d != 0 {
                        self.board_moves[i] = (d, Some(now));
                    }
                }
            }
        }
        self.board_prev = order.to_vec();
        for i in 0..CARS {
            let n = self.race.cars[i].laps.len();
            if n != self.board_laps[i].0 {
                // a new lap (not the reset of a new session)
                let fresh = n > self.board_laps[i].0 && !first;
                self.board_laps[i] = (n, if fresh { Some(now) } else { None });
            }
        }
    }

    /// Places gained (+) or lost (−) recently by car `i`.
    fn recent_move(&self, i: usize) -> Option<i32> {
        let (d, at) = self.board_moves[i];
        at.filter(|t| t.elapsed().as_secs_f32() < MOVE_SECS).map(|_| d)
    }

    /// 1.0 right after car `i` completed a lap, fading to 0.0.
    fn lap_flash(&self, i: usize) -> f32 {
        self.board_laps[i].1.map(|t| (1.0 - t.elapsed().as_secs_f32() / FLASH_SECS).max(0.0)).unwrap_or(0.0)
    }

    /// Draw the session screen into the whole area of `ui`. Returns the
    /// area's response so a double-click can switch full screen.
    pub(crate) fn session_view(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let full = ui.max_rect();
        let resp = ui.interact(full, ui.id().with("session-bg"), Sense::click());
        let th = self.layout.theme.colors();
        let s = ((full.height() / 672.0).min(full.width() / 1232.0) * self.layout.text_scale).clamp(0.25, 3.5);
        let order = self.race.standings();
        let ctx = ui.ctx().clone();
        let mut tex: Textures = HashMap::new();
        for &i in &order {
            let t = self.slot_texture(&ctx, i);
            tex.insert(i, t);
        }
        if let Some((i, _)) = self.race.best_overall {
            let t = self.slot_texture(&ctx, i);
            tex.insert(i, t);
        }
        self.track_board_changes(&order);
        // the race time stands still once the race is over
        if self.race.is_over() {
            if self.board_clock_final.is_none() {
                self.board_clock_final = Some(self.race.clock_start.map(|t| t.elapsed()).unwrap_or_default());
            }
        } else {
            self.board_clock_final = None;
        }
        // profile pictures of the drivers on the controllers
        self.board_faces.clear();
        for i in 0..CARS {
            if let Some(face) = self.garage.slot_driver[i].and_then(|k| self.driver_texture(&ctx, k)) {
                self.board_faces.insert(i, face);
            }
        }
        // own pictures of the person
        let logo_name = self.layout.logo_file.clone();
        self.board_logo = self.picture_texture(&ctx, &logo_name);
        let back_name = self.layout.back_file.clone();
        let back = self.picture_texture(&ctx, &back_name);
        // with an own background the panels let it shine through
        let mut th = th;
        if back.is_some() {
            th.panel = th.panel.gamma_multiply(0.7);
            th.row = th.row.gamma_multiply(0.7);
            th.row_alt = th.row_alt.gamma_multiply(0.7);
        }
        let p = ui.painter().with_clip_rect(full);
        if self.layout.backdrop && back.is_none() {
            paint_board_backdrop(&p, full, th.bg);
        } else {
            p.rect_filled(full.expand(40.0), CornerRadius::ZERO, th.bg);
        }
        if let Some(t) = &back {
            crate::board_blocks::paint_cover(&p, full.expand(40.0).intersect(p.clip_rect().expand(40.0)), t);
            // darkened so the text stays readable
            let alpha = (self.layout.back_dim.min(90) as u32 * 255 / 100) as u8;
            p.rect_filled(full.expand(40.0), CornerRadius::ZERO, Color32::from_black_alpha(alpha));
        }
        let foot_h = 22.0 * s;
        let gap = 10.0 * s;

        // ---- top strip, top to bottom
        let mut y = full.top();
        let tops: Vec<Block> = self.layout.shown(Place::Top).copied().collect();
        for b in &tops {
            let h = top_height(b) * s;
            // Keep at least 40 % of the height for the standings.
            if y + h > full.top() + full.height() * 0.6 {
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(full.left(), y), Vec2::new(full.width(), h));
            self.draw_block(ui, &p, b.kind, r, s, &th, &order, &tex);
            y += h + gap;
        }

        // ---- standings on the left, side column on the right
        let main = Rect::from_min_max(Pos2::new(full.left(), y), Pos2::new(full.right(), full.bottom() - foot_h));
        let sides: Vec<Block> = self.layout.shown(Place::Side).copied().collect();
        let mut board = main;
        if !sides.is_empty() && full.width() > 400.0 {
            let sw = (full.width() * self.layout.side_width).round();
            board = Rect::from_min_max(main.min, Pos2::new(main.right() - sw - gap * 1.6, main.bottom()));
            let side = Rect::from_min_max(Pos2::new(main.right() - sw, main.top()), main.max);
            let total: f32 = sides.iter().map(|b| b.size.pick(1.0, 2.0, 3.0)).sum();
            let avail = side.height() - gap * (sides.len() as f32 - 1.0);
            let mut sy = side.top();
            for b in &sides {
                let h = avail * b.size.pick(1.0, 2.0, 3.0) / total;
                let r = Rect::from_min_size(Pos2::new(side.left(), sy), Vec2::new(side.width(), h));
                self.draw_block(ui, &p, b.kind, r, s, &th, &order, &tex);
                sy += h + gap;
            }
        }
        self.draw_standings(ui, &p, board, s, &th, &order, &tex);

        // ---- safety car: a small blinking yellow banner above the standings
        //      (when it is sent out in the app, or when the pace car of the Control Unit drives)
        let pace_out = self.race.pace_car_out(Instant::now());
        if self.race.stopped_since.is_some() {
            // ---- the track is stopped: a red banner in the same place
            let h = 22.0 * s;
            let mut g = p.layout_no_wrap(tr("■ TRACK STOPPED  ·  CLOCKS PAUSED"), FontId::proportional(h * 0.6), Color32::WHITE);
            let max_w = board.width() * 0.36;
            if g.size().x + h > max_w {
                let small = (h * 0.6 * (max_w - h) / g.size().x).max(8.0);
                g = p.layout_no_wrap(tr("■ TRACK STOPPED  ·  CLOCKS PAUSED"), FontId::proportional(small), Color32::WHITE);
            }
            let r = Rect::from_min_size(Pos2::new(board.left(), board.top() - 2.0 * s), Vec2::new((g.size().x + h).min(max_w), h));
            p.rect_filled(r, CornerRadius::same((h * 0.5) as u8), BAD);
            p.galley(Pos2::new(r.left() + h * 0.5, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
        } else if self.safety_car || pace_out {
            let t = self.session_start.elapsed().as_secs_f32();
            let on = (t * 2.0).sin() > -0.3;
            let txt = if self.safety_car {
                tr(format!("⚠ SAFETY CAR  ·  NO OVERTAKING  ·  POWER {}", self.sc_speed))
            } else {
                tr("⚠ SAFETY CAR ON TRACK  ·  NO OVERTAKING")
            };
            let h = 22.0 * s;
            // stay clear of the first column heading: shrink the text if needed
            let max_w = board.width() * 0.36;
            let mut font = FontId::proportional(h * 0.6);
            let mut g = p.layout_no_wrap(txt.clone(), font.clone(), Color32::BLACK);
            if g.size().x + h * 1.8 > max_w {
                font = FontId::proportional((h * 0.6 * (max_w - h * 1.8) / g.size().x).max(8.0));
                g = p.layout_no_wrap(txt, font, Color32::BLACK);
            }
            let w = (g.size().x + h * 1.8).min(max_w);
            // in the row of the column headings, on the left (where there are no headings)
            let r = Rect::from_min_size(Pos2::new(board.left(), board.top() - 2.0 * s), Vec2::new(w, h));
            p.rect_filled(r, CornerRadius::same((h * 0.5) as u8), if on { Color32::from_rgb(255, 196, 0) } else { Color32::from_rgb(210, 160, 0) });
            // a few black stripes on the left end
            let band = Rect::from_min_size(r.min, Vec2::new(h * 1.1, h));
            let clip = p.with_clip_rect(band.intersect(r));
            for k in -1..4 {
                let x = band.left() + k as f32 * h * 0.45;
                clip.add(egui::Shape::convex_polygon(
                    vec![Pos2::new(x, band.bottom()), Pos2::new(x + h * 0.2, band.bottom()), Pos2::new(x + h * 0.55, band.top()), Pos2::new(x + h * 0.35, band.top())],
                    Color32::from_rgb(20, 20, 20),
                    Stroke::NONE,
                ));
            }
            p.galley(Pos2::new(r.left() + h * 1.25, r.center().y - g.size().y / 2.0), g, Color32::BLACK);
        }

        // ---- footer hint
        if self.layout.hint {
            p.text(
                Pos2::new(full.right(), full.bottom() - foot_h * 0.4),
                Align2::RIGHT_CENTER,
                tr("F11 or double-click: full screen"),
                FontId::proportional(12.0 * s),
                Color32::from_gray(90),
            );
        }
        // ---- the start lights, big, over everything while they count (and "GO!" right after)
        self.draw_big_start_lights(&p, full);
        resp
    }

    /// While the Control Unit's start lights count, they are shown large in the middle of the
    /// screen; when they go out, a green "GO!" follows for a moment.
    fn draw_big_start_lights(&self, p: &egui::Painter, full: Rect) {
        let st = self.race.status.start;
        let lit = if (2..=6).contains(&st) { (st - 1) as usize } else { 0 };
        let go = lit == 0 && self.start_go.is_some_and(|t| Instant::now().saturating_duration_since(t).as_secs_f32() < GO_SECS);
        if lit == 0 && !go {
            return;
        }
        // five lamps, as wide as the screen allows
        let r = (full.width() * 0.82 / 13.4).min(full.height() * 0.17);
        p.rect_filled(full.expand(40.0), CornerRadius::ZERO, Color32::from_black_alpha(190));
        let gantry = Rect::from_center_size(full.center(), Vec2::new(r * 13.4, r * 3.4));
        let round = CornerRadius::same((r * 0.8).min(120.0) as u8);
        p.rect_filled(gantry, round, Color32::from_rgb(14, 14, 18));
        p.rect_stroke(gantry, round, Stroke::new((r * 0.06).max(2.0), if go { GOOD } else { Color32::from_gray(75) }), egui::StrokeKind::Inside);
        for k in 0..5 {
            let c = Pos2::new(gantry.center().x + (k as f32 - 2.0) * r * 2.6, gantry.center().y);
            paint_lamp(p, c, r, go || k < lit, if go { GOOD } else { BAD });
        }
        let (text, color) = if go { (tr("Go!").to_uppercase(), GOOD) } else { ("START".to_string(), TEXT) };
        p.text(Pos2::new(gantry.center().x, gantry.top() - r * 0.9), Align2::CENTER_CENTER, text, FontId::proportional(r * if go { 1.5 } else { 0.9 }), color);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_block(&self, ui: &egui::Ui, p: &egui::Painter, kind: BlockKind, r: Rect, s: f32, th: &ThemeColors, order: &[usize], tex: &Textures) {
        // Nothing a block draws may spill outside its own area.
        let clipped = p.with_clip_rect(r.intersect(p.clip_rect()));
        let p = &clipped;
        match kind {
            BlockKind::Header => self.draw_header(p, r, order),
            BlockKind::Progress => self.draw_progress(p, r, s, th, order),
            BlockKind::FastestLap => self.draw_fastest(ui, p, r, s, th, tex),
            BlockKind::Leader => self.draw_leader(ui, p, r, s, th, order, tex),
            BlockKind::Podium => self.draw_podium(ui, p, r, s, th, order, tex),
            BlockKind::SessionInfo => self.draw_info(p, r, s, th, order),
            BlockKind::Ticker => self.draw_ticker(p, r, s, th),
            BlockKind::LapTable => self.paint_lap_table(p, r, order, s, th),
            BlockKind::RaceControl => self.draw_race_control(p, r, s, th),
            BlockKind::Championship => self.draw_champ_table(p, r, s, th),
            BlockKind::Clock => self.draw_clock(p, r, s, th, order),
            BlockKind::Duel => self.draw_duel(ui, p, r, s, th, order, tex),
            BlockKind::LapCurve => self.draw_lap_curve(p, r, s, th, order),
        }
    }

    /// Championship table: position, driver, points.
    fn draw_champ_table(&self, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors) {
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let pad = 10.0 * s;
        let table = self.champ.table();
        let title_f = (r.height() * 0.08).clamp(11.0 * s, 18.0 * s);
        p.text(r.left_top() + Vec2::splat(pad), Align2::LEFT_TOP, tr(format!("🏆 {}", self.champ.name.to_uppercase())), FontId::proportional(title_f), GOLD);
        let done = self.champ.records.iter().filter(|x| x.race_done()).count();
        p.text(r.right_top() + Vec2::new(-pad, pad), Align2::RIGHT_TOP, tr(format!("after {} of {}", done, self.champ.rounds.len())), FontId::proportional(title_f * 0.85), DIM);
        let top = r.top() + pad + title_f * 1.8;
        if table.is_empty() {
            p.text(Pos2::new(r.center().x, (top + r.bottom()) / 2.0), Align2::CENTER_CENTER, tr("No points yet"), FontId::proportional(16.0 * s), DIM);
            return;
        }
        let line_h = ((r.bottom() - pad - top) / table.len().max(4) as f32).clamp(16.0 * s, 34.0 * s);
        let font = line_h * 0.62;
        for (k, l) in table.iter().enumerate() {
            let y = top + line_h * (k as f32 + 0.5);
            if y + line_h * 0.5 > r.bottom() - pad * 0.5 {
                break;
            }
            let pos_col = match k {
                0 => GOLD,
                1 => SILVER,
                2 => BRONZE,
                _ => TEXT,
            };
            p.text(Pos2::new(r.left() + pad + 10.0 * s, y), Align2::CENTER_CENTER, tr(format!("{}", k + 1)), FontId::proportional(font), pos_col);
            let color = (0..CARS).find(|&i| self.race.cars[i].name == l.driver).map(|i| self.color_of(i)).unwrap_or(Color32::GRAY);
            p.rect_filled(Rect::from_center_size(Pos2::new(r.left() + pad + 28.0 * s, y), Vec2::new(5.0 * s, font)), CornerRadius::same(2), color);
            text_fit(p, Pos2::new(r.left() + pad + 38.0 * s, y), tr(&l.driver), FontId::proportional(font), TEXT, r.width() - 130.0 * s);
            p.text(Pos2::new(r.right() - pad, y), Align2::RIGHT_CENTER, tr(format!("{} pts", l.total)), FontId::monospace(font), TEXT);
        }
    }

    /// Penalties given in this session, newest first.
    fn draw_race_control(&self, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors) {
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let pad = 10.0 * s;
        let one_line = r.height() < 52.0 * s;
        let font = (r.height() * if one_line { 0.42 } else { 0.13 }).clamp(13.0 * s, 20.0 * s);
        // a small yellow flag
        let fy = if one_line { r.center().y } else { r.top() + pad + font * 0.5 };
        let flag = Rect::from_center_size(Pos2::new(r.left() + pad + 7.0 * s, fy), Vec2::new(14.0 * s, 10.0 * s));
        p.rect_filled(flag, CornerRadius::same(1), GOLD);
        p.text(Pos2::new(flag.right() + 6.0 * s, fy), Align2::LEFT_CENTER, tr("RACE CONTROL"), FontId::proportional(font * 0.8), GOLD);
        let active: Vec<&penalties::Given> = self.given.iter().rev().filter(|g| !g.undone).collect();
        let x_text = if one_line { r.left() + 150.0 * s } else { r.left() + pad };
        if active.is_empty() {
            let pos = if one_line { Pos2::new(x_text, r.center().y) } else { Pos2::new(x_text, r.top() + pad + font * 2.0) };
            p.text(pos, Align2::LEFT_CENTER, tr("No penalties"), FontId::proportional(font), DIM);
            return;
        }
        let line = |g: &penalties::Given| {
            let mut t = format!("{}  {}", g.driver, g.kind.effect(g.amount));
            if !g.reason.is_empty() {
                t.push_str(&format!("  ·  {}", g.reason));
            } else {
                t.push_str(&format!("  ·  {}", g.name));
            }
            t
        };
        if one_line {
            text_fit(p, Pos2::new(x_text, r.center().y), tr(&line(active[0])), FontId::proportional(font), TEXT, r.right() - pad - x_text);
            return;
        }
        let line_h = font * 1.5;
        let mut y = r.top() + pad + font * 2.0;
        for (k, g) in active.iter().enumerate() {
            if y + line_h * 0.5 > r.bottom() - pad * 0.5 {
                break;
            }
            let color = self.color_of(g.car);
            p.rect_filled(Rect::from_center_size(Pos2::new(r.left() + pad + 4.0 * s, y), Vec2::new(6.0 * s, font)), CornerRadius::same(2), color);
            let col = if k == 0 { TEXT } else { DIM };
            text_fit(p, Pos2::new(r.left() + pad + 14.0 * s, y), tr(&line(g)), FontId::proportional(font), col, r.width() - 2.0 * pad - 14.0 * s);
            y += line_h;
        }
    }

    pub(crate) fn session_title(&self, order: &[usize]) -> String {
        if let Some(t) = self.champ_title(order) {
            return t;
        }
        if let Some(t) = self.quali_title() {
            return t;
        }
        // The person's own event name replaces the word RACE / FREE TRAINING.
        let own = self.layout.title.trim().to_uppercase();
        let name = |auto: &str| if own.is_empty() { auto.to_string() } else { own.clone() };
        match self.race.mode {
            Mode::Race { .. } if self.race.is_over() => format!("{}  ·  FINISHED", name("RACE")),
            Mode::Race { .. } if self.race.flag => format!("{}  ·  LAST LAP", name("RACE")),
            Mode::Race { laps } => {
                let lead = order.first().map(|&i| self.race.cars[i].lap_count()).unwrap_or(0);
                format!("{}  ·  LAP {} / {}", name("RACE"), lead.min(laps as usize), laps)
            }
            Mode::Training if own.is_empty() => "FREE TRAINING".to_string(),
            Mode::Training => format!("{own}  ·  TRAINING"),
            Mode::Timed { .. } | Mode::Endurance { .. } => {
                let auto = if matches!(self.race.mode, Mode::Timed { .. }) { "TIMED RACE" } else { "ENDURANCE" };
                let now = Instant::now();
                let state = if self.race.is_over() {
                    "FINISHED".to_string()
                } else if self.race.flag {
                    "LAST LAP".to_string()
                } else {
                    match (self.race.time_left(now), self.race.mode.minutes()) {
                        (Some(left), _) => format!("{} LEFT", mmss(left.as_secs())),
                        (None, Some(m)) => format!("{m} MIN"),
                        _ => String::new(),
                    }
                };
                format!("{}  ·  {state}", name(auto))
            }
            Mode::Knockout { .. } if self.race.is_over() => format!("{}  ·  FINISHED", name("KNOCKOUT")),
            Mode::Knockout { .. } => format!("{}  ·  {} CARS LEFT", name("KNOCKOUT"), self.race.cars_left()),
            Mode::Pursuit { .. } if self.race.is_over() => format!("{}  ·  FINISHED", name("PURSUIT")),
            Mode::Pursuit { laps } => {
                let to_catch = 0.5 - self.race.pursuit_gap.map(f32::abs).unwrap_or(0.0);
                let lead = order.first().map(|&i| self.race.cars[i].lap_count()).unwrap_or(0);
                if laps > 0 {
                    format!("{}  ·  LAP {} / {}  ·  {:.2} LAPS TO CATCH", name("PURSUIT"), lead.min(laps as usize), laps, to_catch.max(0.0))
                } else {
                    format!("{}  ·  {:.2} LAPS TO CATCH", name("PURSUIT"), to_catch.max(0.0))
                }
            }
        }
    }

    fn draw_header(&self, p: &egui::Painter, r: Rect, order: &[usize]) {
        let h = r.height();
        let sq = h * 0.13;
        let tx = if let Some(logo) = &self.board_logo {
            // the person's own logo
            let size = logo.size_vec2();
            let lh = h * 0.94;
            let lw = (lh * size.x / size.y.max(1.0)).min(h * 4.0);
            let lh = lh.min(lw * size.y / size.x.max(1.0));
            let lr = Rect::from_min_size(Pos2::new(r.left(), r.center().y - lh / 2.0), Vec2::new(lw, lh));
            p.image(logo.id(), lr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            lr.right() + h * 0.3
        } else if self.layout.logo {
            // a small waving chequered flag as the logo
            for y in 0..4 {
                for x in 0..5 {
                    let wave = (x as f32 * 1.1).sin() * sq * 0.35;
                    let c = if (x + y) % 2 == 0 { TEXT } else { Color32::from_gray(35) };
                    let q = Pos2::new(r.left() + x as f32 * sq, r.center().y - sq * 2.0 + y as f32 * sq + wave);
                    p.rect_filled(Rect::from_min_size(q, Vec2::splat(sq)), 0.0, c);
                }
            }
            p.line_segment(
                [Pos2::new(r.left() - 1.0, r.center().y - sq * 2.2), Pos2::new(r.left() - 1.0, r.center().y + sq * 3.0)],
                Stroke::new((sq * 0.25).max(1.5), Color32::from_gray(150)),
            );
            r.left() + sq * 5.0 + h * 0.3
        } else {
            r.left()
        };
        let title = p.text(Pos2::new(tx, r.center().y), Align2::LEFT_CENTER, tr(self.session_title(order)), FontId::proportional(h * 0.62), TEXT);
        // a line in the accent colour under the title, fading out
        crate::paint_fade(
            p,
            Rect::from_min_size(Pos2::new(tx, title.bottom() + h * 0.02), Vec2::new(title.width() + h * 2.0, (h * 0.05).max(2.0))),
            self.layout.accent_color(),
            Color32::TRANSPARENT,
        );
        let st = self.race.status.start;
        let lit = if (2..=6).contains(&st) { (st - 1) as usize } else { 0 };
        let rl = r.height() * 0.28;
        // Weather sign left of the start lights.
        let now = Instant::now();
        let sign = if self.weather.raining {
            let left = self.weather.rain_left(now).map(|s| format!("  {}", mmss(s))).unwrap_or_default();
            Some((format!("☔ RAIN{left}"), crate::tyres_page::RAIN_BLUE, Color32::WHITE))
        } else if let Some(s) = self.weather.coming_in(now) {
            Some((format!("☔ RAIN IN {s} s"), Color32::from_rgb(60, 66, 84), Color32::WHITE))
        } else if self.weather_set.enabled {
            Some(("☀ DRY".to_string(), Color32::from_rgb(52, 46, 20), GOLD))
        } else {
            None
        };
        if let Some((txt, bg, fg)) = sign {
            let font = FontId::proportional(r.height() * 0.36);
            let lights_left = r.right() - rl * 2.0 - 3.0 - 4.0 * rl * 2.6;
            let galley = p.layout_no_wrap(tr(txt), font, fg);
            let w = galley.size().x + r.height() * 0.5;
            let pill = Rect::from_center_size(Pos2::new(lights_left - rl * 1.5 - w / 2.0, r.center().y), Vec2::new(w, r.height() * 0.62));
            p.rect_filled(pill, CornerRadius::same((pill.height() * 0.5) as u8), bg);
            p.galley(pill.center() - galley.size() / 2.0, galley, fg);
        }
        // the start light gantry
        let first = Pos2::new(r.right() - rl - 3.0 - 4.0 * rl * 2.6, r.center().y);
        let gantry = Rect::from_min_max(first - Vec2::splat(rl * 1.35), Pos2::new(r.right() + rl * 0.35 - 3.0, r.center().y + rl * 1.35));
        p.rect_filled(gantry, CornerRadius::same((rl * 0.6) as u8), Color32::from_rgb(14, 14, 18));
        p.rect_stroke(gantry, CornerRadius::same((rl * 0.6) as u8), Stroke::new(1.0_f32, Color32::from_gray(55)), egui::StrokeKind::Inside);
        for k in 0..5 {
            let c = Pos2::new(r.right() - rl - 3.0 - (4 - k) as f32 * rl * 2.6, r.center().y);
            paint_lamp(p, c, rl, k < lit, BAD);
        }
    }

    fn draw_progress(&self, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, order: &[usize]) {
        let rad = CornerRadius::same((r.height() * 0.5).min(12.0) as u8);
        p.rect_filled(r, rad, th.panel);
        let font = FontId::proportional((r.height() * 0.5).max(10.0 * s));
        let mode = self.race.mode;
        match mode {
            Mode::Training => {
                let secs = self.session_start.elapsed().as_secs();
                p.text(r.center(), Align2::CENTER_CENTER, tr(format!("FREE TRAINING  ·  {}", mmss(secs))), font, TEXT);
            }
            _ => {
                let now = Instant::now();
                let lead = order.first().map(|&i| self.race.cars[i].lap_count()).unwrap_or(0);
                let frac = if self.race.is_over() { 1.0 } else { self.race.progress(now).clamp(0.0, 1.0) };
                let fill = Rect::from_min_size(r.min, Vec2::new(r.width() * frac, r.height()));
                p.rect_filled(fill, rad, self.layout.accent_color().gamma_multiply(0.85));
                // a shine along the top of the filled part
                if fill.width() > 8.0 {
                    paint_vfade(p, Rect::from_min_size(fill.min + Vec2::new(4.0, 1.0), Vec2::new(fill.width() - 8.0, r.height() * 0.4)), Color32::from_white_alpha(70), Color32::TRANSPARENT);
                }
                // every car as a dot at its share of the race distance (the leader drawn last, on top)
                let dot_r = (r.height() * 0.13).max(2.0);
                let track_w = r.width() - r.height() * 2.2;
                let dots = self.layout.car_dots && !matches!(mode, Mode::Knockout { .. });
                for &i in order.iter().rev().filter(|_| dots) {
                    let c = &self.race.cars[i];
                    // lap race: share of the distance; against the clock: laps compared with the leader
                    let f = match mode {
                        Mode::Race { laps } => c.lap_count() as f32 / laps.max(1) as f32,
                        _ => frac * c.lap_count() as f32 / lead.max(1) as f32,
                    }
                    .min(1.0);
                    let x = r.left() + dot_r + 2.0 + (track_w - 2.0 * dot_r) * f;
                    let cy = r.bottom() - dot_r - 1.5;
                    p.circle_filled(Pos2::new(x, cy), dot_r + 1.5, Color32::from_rgb(12, 12, 16));
                    p.circle_filled(Pos2::new(x, cy), dot_r, self.color_of(i));
                }
                // chequered flag square at the finish
                let fsz = r.height() * 0.8;
                let fr = Rect::from_center_size(Pos2::new(r.right() - fsz, r.center().y), Vec2::splat(fsz));
                let q = fsz / 4.0;
                for yy in 0..4 {
                    for xx in 0..4 {
                        let c = if (xx + yy) % 2 == 0 { TEXT } else { Color32::from_gray(30) };
                        p.rect_filled(Rect::from_min_size(fr.min + Vec2::new(xx as f32 * q, yy as f32 * q), Vec2::splat(q)), 0.0, c);
                    }
                }
                let home = self.race.finish_order.len();
                let txt = if self.race.is_over() {
                    "FINISHED".to_string()
                } else if home > 0 && !matches!(mode, Mode::Knockout { .. }) {
                    format!("{} of {} cars home", home, order.len())
                } else {
                    match mode {
                        Mode::Race { laps } => {
                            let lead = lead.min(laps as usize);
                            format!("{} / {} laps  ·  {} to go", lead, laps, laps as usize - lead)
                        }
                        Mode::Knockout { .. } => {
                            let n = self.race.laps_to_knockout().unwrap_or(0);
                            format!("{} cars left  ·  next car out in {} lap{}", self.race.cars_left(), n, if n == 1 { "" } else { "s" })
                        }
                        _ if self.race.flag => "CHEQUERED FLAG  ·  finish your lap".to_string(),
                        _ => match self.race.time_left(now) {
                            Some(left) => format!("{} left  ·  leader on lap {}", mmss(left.as_secs()), lead + 1),
                            None => format!("{} min  ·  the clock starts with the first car over the line", mode.minutes().unwrap_or(0)),
                        },
                    }
                };
                let ink = if frac > 0.5 { ink_on(self.layout.accent_color()) } else { TEXT };
                let center = Pos2::new(r.center().x, r.top() + r.height() * 0.36);
                if frac <= 0.5 {
                    p.text(center + Vec2::splat(1.0), Align2::CENTER_CENTER, tr(&txt), font.clone(), Color32::from_black_alpha(160));
                }
                p.text(center, Align2::CENTER_CENTER, tr(txt), font, ink);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_fastest(&self, ui: &egui::Ui, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, tex: &Textures) {
        if let Some(wi) = self.race.final_winner() {
            p.rect_filled(r, CornerRadius::same(10), GOLD);
            crate::paint_fade(p, r.shrink(3.0), Color32::from_rgb(255, 225, 120), Color32::from_rgb(230, 160, 0));
            let car = self.car_name(wi).map(|c| format!("  ·  {c}")).unwrap_or_default();
            let f = (r.height() * 0.5).min(r.width() / 18.0);
            p.text(r.center(), Align2::CENTER_CENTER, tr(format!("🏁  {} WINS!{}", self.race.cars[wi].name, car)), FontId::proportional(f), Color32::BLACK);
            return;
        }
        let Some((ci, t)) = self.race.best_overall else {
            p.rect_filled(r, CornerRadius::same(10), th.panel);
            p.text(r.center(), Align2::CENTER_CENTER, tr("Waiting for the first lap…"), FontId::proportional((r.height() * 0.42).min(22.0 * s)), DIM);
            return;
        };
        let car = &self.race.cars[ci];
        let lap_no = car.laps.iter().position(|&l| l == t).map(|n| n + 1);
        let model = self.car_name(ci);
        p.rect_filled(r, CornerRadius::same(10), Color32::from_rgb(40, 22, 60));
        crate::paint_fade(p, r.shrink(3.0), Color32::from_rgb(92, 48, 140), Color32::from_rgb(40, 22, 60));
        p.rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0_f32, PURPLE.gamma_multiply(0.5)), egui::StrokeKind::Inside);
        let pad = 12.0 * s;
        if r.height() < 58.0 * s {
            // banner
            p.text(r.left_center() + Vec2::new(pad, 0.0), Align2::LEFT_CENTER, tr("⏱ FASTEST LAP"), FontId::proportional(r.height() * 0.42), lighten(PURPLE, 0.3));
            let who = match &model {
                Some(m) => format!("{}  ·  {}", car.name, m),
                None => car.name.clone(),
            };
            p.text(r.center(), Align2::CENTER_CENTER, tr(who), FontId::proportional(r.height() * 0.55), TEXT);
            p.text(r.right_center() - Vec2::new(pad, 0.0), Align2::RIGHT_CENTER, tr(fmt_ms(t)), FontId::monospace(r.height() * 0.62), PURPLE);
            return;
        }
        let wide = r.width() > r.height() * 3.0;
        if wide {
            let ph = r.height() - 2.0 * pad;
            let photo = Rect::from_min_size(r.min + Vec2::splat(pad), Vec2::new(ph * 1.55, ph));
            paint_photo(ui, photo, tex.get(&ci).and_then(|t| t.as_ref()), self.car_color_of(ci), 8);
            let x = photo.right() + 18.0 * s;
            let h = r.height();
            p.text(Pos2::new(x, r.top() + h * 0.22), Align2::LEFT_CENTER, tr("⏱ FASTEST LAP"), FontId::proportional(h * 0.14), lighten(PURPLE, 0.3));
            p.text(Pos2::new(x, r.top() + h * 0.5), Align2::LEFT_CENTER, tr(&car.name), FontId::proportional(h * 0.3), TEXT);
            if let Some(m) = &model {
                p.text(Pos2::new(x, r.top() + h * 0.78), Align2::LEFT_CENTER, tr(m), FontId::proportional(h * 0.15), DIM);
            }
            p.text(r.right_center() - Vec2::new(pad * 1.5, h * 0.06), Align2::RIGHT_CENTER, tr(fmt_ms(t)), FontId::monospace((h * 0.42).min(r.width() * 0.09)), PURPLE);
            if let Some(n) = lap_no {
                p.text(Pos2::new(r.right() - pad * 1.5, r.top() + h * 0.82), Align2::RIGHT_CENTER, tr(format!("on lap {n}")), FontId::proportional(h * 0.13), DIM);
            }
        } else {
            // tall: photo on top, text below, all centred
            let h = r.height();
            let w = r.width();
            p.text(Pos2::new(r.center().x, r.top() + pad + 8.0 * s), Align2::CENTER_CENTER, tr("⏱ FASTEST LAP"), FontId::proportional((h * 0.07).clamp(11.0 * s, 20.0 * s)), lighten(PURPLE, 0.3));
            let ph = ((h * 0.42).min((w - 2.0 * pad) / 1.55)).max(0.0);
            let photo = Rect::from_center_size(Pos2::new(r.center().x, r.top() + pad + 20.0 * s + ph / 2.0), Vec2::new(ph * 1.55, ph));
            if ph > 30.0 * s {
                paint_photo(ui, photo, tex.get(&ci).and_then(|t| t.as_ref()), self.car_color_of(ci), 8);
            }
            let ty = if ph > 30.0 * s { photo.bottom() } else { r.top() + 30.0 * s };
            let rest = r.bottom() - ty;
            let f = (rest * 0.22).min(w / 9.0);
            p.text(Pos2::new(r.center().x, ty + rest * 0.2), Align2::CENTER_CENTER, tr(&car.name), FontId::proportional(f), TEXT);
            p.text(Pos2::new(r.center().x, ty + rest * 0.55), Align2::CENTER_CENTER, tr(fmt_ms(t)), FontId::monospace(f * 1.25), PURPLE);
            let sub = match (&model, lap_no) {
                (Some(m), Some(n)) => format!("{m}  ·  lap {n}"),
                (Some(m), None) => m.clone(),
                (None, Some(n)) => format!("lap {n}"),
                _ => String::new(),
            };
            p.text(Pos2::new(r.center().x, ty + rest * 0.84), Align2::CENTER_CENTER, tr(sub), FontId::proportional(f * 0.5), DIM);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_leader(&self, ui: &egui::Ui, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, order: &[usize], tex: &Textures) {
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let Some(&i) = order.first() else {
            p.text(r.center(), Align2::CENTER_CENTER, tr("Waiting for cars…"), FontId::proportional((r.height() * 0.3).min(22.0 * s)), DIM);
            return;
        };
        let car = &self.race.cars[i];
        let accent = self.layout.accent_color();
        crate::paint_fade(p, r.shrink(3.0), accent.gamma_multiply(0.22), Color32::TRANSPARENT);
        p.rect_stroke(r.shrink(1.0), CornerRadius::same(10), Stroke::new(2.0 * s, accent.gamma_multiply(0.7)), egui::StrokeKind::Inside);
        let pad = 12.0 * s;
        let lead = match order.get(1) {
            Some(&second) => {
                let g = self.race.gap(i, second);
                format!("lead {}", g.trim_start_matches('+'))
            }
            None => "alone on track".to_string(),
        };
        let stats = format!("{} laps  ·  best {}  ·  {}", car.lap_count(), car.best.map(fmt_ms).unwrap_or("–".into()), lead);
        let label = if matches!(self.race.mode, Mode::Training) { "FASTEST IN TRAINING" } else { "LEADER" };
        let wide = r.width() > r.height() * 3.0;
        let h = r.height();
        if wide {
            p.text(Pos2::new(r.left() + pad + h * 0.3, r.center().y), Align2::CENTER_CENTER, tr("P1"), FontId::proportional(h * 0.42), GOLD);
            let ph = h - 2.0 * pad;
            let photo = Rect::from_min_size(Pos2::new(r.left() + pad + h * 0.65, r.top() + pad), Vec2::new(ph * 1.55, ph));
            paint_photo(ui, photo, tex.get(&i).and_then(|t| t.as_ref()), self.car_color_of(i), 8);
            let x = photo.right() + 18.0 * s;
            p.text(Pos2::new(x, r.top() + h * 0.22), Align2::LEFT_CENTER, tr(label), FontId::proportional(h * 0.13), GOLD);
            let model = self.car_name(i).map(|m| format!("  ·  {m}")).unwrap_or_default();
            p.text(Pos2::new(x, r.top() + h * 0.5), Align2::LEFT_CENTER, tr(format!("{}{}", car.name, model)), FontId::proportional(h * 0.27), TEXT);
            p.text(Pos2::new(x, r.top() + h * 0.78), Align2::LEFT_CENTER, tr(stats), FontId::proportional(h * 0.15), DIM);
        } else {
            let w = r.width();
            p.text(Pos2::new(r.left() + pad, r.top() + pad), Align2::LEFT_TOP, tr(format!("P1  {label}")), FontId::proportional((h * 0.07).clamp(11.0 * s, 20.0 * s)), GOLD);
            let top = r.top() + pad + 24.0 * s;
            let ph = ((h * 0.42).min((w - 2.0 * pad) / 1.55)).max(0.0);
            let has_photo = ph > 30.0 * s;
            if has_photo {
                let photo = Rect::from_center_size(Pos2::new(r.center().x, top + ph / 2.0), Vec2::new(ph * 1.55, ph));
                paint_photo(ui, photo, tex.get(&i).and_then(|t| t.as_ref()), self.car_color_of(i), 8);
            }
            let ty = if has_photo { top + ph } else { top };
            let rest = r.bottom() - ty;
            let f = (rest * 0.24).min(w / 9.0);
            p.text(Pos2::new(r.center().x, ty + rest * 0.25), Align2::CENTER_CENTER, tr(&car.name), FontId::proportional(f), TEXT);
            if let Some(m) = self.car_name(i) {
                p.text(Pos2::new(r.center().x, ty + rest * 0.5), Align2::CENTER_CENTER, tr(m), FontId::proportional(f * 0.5), DIM);
            }
            p.text(Pos2::new(r.center().x, ty + rest * 0.76), Align2::CENTER_CENTER, tr(stats), FontId::proportional((f * 0.42).min(w / 26.0)), TEXT);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_podium(&self, ui: &egui::Ui, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, order: &[usize], tex: &Textures) {
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let pad = 10.0 * s;
        p.text(r.left_top() + Vec2::splat(pad), Align2::LEFT_TOP, tr("PODIUM"), FontId::proportional((r.height() * 0.07).clamp(11.0 * s, 18.0 * s)), DIM);
        if order.is_empty() {
            p.text(r.center(), Align2::CENTER_CENTER, tr("Waiting for cars…"), FontId::proportional(18.0 * s), DIM);
            return;
        }
        let area = Rect::from_min_max(r.min + Vec2::new(pad, pad + 20.0 * s), r.max - Vec2::splat(pad));
        let col_w = area.width() / 3.0;
        let step_max = area.height() * 0.42;
        // left: P2, middle: P1, right: P3
        for (col, place, frac, medal) in [(0usize, 1usize, 0.68, SILVER), (1, 0, 1.0, GOLD), (2, 2, 0.5, BRONZE)] {
            let Some(&i) = order.get(place) else { continue };
            let cx = area.left() + col_w * (col as f32 + 0.5);
            let sh = step_max * frac;
            let step = Rect::from_min_max(Pos2::new(cx - col_w * 0.44, area.bottom() - sh), Pos2::new(cx + col_w * 0.44, area.bottom()));
            p.rect_filled(step, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, medal.gamma_multiply(0.85));
            paint_vfade(p, Rect::from_min_max(step.min + Vec2::new(0.0, 6.0), step.max), lighten(medal, 0.25).gamma_multiply(0.9), medal.gamma_multiply(0.55));
            let mr = (sh * 0.3).min(col_w * 0.2);
            if mr > 6.0 {
                paint_medal(p, step.center(), mr, lighten(medal, 0.1), place + 1);
            } else {
                p.text(step.center(), Align2::CENTER_CENTER, tr(format!("{}", place + 1)), FontId::proportional((sh * 0.55).min(col_w * 0.4)), Color32::BLACK);
            }
            let name_f = (col_w * 0.16).min(area.height() * 0.1);
            let ny = step.top() - name_f * 0.8;
            let mut name = self.race.cars[i].name.clone();
            let max = ((col_w / (name_f * 0.55)) as usize).max(3);
            if name.chars().count() > max {
                name = name.chars().take(max - 1).collect::<String>() + "…";
            }
            p.text(Pos2::new(cx, ny), Align2::CENTER_CENTER, tr(name), FontId::proportional(name_f), TEXT);
            let room = ny - name_f * 0.8 - area.top();
            let ph = room.min(col_w * 0.9 / 1.55);
            if ph > 22.0 * s {
                let photo = Rect::from_min_max(Pos2::new(cx - ph * 0.775, ny - name_f * 0.8 - ph), Pos2::new(cx + ph * 0.775, ny - name_f * 0.8));
                paint_photo(ui, photo, tex.get(&i).and_then(|t| t.as_ref()), self.car_color_of(i), 6);
            }
        }
    }

    fn draw_info(&self, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors, order: &[usize]) {
        let total_laps: usize = self.race.cars.iter().map(|c| c.laps.len()).sum();
        let all: Vec<u32> = self.race.cars.iter().flat_map(|c| c.laps.iter().copied()).collect();
        let avg = if all.is_empty() { None } else { Some((all.iter().map(|&x| x as u64).sum::<u64>() / all.len() as u64) as u32) };
        let mut tiles = vec![
            ("SESSION TIME", mmss(self.session_start.elapsed().as_secs()), "⏱", Color32::from_rgb(70, 150, 255)),
            ("LAPS DRIVEN", total_laps.to_string(), "🏁", GOLD),
            ("CARS", order.len().to_string(), "🚗", Color32::from_rgb(40, 200, 200)),
            ("AVERAGE LAP", avg.map(fmt_ms).unwrap_or("–".into()), "📈", GOOD),
            ("BEST LAP", self.race.best_overall.map(|(_, t)| fmt_ms(t)).unwrap_or("–".into()), "⏱", PURPLE),
        ];
        // Today's track and its record, when one is chosen.
        if let Some(t) = self.tracks.active_track() {
            let col = Color32::from_rgb(t.color[0], t.color[1], t.color[2]);
            tiles.insert(0, ("TRACK", format!("{}  {:.1} m", t.name, t.length_m), "🗺", col));
            let rec = self.history.track_record(t.id, true).map(|(ms, who, _, _)| format!("{} {}", fmt_ms(ms), who)).unwrap_or("–".into());
            tiles.push(("TRACK RECORD", rec, "🏆", GOLD));
        }
        let gap = 8.0 * s;
        let cols = ((r.width() / (130.0 * s)) as usize).clamp(1, tiles.len());
        let rows_fit = ((r.height() + gap) / (40.0 * s + gap)).floor().max(1.0) as usize;
        let count = (cols * rows_fit).min(tiles.len());
        let rows = count.div_ceil(cols);
        let tw = (r.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let tht = (r.height() - gap * (rows as f32 - 1.0)) / rows as f32;
        for (k, (label, value, icon, accent)) in tiles.iter().take(count).enumerate() {
            let (cx, cy) = (k % cols, k / cols);
            let t = Rect::from_min_size(Pos2::new(r.left() + cx as f32 * (tw + gap), r.top() + cy as f32 * (tht + gap)), Vec2::new(tw, tht));
            p.rect_filled(t, CornerRadius::same(8), th.panel);
            paint_vfade(p, t.shrink(3.0), accent.gamma_multiply(0.14), Color32::TRANSPARENT);
            p.rect_filled(Rect::from_min_size(t.min + Vec2::new(8.0, 0.0), Vec2::new(tw - 16.0, 3.0 * s)), CornerRadius::same(2), *accent);
            let f = (tht * 0.42).min(tw / 6.0);
            let lf = (tht * 0.2).max(10.0 * s).min(tw / 9.0);
            p.text(Pos2::new(t.center().x, t.top() + tht * 0.28), Align2::CENTER_CENTER, tr(format!("{icon} {label}")), FontId::proportional(lf), lighten(DIM, 0.15));
            let col = if *label == "BEST LAP" { PURPLE } else { TEXT };
            let fit = f.min((tw - 12.0) / (value.chars().count().max(1) as f32 * 0.62));
            p.text(Pos2::new(t.center().x, t.top() + tht * 0.66), Align2::CENTER_CENTER, tr(value), FontId::monospace(fit), col);
        }
    }

    fn draw_ticker(&self, p: &egui::Painter, r: Rect, s: f32, th: &ThemeColors) {
        p.rect_filled(r, CornerRadius::same(10), th.panel);
        let pad = 10.0 * s;
        let one_line = r.height() < 52.0 * s;
        let font = (r.height() * if one_line { 0.42 } else { 0.11 }).clamp(12.0 * s, 22.0 * s);
        // red "live" dot
        let dot = Pos2::new(r.left() + pad + 5.0 * s, if one_line { r.center().y } else { r.top() + pad + font * 0.5 });
        p.circle_filled(dot, 5.0 * s, BAD);
        p.text(dot + Vec2::new(10.0 * s, 0.0), Align2::LEFT_CENTER, tr("LIVE"), FontId::proportional(font * 0.8), BAD);
        let events: Vec<&String> = self.race_log.iter().rev().collect();
        if events.is_empty() {
            let pos = if one_line { Pos2::new(r.left() + 70.0 * s, r.center().y) } else { Pos2::new(r.left() + pad, r.top() + pad + font * 2.0) };
            p.text(pos, Align2::LEFT_CENTER, tr("Nothing happened yet"), FontId::proportional(font), DIM);
            return;
        }
        if one_line {
            let (icon, ic) = ticker_icon(events[0]);
            let x = r.left() + 70.0 * s;
            p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, tr(icon), FontId::proportional(font), ic);
            text_fit(p, Pos2::new(x + font * 1.4, r.center().y), tr(strip_icon(events[0])), FontId::proportional(font), TEXT, r.width() - 80.0 * s - font * 1.4);
            return;
        }
        let line_h = font * 1.5;
        let mut y = r.top() + pad + font * 2.0;
        for (k, e) in events.iter().enumerate() {
            if y + line_h * 0.5 > r.bottom() - pad * 0.5 {
                break;
            }
            let (icon, ic) = ticker_icon(e);
            if k == 0 {
                // the newest message on a soft highlight
                let hl = Rect::from_center_size(Pos2::new(r.center().x, y), Vec2::new(r.width() - pad, line_h * 0.95));
                p.rect_filled(hl, CornerRadius::same(6), ic.gamma_multiply(0.12));
            }
            let col = if k == 0 { TEXT } else { DIM };
            p.text(Pos2::new(r.left() + pad + font * 0.5, y), Align2::CENTER_CENTER, tr(icon), FontId::proportional(font * 0.95), if k == 0 { ic } else { ic.gamma_multiply(0.6) });
            text_fit(p, Pos2::new(r.left() + pad + font * 1.3, y), tr(strip_icon(e)), FontId::proportional(font), col, r.width() - 2.0 * pad - font * 1.3);
            y += line_h;
        }
    }

    /// Table of every lap: one column per car, newest lap on top.
    fn paint_lap_table(&self, p: &egui::Painter, rect: Rect, order: &[usize], s: f32, th: &ThemeColors) {
        p.rect_filled(rect, CornerRadius::same(10), th.panel);
        let inner = rect.shrink(12.0 * s);
        p.text(inner.left_top(), Align2::LEFT_TOP, tr("LAP TIMES"), FontId::proportional(14.0 * s), DIM);
        let cars: Vec<usize> = order.iter().copied().take(6).collect();
        if cars.is_empty() {
            return;
        }
        let lap_col = 40.0 * s;
        let col_w = (inner.width() - lap_col) / cars.len() as f32;
        let font = FontId::monospace((15.0 * s).min(col_w * 0.19));
        let mut y = inner.top() + 26.0 * s;
        for (k, &i) in cars.iter().enumerate() {
            let x = inner.left() + lap_col + col_w * (k as f32 + 0.5);
            p.rect_filled(Rect::from_center_size(Pos2::new(x, y + 2.0 * s), Vec2::new(col_w - 8.0 * s, 4.0 * s)), CornerRadius::same(2), self.color_of(i));
            let mut name = self.race.cars[i].name.clone();
            let max = ((col_w / (8.5 * s)) as usize).max(3);
            if name.chars().count() > max {
                name = name.chars().take(max - 1).collect::<String>() + "…";
            }
            p.text(Pos2::new(x, y + 16.0 * s), Align2::CENTER_CENTER, tr(name), FontId::proportional(14.0 * s), TEXT);
        }
        y += 32.0 * s;
        let row_h = 21.0 * s;
        let most = cars.iter().map(|&i| self.race.cars[i].laps.len()).max().unwrap_or(0);
        if most == 0 {
            p.text(Pos2::new(inner.center().x, y + 20.0 * s), Align2::CENTER_CENTER, tr("No laps yet"), FontId::proportional(16.0 * s), DIM);
            return;
        }
        let rows = ((inner.bottom() - y) / row_h).floor().max(0.0) as usize;
        for (r, lap) in (1..=most).rev().take(rows).enumerate() {
            let cy = y + row_h * (r as f32 + 0.5);
            if r % 2 == 0 {
                p.rect_filled(Rect::from_center_size(Pos2::new(inner.center().x, cy), Vec2::new(inner.width(), row_h)), CornerRadius::same(3), th.row_alt);
            }
            p.text(Pos2::new(inner.left() + 4.0 * s, cy), Align2::LEFT_CENTER, tr(format!("{lap}")), FontId::proportional(13.0 * s), DIM);
            for (k, &i) in cars.iter().enumerate() {
                let car = &self.race.cars[i];
                let x = inner.left() + lap_col + col_w * (k as f32 + 0.5);
                if let Some(&t) = car.laps.get(lap - 1) {
                    let col = if Some(t) == car.best {
                        if self.race.best_overall.map(|(c, _)| c) == Some(i) { PURPLE } else { GOOD }
                    } else {
                        TEXT
                    };
                    p.text(Pos2::new(x, cy), Align2::CENTER_CENTER, tr(fmt_ms(t)), font.clone(), col);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_standings(&self, ui: &egui::Ui, p: &egui::Painter, area: Rect, s: f32, th: &ThemeColors, order: &[usize], tex: &Textures) {
        let opts = &self.layout;
        let w = area.width();
        let right = area.right();
        // Columns from left to right; the last one sits at the right edge.
        let cols: Vec<&str> = ["LAPS", "LAST LAP", "BEST LAP", "GAP"]
            .into_iter()
            .filter(|c| match *c {
                "LAST LAP" => opts.last_col,
                "BEST LAP" => opts.best_col,
                "GAP" => opts.gap,
                _ => true,
            })
            .collect();
        let step = w * if cols.len() >= 4 { 0.16 } else { 0.19 };
        let x_of = |name: &str| cols.iter().position(|c| *c == name).map(|k| right - 12.0 * s - (cols.len() - 1 - k) as f32 * step);
        let x_laps = x_of("LAPS").unwrap_or(right - 12.0 * s);
        let (x_last, x_best, x_gap) = (x_of("LAST LAP"), x_of("BEST LAP"), x_of("GAP"));
        let mut y = area.top();
        let hdr = FontId::proportional(14.0 * s);
        for c in &cols {
            if let Some(x) = x_of(c) {
                p.text(Pos2::new(x, y + 8.0 * s), Align2::RIGHT_CENTER, tr(*c), hdr.clone(), DIM);
            }
        }
        y += 20.0 * s;
        if order.is_empty() {
            p.text(Pos2::new(area.center().x, y + 100.0 * s), Align2::CENTER_CENTER, tr("Waiting for cars…"), FontId::proportional(36.0 * s), DIM);
            return;
        }
        let shown: Vec<usize> = if opts.max_rows > 0 { order.iter().copied().take(opts.max_rows as usize).collect() } else { order.to_vec() };
        let order = &shown[..];
        let gap = 6.0 * s;
        let avail = area.bottom() - y;
        let n = order.len().max(4) as f32;
        let row_h = ((avail - gap * (n - 1.0)) / n).min(96.0 * s);
        if row_h < 14.0 {
            return;
        }
        let rad = opts.corner.min(20);
        let round = CornerRadius::same(rad);
        let leader = order[0];
        for (pos, &i) in order.iter().enumerate() {
            let car = &self.race.cars[i];
            let row = Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(w, row_h));
            if row.bottom() > area.bottom() + 1.0 {
                break;
            }
            let color = self.color_of(i);
            p.rect_filled(row, round, if pos % 2 == 0 { th.row } else { th.row_alt });
            if opts.glow {
                // the car's colour glows in from the left
                let inset = (rad as f32 * 0.3).max(3.0);
                let glow = Rect::from_min_size(row.min + Vec2::new(8.0 * s, inset), Vec2::new(w * 0.55, row_h - 2.0 * inset));
                crate::paint_fade(p, glow, color.gamma_multiply(0.20), Color32::TRANSPARENT);
            }
            // a short flash right after a lap: purple = fastest of all, green = own best, white = lap done
            let flash = if opts.flash { self.lap_flash(i) } else { 0.0 };
            if flash > 0.0 {
                let last = car.last();
                let fc = if last.is_some() && self.race.best_overall.map(|(c, t)| c == i && Some(t) == last).unwrap_or(false) {
                    PURPLE
                } else if last.is_some() && last == car.best {
                    GOOD
                } else {
                    Color32::WHITE
                };
                p.rect_filled(row, round, fc.gamma_multiply(0.22 * flash));
                p.rect_stroke(row, round, Stroke::new(2.0 * s, fc.gamma_multiply(flash)), egui::StrokeKind::Inside);
            }
            if pos == 0 {
                p.rect_stroke(row, round, Stroke::new(1.5 * s, opts.accent_color().gamma_multiply(0.6)), egui::StrokeKind::Inside);
            }
            p.rect_filled(Rect::from_min_size(row.min, Vec2::new(8.0 * s, row_h)), CornerRadius { nw: rad, sw: rad, ne: 0, se: 0 }, color);
            let cy = row.center().y;
            let big = (row_h * 0.44).min(46.0 * s);
            let pc = Pos2::new(row.left() + 40.0 * s, cy);
            match pos {
                0..=2 if opts.medals => {
                    let medal = [GOLD, SILVER, BRONZE][pos];
                    let mr = (big * 0.62).min(row_h * 0.36).min(26.0 * s);
                    paint_medal(p, pc, mr, medal, pos + 1);
                }
                _ => {
                    let pos_col = match pos {
                        0 => GOLD,
                        1 => SILVER,
                        2 => BRONZE,
                        _ => TEXT,
                    };
                    p.text(pc, Align2::CENTER_CENTER, tr(format!("{}", pos + 1)), FontId::proportional(big * 1.1), pos_col);
                }
            }
            // gained or lost places a moment ago
            if let Some(d) = self.recent_move(i).filter(|_| opts.arrows) {
                let col = if d > 0 { GOOD } else { BAD };
                let fs = (row_h * 0.17).clamp(9.0 * s, 15.0 * s);
                let c = Pos2::new(row.left() + 12.0 * s + fs * 0.4, row.top() + 3.0 * s + fs * 0.55);
                let a = fs * 0.42;
                let tri = if d > 0 {
                    vec![c + Vec2::new(0.0, -a), c + Vec2::new(a, a * 0.7), c + Vec2::new(-a, a * 0.7)]
                } else {
                    vec![c + Vec2::new(-a, -a * 0.7), c + Vec2::new(a, -a * 0.7), c + Vec2::new(0.0, a)]
                };
                p.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
                p.text(c + Vec2::new(a + 3.0 * s, 0.0), Align2::LEFT_CENTER, tr(format!("{}", d.abs())), FontId::proportional(fs), col);
            }
            let mut nx = row.left() + 72.0 * s;
            if opts.photos {
                let ph = row_h - 14.0 * s;
                let photo = Rect::from_min_size(Pos2::new(nx, cy - ph / 2.0), Vec2::new(ph * 1.55, ph));
                paint_photo(ui, photo, tex.get(&i).and_then(|t| t.as_ref()), self.car_color_of(i), 8);
                // the driver's profile picture on the right corner of the car (pit countdowns cover it)
                if let Some(face) = self.board_faces.get(&i) {
                    let size = (ph * 0.66).min(54.0 * s);
                    let a = Rect::from_center_size(Pos2::new(photo.right() - size * 0.28, photo.bottom() - size * 0.42), Vec2::splat(size));
                    paint_avatar(p, a, Some(face), &car.name, color);
                }
                if opts.numbers {
                    let bs = (30.0 * s).min(ph * 0.42);
                    let badge = Rect::from_min_size(photo.left_bottom() + Vec2::new(-6.0 * s, -bs + 4.0 * s), Vec2::splat(bs));
                    p.rect_filled(badge, CornerRadius::same(6), color);
                    p.text(badge.center(), Align2::CENTER_CENTER, tr(format!("{}", i + 1)), FontId::proportional(bs * 0.63), ink_on(color));
                }
                let now = Instant::now();
                if let Some(left) = car.stop_go_left(now) {
                    // Big countdown on the photo while the driver waits in the box.
                    p.rect_filled(photo, CornerRadius::same(8), Color32::from_rgba_unmultiplied(20, 60, 140, 215));
                    p.text(photo.center() - Vec2::new(0.0, ph * 0.12), Align2::CENTER_CENTER, tr(format!("{}", left.ceil() as u32)), FontId::proportional(ph * 0.62), Color32::WHITE);
                    p.text(photo.center() + Vec2::new(0.0, ph * 0.32), Align2::CENTER_CENTER, tr("WAIT"), FontId::proportional(ph * 0.18), Color32::WHITE);
                } else if car.show_go(now) {
                    p.rect_filled(photo, CornerRadius::same(8), Color32::from_rgba_unmultiplied(30, 150, 70, 225));
                    p.text(photo.center(), Align2::CENTER_CENTER, tr("GO!"), FontId::proportional(ph * 0.5), Color32::WHITE);
                } else if let Some(left) = car.tyre_change_left(now, self.race.tyres.change_secs as f32) {
                    // Tyre change countdown while the car stands in the box.
                    p.rect_filled(photo, CornerRadius::same(8), Color32::from_rgba_unmultiplied(20, 20, 26, 220));
                    p.text(photo.center() - Vec2::new(0.0, ph * 0.12), Align2::CENTER_CENTER, tr(format!("{}", left.ceil() as u32)), FontId::proportional(ph * 0.62), ACCENT);
                    p.text(photo.center() + Vec2::new(0.0, ph * 0.32), Align2::CENTER_CENTER, tr("TYRES"), FontId::proportional(ph * 0.18), Color32::WHITE);
                } else if car.show_new_tyres(now) {
                    p.rect_filled(photo, CornerRadius::same(8), Color32::from_rgba_unmultiplied(30, 150, 70, 225));
                    p.text(photo.center(), Align2::CENTER_CENTER, tr("NEW TYRES"), FontId::proportional(ph * 0.22), Color32::WHITE);
                } else if car.in_pit {
                    let pr = Rect::from_center_size(Pos2::new(photo.right() - 22.0 * s, photo.top() + 14.0 * s), Vec2::new(40.0 * s, 22.0 * s));
                    p.rect_filled(pr, CornerRadius::same(4), ACCENT);
                    p.text(pr.center(), Align2::CENTER_CENTER, tr("PIT"), FontId::proportional(14.0 * s), Color32::BLACK);
                }
                nx = photo.right() + 18.0 * s;
            } else {
                let bs = (34.0 * s).min(row_h * 0.6);
                let badge = if opts.numbers {
                    let badge = Rect::from_center_size(Pos2::new(nx + bs / 2.0, cy), Vec2::splat(bs));
                    p.rect_filled(badge, CornerRadius::same(6), color);
                    p.text(badge.center(), Align2::CENTER_CENTER, tr(format!("{}", i + 1)), FontId::proportional(bs * 0.6), ink_on(color));
                    badge
                } else {
                    Rect::from_center_size(Pos2::new(nx - 8.0 * s, cy), Vec2::new(0.0, bs))
                };
                if car.in_pit {
                    let pr = Rect::from_center_size(Pos2::new(badge.right() + 28.0 * s, cy), Vec2::new(40.0 * s, 22.0 * s));
                    p.rect_filled(pr, CornerRadius::same(4), ACCENT);
                    p.text(pr.center(), Align2::CENTER_CENTER, tr("PIT"), FontId::proportional(14.0 * s), Color32::BLACK);
                    nx = pr.right() + 14.0 * s;
                } else {
                    nx = badge.right() + 16.0 * s;
                }
            }
            let mut name = car.name.clone();
            if car.finished && car.out_at.is_none() {
                name.push_str("  🏁");
            }
            let mut tag = car.penalty_tag();
            // Endurance: compulsory pit stops made so far, small in the top right corner of the row.
            if let Mode::Endurance { stops, .. } = self.race.mode {
                if stops > 0 {
                    let done = car.pit_stops.min(stops);
                    let col = if done >= stops { GOOD } else { ACCENT };
                    let txt = if done >= stops { format!("🔧 PIT STOPS {done}/{stops} ✔") } else { format!("🔧 PIT STOPS {done}/{stops}") };
                    p.text(Pos2::new(right - 12.0 * s, row.top() + 4.0 * s), Align2::RIGHT_TOP, tr(txt), FontId::proportional((big * 0.3).max(9.0 * s)), col);
                }
            }
            if car.out_at.is_some() {
                tag = None;
            }
            // Tyre gauge just left of the LAPS column.
            let show_tyres = opts.tyres && self.race.tyres.enabled;
            let tyre_r = (row_h * 0.32).min(28.0 * s);
            let tyre_room = if show_tyres { tyre_r * 2.0 + 14.0 * s } else { 0.0 };
            if show_tyres {
                let c = Pos2::new(x_laps - big * 1.4 - tyre_r, cy);
                crate::tyres_page::paint_tyre(p, c, tyre_r, car.tyre, true);
                crate::tyres_page::paint_tyre_kind(p, c, tyre_r, car.tyre_kind);
            }
            // without car photos the driver's profile picture goes in front of the name
            if let Some(face) = self.board_faces.get(&i).filter(|_| !opts.photos) {
                let size = (row_h * 0.72).min(58.0 * s);
                let a = Rect::from_min_size(Pos2::new(nx - 4.0 * s, cy - size / 2.0), Vec2::splat(size));
                paint_avatar(p, a, Some(face), &car.name, color);
                nx = a.right() + 12.0 * s;
            }
            let name_col = if car.dsq || car.out_at.is_some() { DIM } else { TEXT };
            let model = if opts.car_names { self.car_name(i) } else { None };
            let (name_y, sub_y) = if model.is_some() || tag.is_some() { (cy - big * 0.28, cy + big * 0.45) } else { (cy, cy) };
            let name_rect = p.text(Pos2::new(nx, name_y), Align2::LEFT_CENTER, tr(name), FontId::proportional(big * 0.85), name_col);
            let mut sub_x = nx;
            if let Some(m) = model {
                let mr = p.text(Pos2::new(nx, sub_y), Align2::LEFT_CENTER, tr(m), FontId::proportional(big * 0.42), DIM);
                sub_x = mr.right() + 10.0 * s;
            }
            // The pill goes behind the name (usually short); behind the car name if there is more room there.
            let (sub_x, sub_y) = if name_rect.right() < sub_x { (name_rect.right() + 12.0 * s, name_y) } else { (sub_x, sub_y) };
            // penalty pill, e.g. "+5 s  −1 lap"
            if let Some(t) = tag {
                let now = Instant::now();
                let col = if car.dsq || car.out_at.is_some() {
                    BAD
                } else if car.stop_go_left(now).is_some() {
                    Color32::from_rgb(90, 160, 255)
                } else if car.show_go(now) {
                    GOOD
                } else {
                    ACCENT
                };
                let font = FontId::proportional(big * 0.36);
                // Keep the pill clear of the LAPS column (and the tyre); shorten with "…" if needed.
                let max_w = (x_laps - big * 1.4 - tyre_room - sub_x - 12.0 * s).max(30.0 * s);
                let mut job = egui::text::LayoutJob::simple_singleline(tr(t), font, Color32::BLACK);
                job.wrap = egui::text::TextWrapping { max_width: max_w, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                let galley = p.layout_job(job);
                let pill = Rect::from_min_size(Pos2::new(sub_x, sub_y - galley.size().y / 2.0 - 2.0 * s), galley.size() + Vec2::new(12.0 * s, 4.0 * s));
                p.rect_filled(pill, CornerRadius::same(4), col);
                p.galley(pill.min + Vec2::new(6.0 * s, 2.0 * s), galley, Color32::BLACK);
            }
            let mono = FontId::monospace(big * 0.72);
            p.text(Pos2::new(x_laps, cy), Align2::RIGHT_CENTER, tr(car.lap_count().to_string()), FontId::proportional(big), TEXT);
            let is_fastest = self.race.best_overall.map(|(c, _)| c) == Some(i);
            let last = car.last();
            let last_col = if last.is_some() && last == car.best { if is_fastest { PURPLE } else { GOOD } } else { TEXT };
            if let Some(xl) = x_last {
                p.text(Pos2::new(xl, cy), Align2::RIGHT_CENTER, tr(last.map(fmt_ms).unwrap_or("–".into())), mono.clone(), last_col);
            }
            if let Some(xb) = x_best {
                p.text(Pos2::new(xb, cy), Align2::RIGHT_CENTER, tr(car.best.map(fmt_ms).unwrap_or("–".into())), mono.clone(), if is_fastest { PURPLE } else { TEXT });
            }
            if let Some(xg) = x_gap {
                p.text(Pos2::new(xg, cy), Align2::RIGHT_CENTER, tr(self.race.gap(leader, i)), FontId::monospace(big * 0.5), DIM);
            }
            if opts.fuel {
                let fw = (right - 14.0 * s - nx).max(10.0);
                let fy = row.bottom() - 9.0 * s;
                let frac = car.fuel as f32 / 15.0;
                let fcol = if frac < 0.25 { BAD } else if frac < 0.5 { ACCENT } else { GOOD };
                p.rect_filled(Rect::from_min_size(Pos2::new(nx, fy), Vec2::new(fw, 4.0 * s)), CornerRadius::same(2), Color32::from_rgb(50, 54, 66));
                p.rect_filled(Rect::from_min_size(Pos2::new(nx, fy), Vec2::new(fw * frac, 4.0 * s)), CornerRadius::same(2), fcol);
            }
            // The tank is empty: laps don't count until the car is refuelled.
            if car.blocked == 1 && !car.dsq {
                let pos = Pos2::new(right - 14.0 * s, row.bottom() - 17.0 * s);
                let g = p.layout_no_wrap(tr("⛽ TANK EMPTY – LAPS DON'T COUNT"), FontId::proportional((big * 0.36).max(10.0)), Color32::WHITE);
                let r = Rect::from_min_size(pos - Vec2::new(g.size().x + 12.0 * s, g.size().y * 0.5 + 2.0 * s), g.size() + Vec2::new(12.0 * s, 4.0 * s));
                p.rect_filled(r, CornerRadius::same(4), BAD);
                p.galley(r.min + Vec2::new(6.0 * s, 2.0 * s), g, Color32::WHITE);
            }
            y += row_h + gap;
        }
    }
}

/// A message without its own leading symbol (the ticker draws one in front).
fn strip_icon(msg: &str) -> &str {
    msg.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '"' && c != '(')
}
