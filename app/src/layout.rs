//! What the session screen shows: a list of blocks (with place, size and
//! order) plus a few options. Saved next to the garage file.

use eframe::egui::Color32;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockKind {
    Header,
    Progress,
    FastestLap,
    Leader,
    Podium,
    SessionInfo,
    Ticker,
    LapTable,
    RaceControl,
    Championship,
    Clock,
    Duel,
    LapCurve,
}

impl BlockKind {
    pub const ALL: [BlockKind; 13] = [
        BlockKind::Header,
        BlockKind::Progress,
        BlockKind::FastestLap,
        BlockKind::Leader,
        BlockKind::Podium,
        BlockKind::SessionInfo,
        BlockKind::Ticker,
        BlockKind::LapTable,
        BlockKind::RaceControl,
        BlockKind::Championship,
        BlockKind::Clock,
        BlockKind::Duel,
        BlockKind::LapCurve,
    ];

    fn key(self) -> &'static str {
        match self {
            BlockKind::Header => "header",
            BlockKind::Progress => "progress",
            BlockKind::FastestLap => "fastest",
            BlockKind::Leader => "leader",
            BlockKind::Podium => "podium",
            BlockKind::SessionInfo => "info",
            BlockKind::Ticker => "ticker",
            BlockKind::LapTable => "laptable",
            BlockKind::RaceControl => "racecontrol",
            BlockKind::Championship => "championship",
            BlockKind::Clock => "clock",
            BlockKind::Duel => "duel",
            BlockKind::LapCurve => "lapcurve",
        }
    }

    fn from_key(k: &str) -> Option<BlockKind> {
        BlockKind::ALL.into_iter().find(|b| b.key() == k)
    }

    pub fn title(self) -> &'static str {
        match self {
            BlockKind::Header => "Title & start lights",
            BlockKind::Progress => "Race progress",
            BlockKind::FastestLap => "Fastest lap",
            BlockKind::Leader => "Leader (P1)",
            BlockKind::Podium => "Podium (top 3)",
            BlockKind::SessionInfo => "Session info",
            BlockKind::Ticker => "Live ticker",
            BlockKind::LapTable => "Lap times table",
            BlockKind::RaceControl => "Race control (penalties)",
            BlockKind::Championship => "Championship standings",
            BlockKind::Clock => "Big race clock",
            BlockKind::Duel => "Duel (closest two cars)",
            BlockKind::LapCurve => "Lap time curve",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            BlockKind::Header => "Session name, lap counter and the five start lights.",
            BlockKind::Progress => "A bar that fills up as the leader completes laps.",
            BlockKind::FastestLap => "Who drove the fastest lap. Large shows the car photo.",
            BlockKind::Leader => "Spotlight on the car in first place, with gap to second.",
            BlockKind::Podium => "The top three on a podium.",
            BlockKind::SessionInfo => "Session time, laps driven, average and best lap.",
            BlockKind::Ticker => "The latest events: fastest laps, winner, pit stops.",
            BlockKind::LapTable => "Every lap of every driver, newest on top.",
            BlockKind::RaceControl => "The penalties given in this session, newest on top.",
            BlockKind::Championship => "The championship table: drivers and points so far.",
            BlockKind::Clock => "Large clock: time left in timed and endurance races, else the race time.",
            BlockKind::Duel => "The two cars with the smallest gap, and whether it is closing.",
            BlockKind::LapCurve => "The last lap times of every car as lines: who is getting faster?",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Top,
    Side,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    S,
    M,
    L,
}

impl Size {
    pub fn pick(self, s: f32, m: f32, l: f32) -> f32 {
        match self {
            Size::S => s,
            Size::M => m,
            Size::L => l,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Size::S => "S",
            Size::M => "M",
            Size::L => "L",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Dark,
    Black,
    Midnight,
    Garage,
    Carbon,
    RacingRed,
    Purple,
    Petrol,
}

pub struct ThemeColors {
    pub bg: Color32,
    pub panel: Color32,
    pub row: Color32,
    pub row_alt: Color32,
}

impl Theme {
    pub const ALL: [Theme; 8] =
        [Theme::Dark, Theme::Black, Theme::Midnight, Theme::Garage, Theme::Carbon, Theme::RacingRed, Theme::Purple, Theme::Petrol];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Black => "Black",
            Theme::Midnight => "Midnight blue",
            Theme::Garage => "Garage green",
            Theme::Carbon => "Carbon grey",
            Theme::RacingRed => "Racing red",
            Theme::Purple => "Purple night",
            Theme::Petrol => "Petrol",
        }
    }

