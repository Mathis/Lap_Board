//! The Session page, made of blocks the person arranges: session type,
//! weather, track control, safety car, tyre wear, race screen, penalties and
//! a block of quick links to other pages. "Customize" shows arrows to move
//! a block, ✖ to hide it, and which pages the quick links lead to.

use super::*;

/// One block of the Session page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Block {
    SessionType,
    Weather,
    TrackControl,
    SafetyCar,
    Tyres,
    Screen,
    Penalties,
    Links,
    Fuel,
}

impl Block {
    pub const ALL: [Block; 9] = [
        Block::SessionType,
        Block::Weather,
        Block::TrackControl,
        Block::SafetyCar,
        Block::Tyres,
        Block::Screen,
        Block::Penalties,
        Block::Links,
        Block::Fuel,
    ];

    /// Blocks that existed before a page file listed which blocks it knew: newer ones are shown.
    const FIRST: [Block; 8] =
        [Block::SessionType, Block::Weather, Block::TrackControl, Block::SafetyCar, Block::Tyres, Block::Screen, Block::Penalties, Block::Links];

    fn key(self) -> &'static str {
        match self {
            Block::SessionType => "type",
            Block::Weather => "weather",
            Block::TrackControl => "track",
            Block::SafetyCar => "safety",
            Block::Tyres => "tyres",
            Block::Screen => "screen",
            Block::Penalties => "penalties",
            Block::Links => "links",
            Block::Fuel => "fuel",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Block::SessionType => "SESSION TYPE",
            Block::Weather => "WEATHER",
            Block::TrackControl => "TRACK CONTROL",
            Block::SafetyCar => "SAFETY CAR",
            Block::Tyres => "TYRE WEAR",
            Block::Screen => "SESSION SCREEN",
            Block::Penalties => "PENALTIES",
            Block::Links => "QUICK LINKS",
            Block::Fuel => "FUEL",
        }
    }
}

/// Every page a quick link can lead to (in tab order).
const LINKABLE: [Page; 12] = [
    Page::Championship,
    Page::Garage,
    Page::Vehicles,
    Page::Assign,
    Page::Layout,
    Page::Tuning,
    Page::Tyres,
    Page::Penalties,
    Page::Stats,
    Page::Tracks,
    Page::Announce,
    Page::TrackData,
];

fn page_key(p: Page) -> &'static str {
    match p {
        Page::Session => "session",
        Page::Championship => "championship",
        Page::Garage => "drivers",
        Page::Layout => "layout",
        Page::Tuning => "tuning",
        Page::Penalties => "penalties",
        Page::Tyres => "tyres",
        Page::TrackData => "data",
        Page::Stats => "stats",
        Page::Tracks => "tracks",
        Page::Assign => "assign",
        Page::Vehicles => "vehicles",
        Page::Announce => "announce",
    }
}

/// Where each block sits (three columns, top to bottom) and where the quick links lead.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SessionLayout {
    pub cols: [Vec<Block>; 3],
    pub links: Vec<Page>,
}

impl Default for SessionLayout {
    fn default() -> Self {
        SessionLayout {
            cols: [
                vec![Block::SessionType, Block::Weather, Block::Fuel],
                vec![Block::TrackControl, Block::SafetyCar, Block::Tyres],
                vec![Block::Screen, Block::Links, Block::Penalties],
            ],
            links: vec![Page::Garage, Page::Assign, Page::Tyres, Page::Penalties, Page::Stats, Page::Announce],
        }
    }
}