    pub fn colors(self) -> ThemeColors {
        let c = Color32::from_rgb;
        match self {
            Theme::Dark => ThemeColors { bg: c(16, 18, 24), panel: c(24, 27, 36), row: c(30, 34, 45), row_alt: c(27, 30, 40) },
            Theme::Black => ThemeColors { bg: c(0, 0, 0), panel: c(16, 16, 18), row: c(24, 24, 28), row_alt: c(18, 18, 22) },
            Theme::Midnight => ThemeColors { bg: c(8, 14, 34), panel: c(16, 26, 56), row: c(22, 34, 70), row_alt: c(18, 29, 62) },
            Theme::Garage => ThemeColors { bg: c(10, 22, 16), panel: c(18, 36, 27), row: c(24, 46, 34), row_alt: c(20, 40, 30) },
            Theme::Carbon => ThemeColors { bg: c(26, 26, 28), panel: c(38, 38, 42), row: c(48, 48, 53), row_alt: c(43, 43, 48) },
            Theme::RacingRed => ThemeColors { bg: c(28, 8, 10), panel: c(46, 14, 18), row: c(60, 20, 24), row_alt: c(52, 17, 21) },
            Theme::Purple => ThemeColors { bg: c(18, 10, 30), panel: c(30, 18, 50), row: c(40, 25, 66), row_alt: c(35, 21, 58) },
            Theme::Petrol => ThemeColors { bg: c(6, 24, 30), panel: c(12, 38, 46), row: c(16, 50, 60), row_alt: c(14, 44, 53) },
        }
    }

    fn key(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Black => "black",
            Theme::Midnight => "midnight",
            Theme::Garage => "garage",
            Theme::Carbon => "carbon",
            Theme::RacingRed => "red",
            Theme::Purple => "purple",
            Theme::Petrol => "petrol",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub on: bool,
    pub place: Place,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Drawn in this order (top blocks top to bottom, side blocks top to bottom).
    pub blocks: Vec<Block>,
    pub photos: bool,
    pub fuel: bool,
    /// A tyre gauge next to each driver.
    pub tyres: bool,
    pub gap: bool,
    /// Text and block size factor, 0.8..=1.3.
    pub text_scale: f32,
    /// Width of the side column as a share of the screen, 0.22..=0.45.
    pub side_width: f32,
    pub theme: Theme,
    // ---- personal touches
    /// Own name for the event, shown instead of "RACE" / "FREE TRAINING" (empty = automatic).
    pub title: String,
    /// Accent colour: title line, progress bar, leader frame.
    pub accent: [u8; 3],
    /// Last-lap and best-lap columns, driver numbers and car names in the standings.
    pub last_col: bool,
    pub best_col: bool,
    pub numbers: bool,
    pub car_names: bool,
    /// Most rows in the standings (0 = all).
    pub max_rows: u8,
    /// Roundness of the rows, 0..=20.
    pub corner: u8,
    // ---- effects
    pub logo: bool,
    pub backdrop: bool,
    pub medals: bool,
    pub glow: bool,
    pub flash: bool,
    pub arrows: bool,
    pub car_dots: bool,
    pub hint: bool,
    /// Own logo (file in the photo folder, empty = none), shown in the title.
    pub logo_file: String,
    /// Own background picture, and how much it is darkened (percent).
    pub back_file: String,
    pub back_dim: u8,
}

/// Accent colours to pick from.
pub const ACCENTS: [([u8; 3], &str); 8] = [
    ([255, 196, 0], "Gold"),
    ([235, 70, 70], "Red"),
    ([255, 140, 30], "Orange"),
    ([70, 210, 120], "Green"),
    ([40, 200, 200], "Teal"),
    ([70, 150, 255], "Blue"),
    ([190, 110, 255], "Purple"),
    ([235, 236, 244], "White"),
];

fn b(kind: BlockKind, on: bool, place: Place, size: Size) -> Block {
    Block { kind, on, place, size }
}

impl Layout {
    /// The layout the session screen had before it could be changed.
    pub fn classic() -> Layout {
        use BlockKind::*;
        Layout {
            blocks: vec![
                b(Header, true, Place::Top, Size::M),
                b(FastestLap, true, Place::Top, Size::S),
                b(Progress, false, Place::Top, Size::S),
                b(Leader, false, Place::Side, Size::M),
                b(Podium, false, Place::Side, Size::M),
                b(SessionInfo, false, Place::Top, Size::S),
                b(LapTable, true, Place::Side, Size::L),
                b(Ticker, false, Place::Side, Size::S),
                b(RaceControl, false, Place::Side, Size::M),
                b(Championship, false, Place::Side, Size::M),
                b(Clock, false, Place::Top, Size::M),
                b(Duel, false, Place::Side, Size::M),
                b(LapCurve, false, Place::Side, Size::M),
            ],
            photos: true,
            fuel: true,
            tyres: true,
            gap: true,
            text_scale: 1.0,
            side_width: 0.30,
            theme: Theme::Dark,
            ..Layout::personal_defaults()
        }
    }

    /// Everything the ready-made layouts share: all effects on, automatic title, gold.
    fn personal_defaults() -> Layout {
        Layout {
            blocks: Vec::new(),
            photos: true,
            fuel: true,
            tyres: true,
            gap: true,
            text_scale: 1.0,
            side_width: 0.30,
            theme: Theme::Dark,
            title: String::new(),
            accent: [255, 196, 0],
            last_col: true,
            best_col: true,
            numbers: true,
            car_names: true,
            max_rows: 0,
            corner: 10,
            logo: true,
            backdrop: true,
            medals: true,
            glow: true,
            flash: true,
            arrows: true,
            car_dots: true,
            hint: true,
            logo_file: String::new(),
            back_file: String::new(),
            back_dim: 55,
        }
    }

    pub fn accent_color(&self) -> Color32 {
        Color32::from_rgb(self.accent[0], self.accent[1], self.accent[2])
    }

    /// Big and simple for a TV across the room.
    pub fn big_screen() -> Layout {
        use BlockKind::*;
        Layout {
            blocks: vec![
                b(Header, true, Place::Top, Size::L),
                b(Leader, true, Place::Side, Size::L),
                b(FastestLap, true, Place::Side, Size::L),
                b(Progress, true, Place::Top, Size::M),
                b(Podium, false, Place::Side, Size::M),
                b(SessionInfo, false, Place::Top, Size::S),
                b(LapTable, false, Place::Side, Size::M),
                b(Ticker, false, Place::Side, Size::S),
                b(RaceControl, false, Place::Side, Size::M),
                b(Championship, true, Place::Side, Size::M),
                b(Clock, false, Place::Top, Size::M),
                b(Duel, false, Place::Side, Size::M),
                b(LapCurve, false, Place::Side, Size::M),
            ],
            photos: true,
            fuel: false,
            tyres: true,
            gap: true,
            text_scale: 1.15,
            side_width: 0.36,
            theme: Theme::Black,
            ..Layout::personal_defaults()
        }
    }

    /// Lots of information for a race evening.
    pub fn race_focus() -> Layout {
        use BlockKind::*;
        Layout {
            blocks: vec![
                b(Header, true, Place::Top, Size::S),
                b(Progress, true, Place::Top, Size::S),
                b(Podium, true, Place::Side, Size::M),
                b(FastestLap, true, Place::Side, Size::M),
                b(Ticker, true, Place::Side, Size::M),
                b(RaceControl, true, Place::Side, Size::S),
                b(Championship, false, Place::Side, Size::M),
                b(Leader, false, Place::Side, Size::M),
                b(SessionInfo, true, Place::Top, Size::S),
                b(LapTable, false, Place::Side, Size::L),
                b(Clock, false, Place::Top, Size::M),
                b(Duel, false, Place::Side, Size::M),
                b(LapCurve, false, Place::Side, Size::M),
            ],
            photos: true,
            fuel: true,
            tyres: true,
            gap: true,
            text_scale: 0.95,
            side_width: 0.32,
            theme: Theme::Midnight,
            ..Layout::personal_defaults()
        }
    }