impl SessionLayout {
    fn file() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(std::path::PathBuf::from(base).join("LapBoard").join("session_page.txt"))
    }

    pub fn load() -> SessionLayout {
        let Some(text) = Self::file().and_then(|p| std::fs::read_to_string(p).ok()) else { return SessionLayout::default() };
        Self::parse(&text)
    }

    fn parse(text: &str) -> SessionLayout {
        let mut s = SessionLayout { cols: [Vec::new(), Vec::new(), Vec::new()], links: Vec::new() };
        let mut any = false;
        let mut known: Vec<Block> = Block::FIRST.to_vec();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["col", n, list] => {
                    let Ok(n) = n.parse::<usize>() else { continue };
                    if n < 3 {
                        any = true;
                        for k in list.split(',') {
                            if let Some(&b) = Block::ALL.iter().find(|b| b.key() == k) {
                                // a block is only shown once
                                if !s.cols.iter().any(|c| c.contains(&b)) {
                                    s.cols[n].push(b);
                                }
                            }
                        }
                    }
                }
                ["col", _] => any = true,
                ["known", list] => {
                    known = Block::ALL.iter().copied().filter(|b| list.split(',').any(|k| k == b.key())).collect();
                }
                ["links", list] => {
                    for k in list.split(',') {
                        if let Some(&p) = LINKABLE.iter().find(|p| page_key(**p) == k) {
                            if !s.links.contains(&p) {
                                s.links.push(p);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if !any {
            return SessionLayout::default();
        }
        // blocks added to the app after the page was saved: shown, in the shortest column
        for b in Block::ALL {
            if !known.contains(&b) {
                s.apply(b, Move::Show);
            }
        }
        s
    }

    fn text(&self) -> String {
        let mut t = String::new();
        for (n, c) in self.cols.iter().enumerate() {
            let list: Vec<&str> = c.iter().map(|b| b.key()).collect();
            t.push_str(&format!("col\t{n}\t{}\n", list.join(",")));
        }
        let links: Vec<&str> = self.links.iter().map(|p| page_key(*p)).collect();
        t.push_str(&format!("links\t{}\n", links.join(",")));
        let known: Vec<&str> = Block::ALL.iter().map(|b| b.key()).collect();
        t.push_str(&format!("known\t{}\n", known.join(",")));
        t
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.text());
    }

    /// Blocks not on the page.
    pub fn hidden(&self) -> Vec<Block> {
        Block::ALL.iter().copied().filter(|b| !self.cols.iter().any(|c| c.contains(b))).collect()
    }

    fn find(&self, b: Block) -> Option<(usize, usize)> {
        self.cols.iter().enumerate().find_map(|(c, col)| col.iter().position(|&x| x == b).map(|r| (c, r)))
    }

    /// Carry out one change from the arrows.
    pub fn apply(&mut self, b: Block, m: Move) {
        if let Move::Show = m {
            if self.find(b).is_none() {
                let shortest = (0..3).min_by_key(|&c| self.cols[c].len()).unwrap_or(0);
                self.cols[shortest].push(b);
            }
            return;
        }
        let Some((c, r)) = self.find(b) else { return };
        match m {
            Move::Up if r > 0 => self.cols[c].swap(r, r - 1),
            Move::Down if r + 1 < self.cols[c].len() => self.cols[c].swap(r, r + 1),
            Move::Left | Move::Right => {
                let to = if m == Move::Left { c.checked_sub(1) } else { (c < 2).then_some(c + 1) };
                if let Some(to) = to {
                    self.cols[c].remove(r);
                    let at = r.min(self.cols[to].len());
                    self.cols[to].insert(at, b);
                }
            }
            Move::Hide => {
                self.cols[c].remove(r);
            }
            _ => {}
        }
    }
}

/// A change made with the small buttons while customizing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Move {
    Up,
    Down,
    Left,
    Right,
    Hide,
    Show,
}

/// A small square button with a drawn arrow (or ✖ for hiding); greyed out when it can't be used.
fn move_button(ui: &mut egui::Ui, on: bool, m: Move) -> egui::Response {
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(24.0, 22.0), sense);
    let p = ui.painter();
    let fill = if !on {
        Color32::from_rgb(34, 38, 48)
    } else if resp.hovered() {
        if m == Move::Hide { BAD } else { Color32::from_rgb(70, 110, 190) }
    } else {
        Color32::from_rgb(50, 56, 72)
    };
    p.rect_filled(r, CornerRadius::same(4), fill);
    let ink = if on { TEXT } else { Color32::from_gray(80) };
    let c = r.center();
    let s = 4.5;
    let tri = match m {
        Move::Up => Some([c + Vec2::new(0.0, -s), c + Vec2::new(s, s * 0.7), c + Vec2::new(-s, s * 0.7)]),
        Move::Down => Some([c + Vec2::new(0.0, s), c + Vec2::new(-s, -s * 0.7), c + Vec2::new(s, -s * 0.7)]),
        Move::Left => Some([c + Vec2::new(-s, 0.0), c + Vec2::new(s * 0.7, -s), c + Vec2::new(s * 0.7, s)]),
        Move::Right => Some([c + Vec2::new(s, 0.0), c + Vec2::new(-s * 0.7, s), c + Vec2::new(-s * 0.7, -s)]),
        _ => None,
    };
    match tri {
        Some(t) => {
            p.add(egui::Shape::convex_polygon(t.to_vec(), ink, Stroke::NONE));
        }
        None => {
            p.text(c, Align2::CENTER_CENTER, "✖", FontId::proportional(11.0), ink);
        }
    }
    resp
}