    /// Only the standings and the fastest lap.
    pub fn minimal() -> Layout {
        let mut l = Layout::classic();
        for blk in &mut l.blocks {
            blk.on = matches!(blk.kind, BlockKind::Header | BlockKind::FastestLap);
        }
        l.fuel = false;
        l
    }

    fn file() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("LapBoard").join("layout.txt"))
    }

    pub fn load() -> Layout {
        let Some(text) = Self::file().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return Layout::classic();
        };
        Layout::parse(&text)
    }

    pub fn parse(text: &str) -> Layout {
        let mut l = Layout::classic();
        let mut blocks = Vec::new();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["block", k, on, place, size] => {
                    if let Some(kind) = BlockKind::from_key(k) {
                        if blocks.iter().any(|x: &Block| x.kind == kind) {
                            continue;
                        }
                        let place = if *place == "side" { Place::Side } else { Place::Top };
                        let size = match *size {
                            "S" => Size::S,
                            "L" => Size::L,
                            _ => Size::M,
                        };
                        blocks.push(Block { kind, on: *on == "1", place, size });
                    }
                }
                ["photos", v] => l.photos = *v == "1",
                ["fuel", v] => l.fuel = *v == "1",
                ["tyres", v] => l.tyres = *v == "1",
                ["gap", v] => l.gap = *v == "1",
                ["text", v] => l.text_scale = v.parse::<f32>().unwrap_or(1.0).clamp(0.8, 1.3),
                ["side", v] => l.side_width = v.parse::<f32>().unwrap_or(0.3).clamp(0.22, 0.45),
                ["theme", v] => l.theme = Theme::ALL.into_iter().find(|t| t.key() == *v).unwrap_or(Theme::Dark),
                ["title", v] => l.title = v.to_string(),
                ["accent", r, g, b] => {
                    if let (Ok(r), Ok(g), Ok(b)) = (r.parse(), g.parse(), b.parse()) {
                        l.accent = [r, g, b];
                    }
                }
                ["rows", v] => l.max_rows = v.parse::<u8>().unwrap_or(0).min(8),
                ["corner", v] => l.corner = v.parse::<u8>().unwrap_or(10).min(20),
                ["last", v] => l.last_col = *v == "1",
                ["best", v] => l.best_col = *v == "1",
                ["numbers", v] => l.numbers = *v == "1",
                ["carnames", v] => l.car_names = *v == "1",
                ["logo", v] => l.logo = *v == "1",
                ["backdrop", v] => l.backdrop = *v == "1",
                ["medals", v] => l.medals = *v == "1",
                ["glow", v] => l.glow = *v == "1",
                ["flash", v] => l.flash = *v == "1",
                ["arrows", v] => l.arrows = *v == "1",
                ["cardots", v] => l.car_dots = *v == "1",
                ["hint", v] => l.hint = *v == "1",
                ["logofile", v] => l.logo_file = v.to_string(),
                ["backfile", v] => l.back_file = v.to_string(),
                ["backdim", v] => l.back_dim = v.parse::<u8>().unwrap_or(55).min(90),
                _ => {}
            }
        }
        // Blocks missing from an older file keep their default settings.
        for d in Layout::classic().blocks {
            if !blocks.iter().any(|x| x.kind == d.kind) {
                blocks.push(d);
            }
        }
        l.blocks = blocks;
        l
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for blk in &self.blocks {
            let place = if blk.place == Place::Side { "side" } else { "top" };
            s.push_str(&format!("block\t{}\t{}\t{}\t{}\n", blk.kind.key(), if blk.on { 1 } else { 0 }, place, blk.size.key()));
        }
        let f = |v: bool| if v { 1 } else { 0 };
        s.push_str(&format!("photos\t{}\nfuel\t{}\ntyres\t{}\ngap\t{}\n", f(self.photos), f(self.fuel), f(self.tyres), f(self.gap)));
        s.push_str(&format!("text\t{:.2}\nside\t{:.2}\ntheme\t{}\n", self.text_scale, self.side_width, self.theme.key()));
        let title: String = self.title.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect();
        s.push_str(&format!("title\t{}\naccent\t{}\t{}\t{}\n", title, self.accent[0], self.accent[1], self.accent[2]));
        s.push_str(&format!("rows\t{}\ncorner\t{}\n", self.max_rows, self.corner));
        for (k, v) in [
            ("last", self.last_col),
            ("best", self.best_col),
            ("numbers", self.numbers),
            ("carnames", self.car_names),
            ("logo", self.logo),
            ("backdrop", self.backdrop),
            ("medals", self.medals),
            ("glow", self.glow),
            ("flash", self.flash),
            ("arrows", self.arrows),
            ("cardots", self.car_dots),
            ("hint", self.hint),
        ] {
            s.push_str(&format!("{k}\t{}\n", f(v)));
        }
        s.push_str(&format!("logofile\t{}\nbackfile\t{}\nbackdim\t{}\n", self.logo_file, self.back_file, self.back_dim));
        s
    }

    /// Folder for the person's own saved layouts.
    fn my_dir() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("LapBoard").join("layouts"))
    }

    /// The person's own saved layouts, by name.
    pub fn load_mine() -> Vec<(String, Layout)> {
        let Some(dir) = Self::my_dir() else { return Vec::new() };
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut v: Vec<(String, Layout)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension()? == "txt").then_some(())?;
                let name = p.file_stem()?.to_string_lossy().to_string();
                let text = std::fs::read_to_string(&p).ok()?;
                Some((name, Layout::parse(&text)))
            })
            .collect();
        v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        v
    }

    /// A name that is safe as a file name.
    pub fn clean_name(name: &str) -> String {
        name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect::<String>().trim().chars().take(30).collect()
    }

    pub fn save_mine(&self, name: &str) -> bool {
        let name = Self::clean_name(name);
        let Some(dir) = Self::my_dir() else { return false };
        if name.is_empty() || std::fs::create_dir_all(&dir).is_err() {
            return false;
        }
        std::fs::write(dir.join(format!("{name}.txt")), self.to_text()).is_ok()
    }

    pub fn delete_mine(name: &str) {
        if let Some(dir) = Self::my_dir() {
            let _ = std::fs::remove_file(dir.join(format!("{}.txt", Self::clean_name(name))));
        }
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.to_text());
    }

    pub fn shown(&self, place: Place) -> impl Iterator<Item = &Block> {
        self.blocks.iter().filter(move |b| b.on && b.place == place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_roundtrip() {
        for l in [Layout::classic(), Layout::big_screen(), Layout::race_focus(), Layout::minimal()] {
            assert_eq!(Layout::parse(&l.to_text()), l);
        }
    }

    #[test]
    fn personal_settings_survive_saving() {
        let mut l = Layout::classic();
        l.title = "Friday Night Cup".into();
        l.accent = [70, 150, 255];
        l.theme = Theme::RacingRed;
        l.max_rows = 4;
        l.corner = 0;
        l.medals = false;
        l.backdrop = false;
        l.last_col = false;
        l.logo_file = "logo-1.png".into();
        l.back_file = "back-2.png".into();
        l.back_dim = 30;
        l.blocks.iter_mut().for_each(|b| b.on = true);
        assert_eq!(Layout::parse(&l.to_text()), l);
        // tabs or line breaks in the title can't break the file
        l.title = "A\tB\nC".into();
        assert_eq!(Layout::parse(&l.to_text()).title, "A B C");
        assert_eq!(Layout::clean_name("  My/Layout*1 "), "MyLayout1");
    }
}