impl App {
    /// The Session page: header, the blocks in three columns.
    pub(crate) fn session_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            page_title(ui, Page::Session, "Session settings");
            ui.add_space(14.0);
            let w = (ui.available_width() - 200.0).max(100.0);
            ui.allocate_ui_with_layout(Vec2::new(w, 38.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(tr("Set up the session here. Lap times and standings are shown on the session screen.")).color(DIM)).wrap());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (text, fill) = if self.sess_edit {
                    (tr("✔ Done"), Color32::from_rgb(40, 130, 70))
                } else {
                    (tr("✏ Customize page"), Color32::from_rgb(44, 50, 66))
                };
                if ui
                    .add(egui::Button::new(RichText::new(text).size(14.0)).fill(fill).min_size(Vec2::new(170.0, 30.0)))
                    .on_hover_text(tr("Move, hide and show the blocks of this page and choose the quick links"))
                    .clicked()
                {
                    self.sess_edit = !self.sess_edit;
                }
            });
        });
        if self.champ_phase != champ_page::Phase::Off {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("🏆 A championship session is running – it is controlled on the Championship page.")).color(ACCENT));
                if ui.button(tr("Go there")).clicked() {
                    self.page = Page::Championship;
                }
            });
        }
        self.quali_banner(ui);
        let mut moves: Vec<(Block, Move)> = Vec::new();
        if self.sess_edit {
            self.customize_bar(ui, &mut moves);
        }
        ui.add_space(4.0);
        let total = ui.available_width();
        let gap = 16.0 + 2.0 * ui.spacing().item_spacing.x;
        let col_w = ((total - 2.0 * gap) / 3.0).floor() - 1.0;
        let cols = self.sess_layout.cols.clone();
        egui::ScrollArea::vertical().id_salt("session-page").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for (c, col) in cols.iter().enumerate() {
                    if c > 0 {
                        ui.add_space(16.0);
                    }
                    ui.allocate_ui_with_layout(Vec2::new(col_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(col_w);
                        if col.is_empty() && self.sess_edit {
                            ui.label(RichText::new(tr("Empty column – move a block here with the arrows.")).size(12.0).color(DIM));
                        }
                        for (r, &b) in col.iter().enumerate() {
                            let pos = (c, r, col.len());
                            self.block_card(ui, b, col_w, pos, &mut moves);
                            ui.add_space(14.0);
                        }
                    });
                }
            });
        });
        if !moves.is_empty() {
            for (b, m) in moves {
                self.sess_layout.apply(b, m);
            }
            if self.screenshot.is_none() {
                self.sess_layout.save();
            }
        }
    }

    /// While customizing: what to do, hidden blocks to show again, back to standard.
    fn customize_bar(&mut self, ui: &mut egui::Ui, moves: &mut Vec<(Block, Move)>) {
        egui::Frame::new()
            .fill(Color32::from_rgb(30, 36, 52))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(70, 110, 190)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("✏ Customize:")).strong().color(Color32::from_rgb(140, 180, 255)));
                    ui.label(RichText::new(tr("The arrows move a block to another column or up and down, ✖ hides it.")).color(TEXT));
                });
                ui.horizontal_wrapped(|ui| {
                    let hidden = self.sess_layout.hidden();
                    if hidden.is_empty() {
                        ui.label(RichText::new(tr("All blocks are shown.")).size(12.5).color(DIM));
                    } else {
                        ui.label(RichText::new(tr("Hidden:")).size(12.5).color(DIM));
                        for b in hidden {
                            if ui.button(tr(format!("+ {}", tr(b.title())))).on_hover_text(tr("Show this block again")).clicked() {
                                moves.push((b, Move::Show));
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("↺ Standard")).on_hover_text(tr("Put every block back where it was")).clicked() {
                            self.sess_layout = SessionLayout::default();
                            if self.screenshot.is_none() {
                                self.sess_layout.save();
                            }
                        }
                    });
                });
            });
        ui.add_space(6.0);
    }

    /// One block as a card; while customizing with its arrows on top.
    fn block_card(&mut self, ui: &mut egui::Ui, b: Block, col_w: f32, (c, r, n): (usize, usize, usize), moves: &mut Vec<(Block, Move)>) {
        let edit = self.sess_edit;
        egui::Frame::new()
            .fill(PANEL)
            .stroke(if edit { Stroke::new(1.5_f32, Color32::from_rgb(70, 110, 190)) } else { Stroke::new(1.0_f32, CARD_EDGE) })
            .shadow(CARD_SHADOW)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(col_w - 28.0);
                ui.horizontal(|ui| {
                    card_head(ui, b.title());
                    if edit {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            let mut btn = |ui: &mut egui::Ui, on: bool, tip: &str, m: Move| {
                                if move_button(ui, on, m).on_hover_text(tr(tip)).clicked() {
                                    moves.push((b, m));
                                }
                            };
                            btn(ui, true, "Hide this block", Move::Hide);
                            btn(ui, c < 2, "To the column on the right", Move::Right);
                            btn(ui, r + 1 < n, "Down", Move::Down);
                            btn(ui, r > 0, "Up", Move::Up);
                            btn(ui, c > 0, "To the column on the left", Move::Left);
                        });
                    }
                });
                let w = col_w - 28.0;
                match b {
                    Block::SessionType => self.block_session_type(ui, w),
                    Block::Weather => self.weather_settings(ui, col_w - 14.0),
                    Block::TrackControl => self.block_track_control(ui, w),
                    Block::SafetyCar => self.safety_car_ui(ui, w),
                    Block::Tyres => self.block_tyres(ui, col_w),
                    Block::Screen => self.block_screen(ui, w),
                    Block::Penalties => self.quick_penalties(ui, w),
                    Block::Links => self.block_links(ui, w),
                    Block::Fuel => self.block_fuel(ui, w),
                }
            });
    }

    fn block_session_type(&mut self, ui: &mut egui::Ui, w: f32) {
        self.race_type_ui(ui);
        let training = matches!(self.race.mode, Mode::Training);
        ui.add_space(10.0);
        let in_champ = self.champ_phase != champ_page::Phase::Off;
        let set_up = egui::Button::new(RichText::new(tr("🏁 Set up new session…")).size(16.0).strong().color(Color32::WHITE))
            .fill(Color32::from_rgb(40, 130, 70))
            .min_size(Vec2::new(w, 40.0));
        if ui
            .add_enabled(!in_champ, set_up)
            .on_hover_text(tr("Prepare type, track, drivers, weather and tyres – the race only starts after you confirm"))
            .clicked()
        {
            self.open_setup();
        }
        ui.add_space(4.0);
        if ui.add_sized([w, 30.0], egui::Button::new(RichText::new(tr("⟲ New session (clear all times)")).size(13.5))).clicked() {
            self.new_race();
        }
        // ---- end of the race
        if !training {
            ui.add_space(8.0);
            let home = self.race.finish_order.len();
            let racing = self.race.standings().len();
            if self.race.is_over() {
                ui.label(RichText::new(tr("🏁 Race over – the result is final.")).color(GOOD));
            } else {
                let b = egui::Button::new(RichText::new(tr("🏁 End race now")).size(15.0)).fill(Color32::from_rgb(120, 40, 40));
                if ui
                    .add_enabled(!in_champ, b.min_size(Vec2::new(w, 34.0)))
                    .on_hover_text(tr("No more laps count; cars still on track are ranked by laps driven"))
                    .on_disabled_hover_text(tr("In a championship, end the race on the Championship page"))
                    .clicked()
                {
                    self.race.end_race();
                    self.race_log.push("Race ended by race control".into());
                    self.push_log("Race ended by race control.".into());
                }
                if home > 0 {
                    ui.label(RichText::new(tr(format!("{home} of {racing} cars have finished"))).size(12.5).color(ACCENT));
                } else {
                    ui.label(
                        RichText::new(tr(match self.race.mode {
                            Mode::Race { .. } => "The race ends by itself: the first has all laps, the others finish their lap.",
                            Mode::Knockout { .. } => "The race ends by itself when only one car is left.",
                            Mode::Pursuit { .. } => "The race ends by itself when one car catches the other.",
                            _ => "The race ends by itself when time is up and every car has finished its lap.",
                        }))
                        .size(12.0)
                        .color(DIM),
                    );
                }
            }
        }
    }

    fn block_track_control(&mut self, ui: &mut egui::Ui, w: f32) {
        let online = matches!(self.conn, Conn::Online(_));
        if ui
            .add_enabled(online, egui::Button::new(RichText::new(tr("⚑ Start lights")).size(15.0)).min_size(Vec2::new(w, 34.0)))
            .on_hover_text(tr("Presses the Start button on the Control Unit"))
            .clicked()
        {
            self.send(Command::Start);
        }
        if ui.add_enabled(online, egui::Button::new(RichText::new(tr("Pace car / ESC")).size(15.0)).min_size(Vec2::new(w, 34.0))).clicked() {
            self.send(Command::Esc);
        }
        if !online {
            ui.label(RichText::new(tr("Connect to the track (top right) to use these buttons.")).size(12.0).color(DIM));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Start lights")).color(DIM));
            self.start_lights(ui);
        });
        if self.race.has_status {
            let m = self.race.status.mode;
            let found: Vec<&str> = [
                (protocol::MODE_LAP_COUNTER, "lap counter"),
                (protocol::MODE_PIT_LANE, "pit lane"),
                (protocol::MODE_REAL, "real fuel mode"),
                (protocol::MODE_FUEL, "fuel mode"),
            ]
            .iter()
            .filter(|(f, _)| m & f != 0)
            .map(|(_, n)| *n)
            .collect();
            if !found.is_empty() {
                ui.label(RichText::new(tr(format!("Track reports: {}", found.join(", ")))).size(12.0).color(DIM));
            }
        }
    }

    fn block_tyres(&mut self, ui: &mut egui::Ui, col_w: f32) {
        let mut changed = ui.checkbox(&mut self.race.tyres.enabled, tr("Tyres wear out")).changed();
        if self.race.tyres.enabled {
            changed |= self.wear_slider(ui, col_w - 120.0);
            ui.add_space(4.0);
            // every car's tyres at a glance
            let cars: Vec<usize> = (0..6).filter(|&i| self.race.cars[i].active).collect();
            if !cars.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for i in cars {
                        let pct = self.race.cars[i].tyre;
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(54.0, 40.0), Sense::hover());
                        let col = self.color_of(i);
                        ui.painter().rect_filled(Rect::from_min_size(r.min + Vec2::new(0.0, 12.0), Vec2::new(4.0, 16.0)), 1.0, col);
                        tyres_page::paint_tyre(ui.painter(), r.center() + Vec2::new(6.0, 0.0), 18.0, pct, true);
                        tyres_page::paint_tyre_kind(ui.painter(), r.center() + Vec2::new(6.0, 0.0), 18.0, self.race.cars[i].tyre_kind);
                        resp.on_hover_text(tr(format!("{}: tyres {:.0} %", self.race.cars[i].name, pct)));
                    }
                });
            }
            ui.add_space(4.0);
            changed |= self.worn_power_ui(ui, (col_w - 130.0).max(80.0));
            ui.add_space(4.0);
            changed |= ui.checkbox(&mut self.race.tyres.change_in_pits, tr("New tyres in the pit lane")).changed();
            if self.race.tyres.change_in_pits {
                ui.horizontal(|ui| {
                    ui.label(tr("Time in the box"));
                    ui.spacing_mut().slider_width = (col_w - 230.0).max(80.0);
                    changed |= ui.add(egui::Slider::new(&mut self.race.tyres.change_secs, 0..=15).suffix(tr(" s"))).changed();
                });
                let secs = self.race.tyres.change_secs;
                let hint = if secs == 0 {
                    "New tyres as soon as a car enters the pit lane.".to_string()
                } else {
                    format!("A car must stand {secs} s in the pit lane to get new tyres.")
                };
                ui.label(RichText::new(tr(hint)).size(12.0).color(DIM));
            } else {
                ui.label(RichText::new(tr("Tyres are only changed by hand.")).size(12.0).color(DIM));
            }
        }
        if ui.button(tr("🔧 Tyre change & settings…")).clicked() {
            self.page = Page::Tyres;
        }
        if changed && self.screenshot.is_none() {
            self.race.tyres.save();
        }
    }

    fn block_screen(&mut self, ui: &mut egui::Ui, bw: f32) {
        ui.label(RichText::new(tr("Shows standings, lap times, fuel and the fastest lap. Put it on a TV or second monitor.")).size(12.5).color(DIM));
        ui.add_space(6.0);
        let half = ((bw - ui.spacing().item_spacing.x) / 2.0).floor();
        let tip = "Tip: drag the window to the other screen first. F11 or a double-click switches full screen.";
        ui.horizontal(|ui| {
            let label = if self.second_screen { "Close screen" } else { "📺 Open screen" };
            let w = if self.second_screen { half } else { bw };
            if ui.add(egui::Button::new(RichText::new(tr(label)).size(15.0)).min_size(Vec2::new(w, 32.0))).on_hover_text(tr(tip)).clicked() {
                self.second_screen = !self.second_screen;
                self.second_full = false;
            }
            if self.second_screen {
                let fl = if self.second_full { "Leave full screen" } else { "Full screen" };
                if ui.add(egui::Button::new(RichText::new(tr(fl)).size(15.0)).min_size(Vec2::new(half, 32.0))).on_hover_text(tr(tip)).clicked() {
                    self.second_full = !self.second_full;
                    self.full_changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new(tr("🎨 Customize…")).size(15.0)).min_size(Vec2::new(half, 32.0))).on_hover_text(tr("Choose what the session screen shows")).clicked() {
                self.page = Page::Layout;
            }
            // A one-line status so you can see it is running.
            let n = self.race.standings().len();
            let state = match (self.race.final_winner(), n) {
                (Some(w), _) => format!("Finished – {} won", self.race.cars[w].name),
                (None, 0) => "Waiting for cars".to_string(),
                (None, n) => format!("Running · {n} cars"),
            };
            ui.label(RichText::new(tr(state)).color(if n > 0 { GOOD } else { DIM }));
        });
    }

    /// How fast the cars use fuel, and every car's tank at a glance.
    fn block_fuel(&mut self, ui: &mut egui::Ui, w: f32) {
        use crate::tuning_page::{save_fuel_rate, FUEL_RATE_MAX, FUEL_RATE_MIN};
        let mut rate = self.fuel_rate;
        let mut commit = false;
        ui.horizontal(|ui| {
            ui.label(tr("Fuel use"));
            ui.spacing_mut().slider_width = (w - 260.0).max(70.0);
            let r = ui.add(egui::Slider::new(&mut rate, FUEL_RATE_MIN..=FUEL_RATE_MAX).step_by(5.0).suffix(" %"));
            commit |= r.drag_stopped() || (r.changed() && !r.dragged());
            if ui.small_button("100 %").on_hover_text(tr("Normal fuel use")).clicked() {
                rate = 100;
                commit = true;
            }
        });
        let hint = match rate {
            100 => tr("Normal fuel use."),
            r if r > 100 => tr(format!("Faster: the tank is empty about {:.1}× as fast.", r as f32 / 100.0)),
            r => tr(format!("Slower: a tank lasts about {:.1}× as long.", 100.0 / r as f32)),
        };
        ui.label(RichText::new(hint).size(12.5).color(if rate == 100 { DIM } else { ACCENT }));
        if self.demo.is_some() {
            // the demo uses about 0.85 % of the tank per lap and stops at about 17 %
            let laps = 1250.0 / (0.85 * rate as f32);
            ui.label(RichText::new(tr(format!("Demo: about {:.0} laps on a full tank.", laps))).size(12.0).color(DIM));
        }
        ui.label(
            RichText::new(tr("On the track the app changes every car's tank on the Control Unit: faster = smaller tank, slower = bigger tank up to full. Needs the fuel mode of the Control Unit."))
                .size(12.0)
                .color(DIM),
        );
        // every car's tank at a glance
        let cars: Vec<usize> = (0..6).filter(|&i| self.race.cars[i].active).collect();
        if !cars.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for i in cars {
                    let f = self.race.cars[i].fuel.min(15) as f32 / 15.0;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(40.0, 46.0), Sense::hover());
                    let p = ui.painter();
                    let tank = Rect::from_min_size(r.min + Vec2::new(10.0, 2.0), Vec2::new(18.0, 30.0));
                    p.rect_filled(tank, CornerRadius::same(4), Color32::from_rgb(40, 44, 56));
                    let fill = Rect::from_min_max(Pos2::new(tank.left(), tank.bottom() - tank.height() * f), tank.max);
                    let col = if f < 0.25 { BAD } else if f < 0.5 { ACCENT } else { GOOD };
                    p.rect_filled(fill, CornerRadius::same(4), col);
                    p.rect_stroke(tank, CornerRadius::same(4), Stroke::new(1.0_f32, Color32::from_gray(90)), egui::StrokeKind::Inside);
                    let badge = Rect::from_center_size(Pos2::new(tank.center().x, r.bottom() - 6.0), Vec2::new(18.0, 12.0));
                    let c = self.color_of(i);
                    p.rect_filled(badge, CornerRadius::same(3), c);
                    p.text(badge.center(), Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(10.0), ink_on(c));
                    resp.on_hover_text(tr(format!("{}: tank {:.0} %", self.race.cars[i].name, f * 100.0)));
                }
            });
        }
        if rate != self.fuel_rate {
            self.fuel_rate = rate;
        }
        if commit {
            if self.screenshot.is_none() {
                save_fuel_rate(self.fuel_rate);
            }
            // the real track gets the new tank sizes right away
            if matches!(self.conn, Conn::Online(_)) {
                self.send_all_tunes();
            }
            self.push_log(format!("Fuel use: {} %", self.fuel_rate));
        }
    }

    /// Buttons that lead to other pages; while customizing, which pages they are.
    fn block_links(&mut self, ui: &mut egui::Ui, w: f32) {
        if self.sess_edit {
            ui.label(RichText::new(tr("Tick the pages this block leads to:")).size(12.5).color(DIM));
            let mut changed = false;
            egui::Grid::new("link-picks").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                for (k, p) in LINKABLE.iter().enumerate() {
                    let (icon, name, _) = page_meta(*p);
                    let mut on = self.sess_layout.links.contains(p);
                    if ui.checkbox(&mut on, format!("{} {}", tr(icon), tr(name))).changed() {
                        if on {
                            self.sess_layout.links.push(*p);
                        } else {
                            self.sess_layout.links.retain(|x| x != p);
                        }
                        changed = true;
                    }
                    if k % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
            if changed && self.screenshot.is_none() {
                self.sess_layout.save();
            }
            return;
        }
        if self.sess_layout.links.is_empty() {
            ui.label(RichText::new(tr("No links yet – press \"Customize page\" to choose some.")).size(12.5).color(DIM));
            return;
        }
        let half = ((w - 8.0) / 2.0).floor();
        let links = self.sess_layout.links.clone();
        for pair in links.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for &p in pair {
                    if self.link_button(ui, p, half) {
                        self.page = p;
                    }
                }
            });
            ui.add_space(4.0);
        }
    }

    /// One quick link: the page's coloured icon and its name.
    fn link_button(&self, ui: &mut egui::Ui, p: Page, w: f32) -> bool {
        let (icon, name, color) = page_meta(p);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), Sense::click());
        let fill = if resp.hovered() { Color32::from_rgb(46, 52, 68) } else { Color32::from_rgb(34, 38, 50) };
        let painter = ui.painter();
        painter.rect_filled(r, CornerRadius::same(8), fill);
        painter.rect_filled(Rect::from_min_size(r.min, Vec2::new(4.0, r.height())), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, color);
        let tile = Rect::from_center_size(Pos2::new(r.left() + 24.0, r.center().y), Vec2::splat(26.0));
        painter.rect_filled(tile, CornerRadius::same(6), color);
        painter.text(tile.center(), Align2::CENTER_CENTER, tr(icon), FontId::proportional(14.0), ink_on(color));
        painter.text(Pos2::new(tile.right() + 10.0, r.center().y), Align2::LEFT_CENTER, tr(name), FontId::proportional(14.5), TEXT);
        painter.text(Pos2::new(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, "▶", FontId::proportional(11.0), if resp.hovered() { TEXT } else { DIM });
        resp.on_hover_text(tr("Go to this page")).clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_saved_and_read_back() {
        let mut s = SessionLayout::default();
        s.apply(Block::Weather, Move::Right);
        s.apply(Block::Penalties, Move::Hide);
        s.apply(Block::Links, Move::Up);
        s.links = vec![Page::Stats, Page::Garage];
        let back = SessionLayout::parse(&s.text());
        assert_eq!(back, s);
        assert_eq!(back.hidden(), vec![Block::Penalties]);
        assert_eq!(back.cols[1][1], Block::Weather, "moved into the second column at the same height");
        assert_eq!(back.cols[2][0], Block::Links);
        // shown again: in the shortest column
        let mut again = back.clone();
        again.apply(Block::Penalties, Move::Show);
        assert!(again.hidden().is_empty());
        // a broken file gives the standard page
        assert_eq!(SessionLayout::parse("nonsense"), SessionLayout::default());
        // a page saved before the fuel block existed: the hidden weather stays hidden, fuel is shown
        let old = "col\t0\ttype\ncol\t1\ttrack,safety,tyres\ncol\t2\tscreen,links,penalties\nlinks\tstats\n";
        let page = SessionLayout::parse(old);
        assert_eq!(page.hidden(), vec![Block::Weather]);
        assert_eq!(page.cols[0], vec![Block::SessionType, Block::Fuel]);
    }
}
