#![cfg_attr(not(test), windows_subsystem = "windows")]

mod champ_page;
mod championship;
mod garage;
mod i18n;
mod i18n_de;
mod layout;
mod layout_page;
mod link;
mod penalties;
mod penalty_page;
mod protocol;
mod quali;
mod race;
mod session_page;
mod session_setup;
mod session_view;
mod trackdata;
mod traffic;
mod traffic_page;
mod tuning_page;
mod tyres_page;
mod stats;
mod stats_page;
mod tracks;
mod tracks_page;
mod safety_car;
mod sound;
mod sound_ui;
mod announce_page;
mod backup;
mod assign_page;
mod board_blocks;
mod vehicles_page;
mod web;
mod web_admin;
mod web_app;
mod weather;
mod weather_page;

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use garage::{CarModel, Garage};
use i18n::tr;
use link::{Command, Link, LinkEvent, Transport};
use protocol::Frame;
use race::{fmt_ms, Demo, Mode, Race, CARS};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;
use trackdata::{ClockVerdict, Recorder};

/// When the app started (test aid timing).
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Test aid: `--web` with `--screenshot` runs the website on port 18080 for a few seconds.
fn web_test() -> bool {
    std::env::args().any(|a| a == "--web")
}

const BG: Color32 = Color32::from_rgb(16, 18, 24);
const PANEL: Color32 = Color32::from_rgb(24, 27, 36);
const TEXT: Color32 = Color32::from_rgb(232, 236, 244);
/// A lost Bluetooth connection is tried again this often.
const RECONNECT_EVERY: std::time::Duration = std::time::Duration::from_secs(10);
const DIM: Color32 = Color32::from_rgb(140, 148, 166);
const ACCENT: Color32 = Color32::from_rgb(255, 196, 0);
const GOOD: Color32 = Color32::from_rgb(70, 210, 120);
const BAD: Color32 = Color32::from_rgb(235, 70, 70);
const PURPLE: Color32 = Color32::from_rgb(190, 110, 255);

const CAR_COLORS: [Color32; CARS] = [
    Color32::from_rgb(230, 60, 60),
    Color32::from_rgb(60, 130, 240),
    Color32::from_rgb(60, 200, 110),
    Color32::from_rgb(250, 190, 40),
    Color32::from_rgb(170, 90, 230),
    Color32::from_rgb(40, 200, 210),
    Color32::from_rgb(200, 200, 200),
    Color32::from_rgb(255, 130, 40),
];

#[derive(PartialEq)]
enum Conn {
    Off,
    Connecting(String),
    Online(String),
    Demo,
}

struct App {
    race: Race,
    link: Option<Link>,
    demo: Option<Demo>,
    conn: Conn,
    ports: Vec<String>,
    port: String,
    race_laps: u32,
    /// Settings of the other race kinds: timed race minutes, endurance minutes and stops, knockout interval.
    race_mins: u32,
    endur_mins: u32,
    endur_stops: u32,
    ko_every: u32,
    /// Pursuit race: most laps (0 = until one car catches the other).
    pursuit_laps: u32,
    /// Fuel use in percent of normal (Session page, block FUEL).
    fuel_rate: u32,
    /// Qualifying before a race (set up in the new-session assistant).
    quali: Option<quali::QualiRun>,
    /// The qualifying result window was put away ("Later").
    quali_hidden: bool,
    selected: usize,
    log: Vec<String>,
    /// Race events (fastest lap, winner…) – shown on the session screen only.
    race_log: Vec<String>,
    last_tick: Instant,
    frame: u32,
    screenshot: Option<String>,
    shot_requested: bool,
    garage: Garage,
    page: Page,
    new_driver: String,
    new_car: String,
    /// Folder with imported car photos.
    photo_dir: Option<PathBuf>,
    /// Loaded photos by file name (None = could not be loaded).
    photos: HashMap<String, Option<egui::TextureHandle>>,
    /// Everything the track sent, for the Track data page.
    rec: Recorder,
    show_status: bool,
    /// Second window with the big race board for spectators.
    second_screen: bool,
    second_full: bool,
    /// Full-screen state was changed from the settings screen.
    full_changed: bool,
    /// Test aid: draw the spectator board in the main window.
    spectator_in_main: bool,
    /// Computer time that matches demo timestamp 0.
    demo_epoch: Instant,
    /// What the session screen shows and how.
    layout: layout::Layout,
    /// When the current session started (for the session clock).
    session_start: Instant,
    /// Tuning for controllers without a car.
    slot_tune: [garage::Tune; CARS],
    /// What was last sent to each controller.
    sent_tune: [Option<garage::Tune>; CARS],
    /// Send tuning as soon as it changes.
    auto_send: bool,
    /// A Send button was pressed for this controller.
    pending_send: Option<usize>,
    /// The penalty catalogue (editable) and the penalties given this session.
    catalog: penalties::Catalog,
    given: Vec<penalties::Given>,
    /// Driver picked on the penalty page.
    pen_car: Option<usize>,
    pen_reason: String,
    /// Penalty picked from the catalogue, waiting to be confirmed.
    pen_pick: Option<usize>,
    /// Form for a new catalogue entry.
    new_pen: penalties::Penalty,
    edit_catalog: bool,
    /// The championship (rounds, points, results) and what is being driven now.
    champ: championship::Championship,
    champ_phase: champ_page::Phase,
    /// End of the running qualifying.
    quali_end: Option<Instant>,
    /// Engine power steps last taken away for worn tyres, per controller.
    sent_drop: [u8; CARS],
    /// A simulated driver was told to box for tyres.
    demo_tyre_req: [bool; CARS],
    /// Dynamic weather: settings (sliders) and the weather right now.
    weather_set: weather::WeatherSettings,
    weather: weather::Weather,
    /// Statistics: saved sessions, and what the Statistics page shows.
    history: stats::History,
    /// The current session is already in the statistics.
    stats_saved: bool,
    /// It rained during the current session.
    session_rain: bool,
    stats_tab: stats_page::StatsTab,
    stats_sel: Option<i64>,
    stats_demo: bool,
    stats_lap_chart: bool,
    stats_del: bool,
    /// Statistics: lap times of the chosen session are being deleted; record time waiting for "Delete".
    stats_edit: bool,
    stats_del_time: Option<(i64, usize)>,
    /// Lap times picked for deleting: (session, controller, lap).
    stats_pick: Vec<(i64, usize, usize)>,
    /// The open connection is Bluetooth (made by button).
    bt_link: bool,
    /// Lost Bluetooth connection: when the next try starts, and when the last one did.
    reconnect: Option<(Instant, Instant)>,
    /// Session screen: the own logo of this frame, and the race time once the race is over.
    board_logo: Option<egui::TextureHandle>,
    board_clock_final: Option<std::time::Duration>,
    /// Profile pictures of the drivers on the controllers (this frame).
    board_faces: HashMap<usize, egui::TextureHandle>,
    /// Race board: last order, recent place changes and new-lap flashes per car.
    board_prev: Vec<usize>,
    board_moves: [(i32, Option<Instant>); CARS],
    board_laps: [(usize, Option<Instant>); CARS],
    /// Layout page: which tab is open, the name for saving, and the person's own layouts.
    layout_tab: u8,
    layout_name: String,
    my_layouts: Vec<(String, layout::Layout)>,
    /// Track layouts and which one is driven today; Statistics filter; Tracks page selection.
    tracks: tracks::Tracks,
    /// How the Session page is arranged, and whether it is being customized.
    sess_layout: session_page::SessionLayout,
    sess_edit: bool,
    /// The "new session" assistant while it is open.
    setup: Option<session_setup::Draft>,
    stats_track: Option<u64>,
    track_sel: Option<u64>,
    track_del: bool,
    new_track: String,
    /// Website for phones: settings, the running server, the data it hands out.
    web_set: web::WebSettings,
    web_server: Option<web::Server>,
    web_data: web::Shared,
    web_err: Option<String>,
    web_last: Option<Instant>,
    web_last_stats: Option<Instant>,
    web_stats_n: usize,
    web_open: bool,
    /// Whose personal QR code the website window shows (None = the general page).
    web_qr_car: Option<usize>,
    /// Safety car out: every car gets the same engine power (`sc_speed`, 0..=15).
    safety_car: bool,
    sc_speed: u8,
    /// The safety car button also sends the pace car of the Control Unit out of the pits (ESC key).
    sc_pace: bool,
    /// The app sent the pace car out and must call it back in.
    sc_pace_sent: bool,
    /// Backup button: newest backup folder, and a short ✔ / ✖ after a click.
    backup_last: Option<String>,
    backup_flash: Option<(Instant, bool)>,
    /// Sounds: settings, the player, the last ticker message heard, the lit start lights, the window.
    sound_set: sound::SoundSettings,
    sound: sound::Player,
    sound_last: Option<String>,
    sound_ready: bool,
    sound_lights: u8,
    /// When the start lights last went out (big "GO!" on the session screen).
    start_go: Option<Instant>,
    /// Everything sent to and received from the track, and the view of it on the Data page.
    traffic: traffic::Shared,
    traffic_view: bool,
    traffic_show: [bool; 3],
    /// The spoken start countdown ("5, 4, 3, 2, 1 – go!").
    countdown: sound_ui::Countdown,
    /// Low fuel was already announced for this controller.
    fuel_warned: [bool; CARS],
    /// Assign page: the controller that tapped pictures go to.
    assign_sel: usize,
    /// Vehicles page: the car being edited, and whether delete was pressed once.
    vehicle_sel: Option<usize>,
    vehicle_del: bool,
    /// Search boxes: Drivers page, Vehicles page, and drivers / cars on the Assign page.
    find_driver: String,
    find_vehicle: String,
    find_assign_driver: String,
    find_assign_car: String,
    /// Driver and car on each controller the last time we looked (a change resets its times).
    slot_snapshot: [(Option<usize>, Option<usize>); CARS],
    slot_counts: (usize, usize),
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Page {
    Session,
    Garage,
    Layout,
    Tuning,
    Penalties,
    Championship,
    Tyres,
    TrackData,
    Stats,
    Tracks,
    Assign,
    Vehicles,
    Announce,
}

impl App {
    fn new(cc: &eframe::CreationContext, screenshot: Option<String>, start_page: Page, sample_photo: Option<String>) -> App {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.override_text_color = Some(TEXT);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(42, 47, 61);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(55, 61, 79);
        visuals.selection.bg_fill = Color32::from_rgb(120, 92, 0);
        // Softer, rounder controls; the filled part of sliders shows in the accent colour.
        let round = CornerRadius::same(7);
        visuals.widgets.noninteractive.corner_radius = round;
        visuals.widgets.inactive.corner_radius = round;
        visuals.widgets.hovered.corner_radius = round;
        visuals.widgets.active.corner_radius = round;
        visuals.widgets.open.corner_radius = round;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(255, 196, 0).gamma_multiply(0.6));
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(48, 54, 70);
        visuals.slider_trailing_fill = true;
        visuals.selection.stroke = Stroke::new(1.5_f32, ACCENT);
        visuals.extreme_bg_color = Color32::from_rgb(14, 16, 22);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.menu_corner_radius = CornerRadius::same(8);
        cc.egui_ctx.set_visuals(visuals);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        cc.egui_ctx.set_style(style);

        let ports = link::serial_ports();
        let port = ports.first().cloned().unwrap_or_default();
        let screenshot_mode = screenshot.is_some();
        let _ = START.set(Instant::now());
        // The language chosen last time (a picture uses English unless --lang de is given).
        if screenshot_mode {
            i18n::set_german(std::env::args().any(|a| a == "de"));
        } else {
            i18n::load();
        }
        let mut app = App {
            race: Race::new(),
            link: None,
            demo: None,
            conn: Conn::Off,
            ports,
            port,
            race_laps: 20,
            race_mins: 10,
            endur_mins: 30,
            endur_stops: 2,
            ko_every: 3,
            pursuit_laps: 20,
            fuel_rate: if screenshot_mode { 100 } else { tuning_page::load_fuel_rate() },
            quali: None,
            quali_hidden: false,
            selected: 0,
            log: vec!["Connect to your track via Bluetooth or USB, or try the demo.".into()],
            race_log: Vec::new(),
            last_tick: Instant::now(),
            frame: 0,
            garage: if screenshot.is_some() { Garage::sample() } else { Garage::load() },
            screenshot,
            shot_requested: false,
            page: start_page,
            new_driver: String::new(),
            new_car: String::new(),
            photo_dir: Garage::photos_dir(),
            photos: HashMap::new(),
            rec: Recorder::new(),
            show_status: false,
            second_screen: true,
            second_full: false,
            full_changed: false,
            spectator_in_main: false,
            demo_epoch: Instant::now(),
            layout: if screenshot_mode { layout::Layout::classic() } else { layout::Layout::load() },
            session_start: Instant::now(),
            slot_tune: [garage::Tune::default(); CARS],
            sent_tune: [None; CARS],
            auto_send: true,
            pending_send: None,
            catalog: if screenshot_mode { penalties::Catalog::default_list() } else { penalties::Catalog::load() },
            given: Vec::new(),
            pen_car: None,
            pen_reason: String::new(),
            pen_pick: None,
            new_pen: penalties::Penalty::new("", penalties::PenaltyKind::Time, 5),
            edit_catalog: false,
            champ: if screenshot_mode { championship::Championship::default() } else { championship::Championship::load() },
            champ_phase: champ_page::Phase::Off,
            quali_end: None,
            sent_drop: [0; CARS],
            demo_tyre_req: [false; CARS],
            weather_set: if screenshot_mode { weather::WeatherSettings::default() } else { weather::WeatherSettings::load() },
            weather: weather::Weather::new(Instant::now()),
            history: if screenshot_mode { stats::History::default() } else { stats::History::load() },
            stats_saved: false,
            session_rain: false,
            stats_tab: stats_page::StatsTab::Sessions,
            stats_sel: None,
            stats_demo: true,
            stats_lap_chart: false,
            stats_del: false,
            stats_edit: false,
            stats_del_time: None,
            stats_pick: Vec::new(),
            bt_link: false,
            reconnect: None,
            board_logo: None,
            board_clock_final: None,
            board_faces: HashMap::new(),
            board_prev: Vec::new(),
            board_moves: [(0, None); CARS],
            board_laps: [(0, None); CARS],
            layout_tab: 0,
            layout_name: String::new(),
            my_layouts: if screenshot_mode { Vec::new() } else { layout::Layout::load_mine() },
            tracks: if screenshot_mode { tracks::Tracks::sample() } else { tracks::Tracks::load() },
            setup: None,
            sess_layout: if screenshot_mode { session_page::SessionLayout::default() } else { session_page::SessionLayout::load() },
            sess_edit: false,
            stats_track: None,
            track_sel: None,
            track_del: false,
            new_track: String::new(),
            web_set: if screenshot_mode { web::WebSettings::default() } else { web::WebSettings::load() },
            web_server: None,
            web_data: Default::default(),
            web_err: None,
            web_last: None,
            web_last_stats: None,
            web_stats_n: usize::MAX,
            web_open: false,
            web_qr_car: None,
            safety_car: false,
            sc_speed: if screenshot_mode { safety_car::SC_DEFAULT_SPEED } else { safety_car::load_speed() },
            sc_pace: if screenshot_mode { true } else { safety_car::load_pace() },
            sc_pace_sent: false,
            backup_last: if screenshot_mode { None } else { backup::last_backup() },
            backup_flash: None,
            sound_set: if screenshot_mode { sound::SoundSettings::default() } else { sound::SoundSettings::load() },
            sound: sound::Player::new(screenshot_mode),
            sound_last: None,
            sound_ready: false,
            sound_lights: 0,
            start_go: None,
            traffic: Default::default(),
            traffic_view: false,
            traffic_show: [true; 3],
            countdown: sound_ui::Countdown::default(),
            fuel_warned: [false; CARS],
            assign_sel: 0,
            vehicle_sel: None,
            vehicle_del: false,
            find_driver: String::new(),
            find_vehicle: String::new(),
            find_assign_driver: String::new(),
            find_assign_car: String::new(),
            slot_snapshot: [(None, None); CARS],
            slot_counts: (0, 0),
        };
        app.race.tyres = if screenshot_mode { race::TyreSettings::default() } else { race::TyreSettings::load() };
        if let (Some(src), true) = (sample_photo, app.screenshot.is_some()) {
            // Test aid: show a given picture as the first car's photo.
            let dir = std::env::temp_dir().join("lapboard-shot");
            if let Ok(name) = garage::import_photo(std::path::Path::new(&src), &dir) {
                app.garage.cars[0].photo = Some(name);
                app.photo_dir = Some(dir);
            }
        }
        app.apply_garage();
        app.reset_changed_slots(); // remember who is on which controller
        if app.screenshot.is_some() && (matches!(start_page, Page::Stats | Page::Tracks) || web_test()) {
            // Test aid: a week of races to look at.
            app.sample_history();
        }
        if app.screenshot.is_some() {
            // Show a race in progress for the picture.
            app.race.mode = Mode::Race { laps: app.race_laps };
            // Test aid: --mode timed | endurance | knockout
            let args: Vec<String> = std::env::args().collect();
            match args.iter().position(|a| a == "--mode").and_then(|i| args.get(i + 1)).map(|s| s.as_str()) {
                Some("timed") => app.race.mode = Mode::Timed { mins: app.race_mins },
                Some("endurance") => app.race.mode = Mode::Endurance { mins: app.endur_mins, stops: app.endur_stops },
                Some("knockout") => app.race.mode = Mode::Knockout { every: app.ko_every },
                Some("pursuit") => app.race.mode = Mode::Pursuit { laps: app.pursuit_laps },
                _ => {}
            }
            app.start_demo();
            const AHEAD_MS: u32 = 92_000;
            app.demo_epoch = Instant::now().checked_sub(std::time::Duration::from_millis(AHEAD_MS as u64)).unwrap_or(app.demo_epoch);
            app.rec = Recorder::new_at(app.demo_epoch);
            app.session_start = app.demo_epoch;
            if let Some(d) = app.demo.as_mut() {
                let frames = d.step(AHEAD_MS);
                let tagged = app.tag_demo(frames);
                app.handle_frames(tagged);
            }
            app.selected = 0;
            // Test aid: a rainy race with some cars already on rain tyres.
            // Test aid: the loudspeaker window is open.
            if std::env::args().any(|a| a == "--sound") {
                app.page = Page::Announce;
            }
            // Test aid: the "new session" assistant is open at step N (--setup N).
            let args: Vec<String> = std::env::args().collect();
            // Test aid: the Session page is being customized (--sess-edit), or arranged differently (--sess-moved).
            app.sess_edit = args.iter().any(|a| a == "--sess-edit");
            if args.iter().any(|a| a == "--sess-moved") {
                use session_page::{Block, Move};
                app.sess_layout.apply(Block::Links, Move::Left);
                app.sess_layout.apply(Block::Links, Move::Left);
                app.sess_layout.apply(Block::Links, Move::Up);
                app.sess_layout.apply(Block::Weather, Move::Hide);
            }
            // Test aid: the countdown voice moved by N ms (--count-offset N).
            if let Some(n) = args.iter().position(|a| a == "--count-offset").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<i16>().ok()) {
                app.sound_set.count_offset = n.clamp(-sound::COUNT_OFFSET_MAX, sound::COUNT_OFFSET_MAX);
            }
            // Test aid: the Data page with a made-up Bluetooth conversation (--traffic).
            if args.iter().any(|a| a == "--traffic") {
                app.page = Page::TrackData;
                app.traffic_view = true;
                app.sample_traffic();
            }
            // Test aid: two own announcements on the Announcements page (--own-announce).
            if args.iter().any(|a| a == "--own-announce") {
                app.sound_set.custom = vec![
                    sound::CustomCue { title: "Before the start".into(), text: "Drivers, to your cars!".into(), tone: true },
                    sound::CustomCue { title: "Break".into(), text: "Short break – back in ten minutes.".into(), tone: false },
                ];
            }
            // Test aid: the first four drivers have (made-up) profile pictures (--faces).
            if args.iter().any(|a| a == "--faces") {
                for (k, skin) in [(0usize, [236, 190, 150]), (1, [190, 140, 100]), (2, [250, 215, 180]), (3, [150, 105, 75])] {
                    let name = format!("sample-face-{k}");
                    let img = egui::ColorImage {
                        size: [96, 80],
                        pixels: (0..96 * 80)
                            .map(|n| {
                                let (x, y) = ((n % 96) as i32 - 48, (n / 96) as i32);
                                let head = x * x + (y - 34) * (y - 34) < 440;
                                let eyes = (y - 30).abs() < 3 && (x.abs() - 8).abs() < 3;
                                let body = x * x + (y - 92) * (y - 92) < 1500;
                                if eyes { Color32::from_gray(40) } else if head { Color32::from_rgb(skin[0], skin[1], skin[2]) } else if body { Color32::from_rgb(60, 90, 160) } else { Color32::from_rgb(200, 210, 225) }
                            })
                            .collect(),
                    };
                    app.photos.insert(name.clone(), Some(cc.egui_ctx.load_texture(name.clone(), img, egui::TextureOptions::LINEAR)));
                    app.garage.set_driver_photo(k, Some(name));
                }
            }
            // Test aid: the new board blocks switched on, with made-up logo and background (--board-new).
            if args.iter().any(|a| a == "--board-new") {
                use layout::{BlockKind as K, Place, Size};
                for b in app.layout.blocks.iter_mut() {
                    b.on = matches!(b.kind, K::Header | K::Clock | K::Duel | K::LapCurve);
                    if matches!(b.kind, K::Duel | K::LapCurve) {
                        b.place = Place::Side;
                        b.size = if b.kind == K::Duel { Size::M } else { Size::L };
                    }
                }
                app.layout.side_width = 0.40;
                let mut sample = |name: &str, w: usize, h: usize, f: &dyn Fn(usize, usize) -> Color32| {
                    let img = egui::ColorImage { size: [w, h], pixels: (0..w * h).map(|k| f(k % w, k / w)).collect() };
                    app.photos.insert(name.to_string(), Some(cc.egui_ctx.load_texture(name.to_string(), img, egui::TextureOptions::LINEAR)));
                };
                sample("sample-logo", 120, 60, &|x, y| {
                    let (dx, dy) = (x as i32 - 60, (y as i32 - 30) * 2);
                    if dx * dx + dy * dy < 3300 { if (x / 12 + y / 12) % 2 == 0 { Color32::from_rgb(230, 60, 60) } else { Color32::WHITE } } else { Color32::TRANSPARENT }
                });
                sample("sample-back", 320, 180, &|x, y| {
                    let road = (y as f32 - 90.0 - 40.0 * (x as f32 / 50.0).sin()).abs() < 22.0;
                    if road { Color32::from_rgb(90, 90, 100) } else { Color32::from_rgb(40, 130 - (y / 3) as u8, 60) }
                });
                app.layout.logo_file = "sample-logo".into();
                app.layout.back_file = "sample-back".into();
                app.race.mode = Mode::Timed { mins: 10 };
                app.race.clock_start = Instant::now().checked_sub(std::time::Duration::from_secs(92));
            }
            // Test aid: the Bluetooth connection was lost, the next try is waiting (--reconnect).
            if args.iter().any(|a| a == "--reconnect") {
                app.demo = None;
                let now = Instant::now();
                app.reconnect = Some((now + std::time::Duration::from_secs(60), now));
                app.push_log("Bluetooth connection lost – trying again every 10 s. \"Disconnect\" stops it.".into());
            }
            // Test aid: the start lights count (--lights N, 1..5) or just went out (--go).
            if let Some(n) = args.iter().position(|a| a == "--lights").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<u8>().ok()) {
                app.race.status.start = n.clamp(1, 5) + 1;
            }
            if args.iter().any(|a| a == "--go") {
                app.start_go = Some(Instant::now() + std::time::Duration::from_secs(60));
            }
            // Test aid: the leader of the lap race is home, the others are on their last lap (--flag).
            if args.iter().any(|a| a == "--flag") {
                if let Some(&lead) = app.race.standings().first() {
                    app.race.flag = true;
                    app.race.winner = Some(lead);
                    app.race.finish_order = vec![lead];
                    app.race.cars[lead].finished = true;
                }
            }
            // Test aid: the Stop key of the track was pressed (--stopped).
            if args.iter().any(|a| a == "--stopped") {
                app.race.stopped_since = Some(Instant::now());
            }
            // Test aid: fuel use at N % and its block on top (--fuel N).
            if let Some(n) = args.iter().position(|a| a == "--fuel").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<u32>().ok()) {
                use session_page::{Block, Move};
                app.fuel_rate = n.clamp(tuning_page::FUEL_RATE_MIN, tuning_page::FUEL_RATE_MAX);
                app.sess_layout.apply(Block::Fuel, Move::Up);
                app.sess_layout.apply(Block::Fuel, Move::Up);
            }
            // Test aid: a qualifying is running (--quali-run) or over and waits for the race (--quali-done).
            if args.iter().any(|a| a == "--quali-done") {
                app.quali = Some(quali::QualiRun {
                    race: Mode::Race { laps: app.race_laps },
                    kind: quali::QualiKind::Timed,
                    laps: 3,
                    end: None,
                    done: true,
                    grid: vec![(2, Some(6_412)), (0, Some(6_437)), (4, Some(6_598)), (1, Some(6_621)), (5, Some(6_902)), (3, None)],
                    confirm: args.iter().any(|a| a == "--confirm"),
                });
            }
            if args.iter().any(|a| a == "--quali-run") {
                app.start_quali_run(Mode::Pursuit { laps: 20 }, quali::QualiKind::Timed, 5, 3);
            }
            // Test aid: every search box filled in (--find TEXT).
            if let Some(q) = args.iter().position(|a| a == "--find").and_then(|k| args.get(k + 1)) {
                app.find_driver = q.clone();
                app.find_vehicle = q.clone();
                app.find_assign_driver = q.clone();
                app.find_assign_car = q.clone();
            }
            if let Some(k) = args.iter().position(|a| a == "--setup") {
                app.open_setup();
                if let Some(d) = app.setup.as_mut() {
                    d.step = args.get(k + 1).and_then(|s| s.parse().ok()).unwrap_or(0).min(5);
                    d.title = "Friday Night Cup".into();
                    d.confirm = args.iter().any(|a| a == "--confirm");
                }
                // --setup-go: press "Yes, start now" (a 15-minute timed race in the rain)
                if args.iter().any(|a| a == "--setup-go") {
                    if let Some(mut d) = app.setup.take() {
                        d.kind = session_setup::Kind::Timed;
                        d.mins = 15;
                        d.rain_now = true;
                        app.start_prepared(d);
                    }
                }
            }
            // Test aid: the pace car of the Control Unit is driving.
            if std::env::args().any(|a| a == "--pace-car") {
                app.race.pace_seen = Some(Instant::now());
            }
            // Test aid: car 3 has run dry, its laps don't count.
            if std::env::args().any(|a| a == "--empty-tank") {
                app.race.cars[2].fuel = 0;
                app.race.cars[2].blocked = 1;
            }
            // Test aid: the safety car is out.
            if std::env::args().any(|a| a == "--safety-car") {
                app.set_safety_car(true);
            }
            if std::env::args().any(|a| a == "--rain") {
                app.weather_set.enabled = true;
                app.set_rain(true);
                for i in [0, 2] {
                    app.race.change_tyres_to(i, race::TyreKind::Rain);
                }
                app.send_all_tunes();
            }
        }
        if app.screenshot.is_some() && web_test() {
            app.web_set = web::WebSettings { enabled: true, port: 18080, admin: true, pin: 1234 };
            app.web_open = true;
            app.web_qr_car = Some(1);
            if let Ok(mut d) = app.web_data.lock() {
                d.test_pin = Some(1234);
            }
        }
        app.web_apply();
        app
    }

    /// Copy the chosen driver names onto the race board.
    fn apply_garage(&mut self) {
        for i in 0..CARS {
            self.race.cars[i].name = self.garage.driver_of(i).unwrap_or(race::DEFAULT_NAMES[i]).to_string();
            // Every controller with a driver is listed on the board, even before its first lap.
            if i < 6 && self.garage.slot_driver[i].is_some() {
                self.race.cars[i].active = true;
            }
        }
    }

    /// How many cars the demo drives: up to the last controller with a driver (2..=6), else 4.
    fn demo_cars(&self) -> usize {
        (0..6).rev().find(|&i| self.garage.slot_driver[i].is_some()).map(|i| (i + 1).max(2)).unwrap_or(4)
    }

    /// Something in the garage changed: update the board and save.
    fn garage_changed(&mut self) {
        self.reset_changed_slots();
        self.apply_garage();
        if self.screenshot.is_none() {
            self.garage.save();
        }
    }

    /// A controller got another car or driver: its times on the board start from zero.
    /// (Adding or removing cars and drivers renumbers the lists, so then only the record is updated.)
    fn reset_changed_slots(&mut self) {
        let now: [(Option<usize>, Option<usize>); CARS] = std::array::from_fn(|i| (self.garage.slot_driver[i], self.garage.slot_car[i]));
        let counts = (self.garage.drivers.len(), self.garage.cars.len());
        if counts == self.slot_counts {
            for i in 0..CARS {
                if now[i] != self.slot_snapshot[i] && !self.race.cars[i].crossings.is_empty() {
                    self.race.reset_car(i);
                    for g in self.given.iter_mut().filter(|g| g.car == i) {
                        g.undone = true;
                    }
                    let msg = format!("Controller {}: new car or driver – times reset", i + 1);
                    self.race_log.push(msg.clone());
                    self.push_log(msg);
                }
            }
        }
        self.slot_snapshot = now;
        self.slot_counts = counts;
    }

    /// Colour of controller `i` on the board: the driver's own colour, else the car's.
    fn color_of(&self, i: usize) -> Color32 {
        self.garage.slot_driver_color(i).unwrap_or_else(|| self.car_color_of(i))
    }

    /// Colour of the car on controller `i` (for drawing the car itself).
    fn car_color_of(&self, i: usize) -> Color32 {
        self.garage.car_of(i).map(|c| c.color).unwrap_or(CAR_COLORS[i])
    }

    /// The photo of car model `k` in the garage, loaded once and kept.
    fn model_texture(&mut self, ctx: &egui::Context, k: usize) -> Option<egui::TextureHandle> {
        let name = self.garage.cars.get(k)?.photo.clone()?;
        let dir = self.photo_dir.clone()?;
        self.photos
            .entry(name.clone())
            .or_insert_with(|| {
                garage::load_photo(&dir, &name).map(|(size, px)| {
                    ctx.load_texture(name.clone(), egui::ColorImage::from_rgba_unmultiplied(size, &px), egui::TextureOptions::LINEAR)
                })
            })
            .clone()
    }

    /// The photo of the car on controller `i`.
    fn slot_texture(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        let k = self.garage.slot_car[i]?;
        self.model_texture(ctx, k)
    }

    /// The profile picture of driver `k`.
    fn driver_texture(&mut self, ctx: &egui::Context, k: usize) -> Option<egui::TextureHandle> {
        let name = self.garage.driver_photo(k)?.to_string();
        self.picture_texture(ctx, &name)
    }

    /// Ask for a picture file and make it the profile picture of driver `k`.
    fn pick_driver_photo(&mut self, k: usize) {
        let Some(src) = rfd::FileDialog::new()
            .set_title("Choose a picture of the driver")
            .add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "bmp"])
            .pick_file()
        else {
            return;
        };
        let Some(dir) = self.photo_dir.clone() else {
            self.push_log("No place to store photos was found.".into());
            return;
        };
        match garage::import_picture(&src, &dir, (480, 480), "driver") {
            Ok(name) => {
                self.garage.set_driver_photo(k, Some(name));
                if let Some(d) = self.garage.drivers.get(k) {
                    let msg = format!("New picture for {d}.");
                    self.push_log(msg);
                }
                self.garage_changed();
            }
            Err(e) => self.push_log(e),
        }
    }

    /// Ask for a picture file and make it the photo of car model `k`.
    fn pick_photo(&mut self, k: usize) {
        let Some(src) = rfd::FileDialog::new()
            .set_title("Choose a photo of the car")
            .add_filter("Pictures", &["jpg", "jpeg", "png", "webp", "bmp"])
            .pick_file()
        else {
            return;
        };
        let Some(dir) = self.photo_dir.clone() else {
            self.push_log("No place to store photos was found.".into());
            return;
        };
        match garage::import_photo(&src, &dir) {
            Ok(name) => {
                if let Some(c) = self.garage.cars.get_mut(k) {
                    c.photo = Some(name);
                    let msg = format!("New photo for {}.", c.name);
                    self.push_log(msg);
                }
                self.garage_changed();
            }
            Err(e) => self.push_log(e),
        }
    }

    fn car_name(&self, i: usize) -> Option<String> {
        self.garage.car_of(i).map(|c| c.name.clone())
    }

    fn push_log(&mut self, s: String) {
        self.log.push(s);
        if self.log.len() > 200 {
            self.log.remove(0);
        }
    }

    /// While the Bluetooth connection is lost: count down to the next try and start it.
    fn reconnect_tick(&mut self, ctx: &egui::Context) {
        if self.link.is_some() {
            return;
        }
        let Some((next, _)) = self.reconnect else { return };
        let now = Instant::now();
        let left = next.saturating_duration_since(now);
        if left.is_zero() {
            // the next try after this one is 10 s from now at the earliest
            self.reconnect = Some((now + RECONNECT_EVERY, now));
            self.conn = Conn::Connecting("Reconnecting…".into());
            let c = ctx.clone();
            self.link = Some(Link::open(Transport::BluetoothRetry, self.traffic.clone(), move || c.request_repaint()));
        } else {
            self.conn = Conn::Connecting(format!("Retry in {} s", left.as_secs_f32().ceil() as u64));
        }
    }

    fn disconnect(&mut self) {
        // pressing a button ends the automatic retries
        self.reconnect = None;
        self.bt_link = false;
        if let Some(l) = self.link.take() {
            let _ = l.cmd.send(Command::Disconnect);
        }
        self.demo = None;
        self.conn = Conn::Off;
        self.sent_tune = [None; CARS];
        self.sent_drop = [0; CARS];
        self.race.forget_track();
    }

    fn connect(&mut self, t: Transport, ctx: &egui::Context) {
        self.disconnect();
        let c = ctx.clone();
        self.conn = Conn::Connecting("Connecting…".into());
        self.bt_link = matches!(t, Transport::Bluetooth);
        self.link = Some(Link::open(t, self.traffic.clone(), move || c.request_repaint()));
    }

    fn start_demo(&mut self) {
        // Keep what was driven so far in the statistics.
        self.save_stats();
        self.stats_saved = false;
        self.session_rain = self.weather.raining;
        self.disconnect();
        let n = self.demo_cars();
        for (i, c) in self.race.cars.iter_mut().enumerate() {
            c.active = i < n;
        }
        self.apply_garage();
        self.race.reset();
        self.demo = Some(Demo::new(n));
        self.demo_epoch = Instant::now();
        self.rec = Recorder::new();
        self.session_start = Instant::now();
        self.conn = Conn::Demo;
        self.demo_tyre_req = [false; CARS];
        self.push_log(format!("Demo started: {n} simulated cars are driving."));
        // The demo track gets the tuning straight away, like a real one when connecting.
        self.sent_tune = [None; CARS];
        self.send_all_tunes();
    }

    fn send(&mut self, c: Command) {
        if let Some(l) = &self.link {
            let _ = l.cmd.send(c);
        }
    }

    fn new_race(&mut self) {
        let mode = self.race.mode;
        self.start_session(mode);
        self.push_log("Times cleared – new session.".into());
    }

    /// Clear all times and penalties and start a fresh session in `mode`.
    pub(crate) fn start_session(&mut self, mode: Mode) {
        // Keep the old session in the statistics before clearing it.
        self.save_stats();
        self.stats_saved = false;
        // A new session starts without the safety car.
        if self.safety_car {
            // also gives every car its own engine power back on the track
            self.set_safety_car(false);
        }
        self.session_rain = self.weather.raining;
        // a qualifying waiting for its race is given up when another session starts
        self.quali = None;
        self.race.reset();
        self.race.mode = mode;
        self.demo_tyre_req = [false; CARS];
        if self.demo.is_some() {
            self.demo = Some(Demo::new(self.demo_cars()));
            self.demo_epoch = Instant::now();
            self.sent_tune = [None; CARS];
            self.send_all_tunes();
        }
        self.rec.clear();
        self.session_start = Instant::now();
        self.race_log.clear();
        self.given = Vec::new();
        self.pen_car = None;
        self.send(Command::ResetTimer);
    }

    /// Give simulated messages the same shape as real ones.
    fn tag_demo(&self, frames: Vec<Frame>) -> Vec<(Frame, String, Instant)> {
        frames
            .into_iter()
            .map(|f| {
                let (raw, at) = match &f {
                    Frame::Timer { car, timestamp, sector } => (
                        String::from_utf8_lossy(&protocol::encode_timer(*car, *timestamp, *sector)).to_string(),
                        self.demo_epoch + std::time::Duration::from_millis(*timestamp as u64),
                    ),
                    Frame::Status(_) => ("?:… (demo status)".to_string(), Instant::now()),
                };
                (f, raw, at)
            })
            .collect()
    }

    /// Feed messages to the race board and the track data log.
    fn handle_frames(&mut self, frames: Vec<(Frame, String, Instant)>) {
        for (f, raw, at) in frames {
            let before = match &f {
                Frame::Timer { car, .. } if *car < CARS => Some((*car, self.race.cars[*car].laps.len())),
                _ => None,
            };
            if let Some(m) = self.race.handle_at(&f, at) {
                self.race_log.push(m);
                if self.race_log.len() > 200 {
                    self.race_log.remove(0);
                }
            }
            let lap = before.and_then(|(c, n)| {
                let car = &self.race.cars[c];
                if car.laps.len() > n { car.last() } else { None }
            });
            self.rec.record(&f, &raw, at, lap);
        }
    }

    fn poll(&mut self) {
        let mut frames: Vec<(Frame, String, Instant)> = Vec::new();
        let mut drop_link = false;
        let mut connected_now = false;
        let mut reconnected = false;
        if let Some(l) = &self.link {
            while let Ok(ev) = l.events.try_recv() {
                match ev {
                    // during automatic retries the header keeps saying "Reconnecting"
                    LinkEvent::Connecting(s) => {
                        if self.reconnect.is_none() {
                            self.conn = Conn::Connecting(s);
                        }
                    }
                    LinkEvent::Connected(s) => {
                        self.log.push(format!("Connected: {s}"));
                        self.conn = Conn::Online(s);
                        if self.reconnect.take().is_some() {
                            // back after a lost connection: the session goes on
                            reconnected = true;
                        } else {
                            self.rec = Recorder::new();
                            self.session_start = Instant::now();
                            self.sent_tune = [None; CARS];
                            self.sent_drop = [0; CARS];
                            connected_now = true;
                        }
                    }
                    LinkEvent::Disconnected(s) => {
                        self.log.push(s);
                        drop_link = true;
                    }
                    LinkEvent::Frame(f, raw, at) => frames.push((f, raw, at)),
                    LinkEvent::Version(v) => {
                        self.log.push(format!("Control Unit firmware {v}"));
                        self.rec.version = Some(v);
                    }
                    LinkEvent::Log(s) => self.log.push(s),
                }
            }
        }
        if drop_link {
            // Disconnect by button drops the link at once, so this was not wanted.
            let was_online = matches!(self.conn, Conn::Online(_));
            self.link = None;
            self.conn = Conn::Off;
            self.race.forget_track();
            if was_online && self.bt_link {
                let now = Instant::now();
                self.reconnect = Some((now + RECONNECT_EVERY, now));
                self.push_log("Bluetooth connection lost – trying again every 10 s. \"Disconnect\" stops it.".into());
            }
            if let Some((next, started)) = self.reconnect {
                // a try that took long: start the next one right after it
                self.reconnect = Some((next.max(Instant::now() + std::time::Duration::from_secs(1)), started));
                self.conn = Conn::Connecting("Reconnecting…".into());
            }
        }
        if reconnected {
            self.race.reconnected();
            self.push_log("Bluetooth reconnected.".into());
            // only the engine power: tyres, rain or the safety car may have changed meanwhile
            if self.auto_send {
                for i in 0..6 {
                    self.send_power(i);
                }
            }
        }
        if connected_now && self.auto_send {
            let n = self.send_all_tunes();
            self.push_log(format!("Tuning sent for {n} controllers."));
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_millis().min(500) as u32;
        self.last_tick = now;
        let fuel_rate = self.fuel_rate;
        if let Some(d) = self.demo.as_mut() {
            d.fuel_rate = fuel_rate;
            if self.screenshot.is_none() {
                let sim = d.step(dt);
                frames.extend(self.tag_demo(sim));
            }
        }
        self.handle_frames(frames);
        // While the track is stopped, no time passes for the session either.
        let held = self.race.hold_clocks(Instant::now());
        if !held.is_zero() {
            self.session_start += held;
            if let Some(end) = self.quali_end.as_mut() {
                *end += held;
            }
            if let Some(end) = self.quali.as_mut().and_then(|q| q.end.as_mut()) {
                *end += held;
            }
        }
        // Stop & go countdowns of cars waiting in the pits.
        for m in self.race.tick(Instant::now()) {
            self.race_log.push(m.clone());
            self.push_log(m);
        }
        // Rain can start (or stop) by itself.
        self.weather_tick();
        self.session_rain |= self.weather.raining;
        // A finished race goes into the statistics by itself.
        if self.race.is_over() && !self.stats_saved {
            self.save_stats();
        }
        // Worn tyres and rain: less engine power on the track; demo drivers box for new ones.
        self.tyre_tick();
        // Fresh data for phones and tablets.
        self.web_tick();
        // Tones and announcements for new events.
        self.sound_tick();
        if self.screenshot.is_none() {
            self.champ_tick();
        }
        // Qualifying before a race: the clock, and the end when everyone is done.
        self.quali_tick();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.reconnect_tick(ctx);
        self.frame += 1;

        // --- screenshot mode
        if let Some(path) = self.screenshot.clone() {
            let mut saved = false;
            ctx.input(|i| {
                for e in &i.raw.events {
                    if let egui::Event::Screenshot { image, .. } = e {
                        let [w, h] = image.size;
                        let mut bytes = Vec::with_capacity(w * h * 4);
                        for p in &image.pixels {
                            bytes.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
                        }
                        if let Some(dir) = std::path::Path::new(&path).parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        if let Err(e) = image::save_buffer(&path, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8) {
                            eprintln!("could not save screenshot: {e}");
                        }
                        saved = true;
                    }
                }
            });
            if saved {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if self.frame >= 120 && !self.shot_requested && (!web_test() || START.get().is_some_and(|t| t.elapsed().as_secs() >= 10)) {
                self.shot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint();
        } else if self.demo.is_some() || matches!(self.conn, Conn::Connecting(_)) {
            ctx.request_repaint();
        } else if self.countdown.busy() {
            // the spoken start countdown needs exact timing
            ctx.request_repaint_after(std::time::Duration::from_millis(15));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        let session_bg = self.layout.theme.colors().bg;
        if self.spectator_in_main {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(session_bg).inner_margin(egui::Margin::same(24)))
                .show(ctx, |ui| self.session_view(ui));
            return;
        }

        if self.second_screen {
            let id = egui::ViewportId::from_hash_of("spectator-screen");
            let mut builder = egui::ViewportBuilder::default()
                .with_title("Lap Board – Session")
                .with_inner_size([1280.0, 720.0])
                .with_min_inner_size([640.0, 360.0]);
            if self.screenshot.is_some() {
                builder = builder.with_active(false);
                #[cfg(windows)]
                {
                    builder = builder.with_window_level(egui::WindowLevel::AlwaysOnBottom);
                }
            }
            ctx.show_viewport_immediate(id, builder, |vctx, _class| {
                if self.full_changed {
                    self.full_changed = false;
                    vctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.second_full));
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(session_bg).inner_margin(egui::Margin::same(24)))
                    .show(vctx, |ui| {
                        let r = self.session_view(ui);
                        if r.double_clicked() {
                            self.second_full = !self.second_full;
                            vctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.second_full));
                        }
                    });
                let (f11, esc, close) = vctx.input(|i| (i.key_pressed(egui::Key::F11), i.key_pressed(egui::Key::Escape), i.viewport().close_requested()));
                if f11 || (esc && self.second_full) {
                    self.second_full = !self.second_full;
                    vctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.second_full));
                }
                if close {
                    self.second_screen = false;
                    self.second_full = false;
                }
            });
        }

        self.top_bar(ctx);
        self.tab_strip(ctx);
        self.log_bar(ctx);
        self.web_window(ctx);
        self.setup_window(ctx);
        self.quali_window(ctx);
        let page = self.page;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(18))).show(ctx, |ui| {
            // Coloured glow and chequered flag behind the page title.
            let area = ui.max_rect().expand(18.0);
            paint_page_backdrop(ui.painter(), area, page_meta(page).2);
            match page {
                Page::Session => {
                    egui::ScrollArea::vertical().id_salt("session-page").auto_shrink([false, false]).show(ui, |ui| self.session_page(ui));
                }
                Page::Garage => self.garage_page(ui),
                Page::Layout => self.layout_page(ui),
                Page::Tuning => self.tuning_page(ui),
                Page::Penalties => self.penalties_page(ui),
                Page::Championship => self.champ_page(ui),
                Page::Tyres => self.tyres_page(ui),
                Page::TrackData => self.track_data_page(ui),
                Page::Stats => self.stats_page(ui),
                Page::Tracks => self.tracks_page(ui),
                Page::Assign => self.assign_page(ui),
                Page::Vehicles => self.vehicles_page(ui),
                Page::Announce => self.announce_page(ui),
            }
        });
    }

    /// Closing the app: keep the current session in the statistics.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_stats();
    }
}

impl App {
    /// Second header row: one tab per page, with its icon and colour.
    fn tab_strip(&mut self, ctx: &egui::Context) {
        // The tab strip under the title row.
        egui::TopBottomPanel::top("tabs")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(Color32::from_rgb(20, 23, 31)).inner_margin(egui::Margin { left: 12, right: 12, top: 6, bottom: 0 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for page in [
                        Page::Session,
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
                    ] {
                        let (icon, label, color) = page_meta(page);
                        let on = self.page == page;
                        let font = FontId::proportional(13.5);
                        let text_w = ui.painter().layout_no_wrap(tr(label.to_string()), font.clone(), TEXT).size().x;
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(text_w + 34.0, 36.0), Sense::click());
                        let p = ui.painter();
                        let top = CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
                        if on {
                            p.rect_filled(r, top, BG);
                            paint_fade(p, Rect::from_min_size(r.min + Vec2::new(0.0, 6.0), Vec2::new(r.width(), r.height() - 6.0)), color.gamma_multiply(0.18), color.gamma_multiply(0.05));
                            p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), 3.0)), CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, color);
                        } else if resp.hovered() {
                            p.rect_filled(r, top, Color32::from_rgb(32, 36, 48));
                        }
                        let icon_col = if on || resp.hovered() { color } else { color.gamma_multiply(0.65) };
                        p.text(Pos2::new(r.left() + 14.0, r.center().y + 1.0), Align2::CENTER_CENTER, tr(icon), FontId::proportional(15.0), icon_col);
                        p.text(Pos2::new(r.left() + 27.0, r.center().y + 1.0), Align2::LEFT_CENTER, tr(label), font, if on { TEXT } else { DIM });
                        if resp.clicked() {
                            self.page = page;
                        }
                    }
                });
            });
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 9)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Logo: a waving chequered flag on a gold tile, and the app name.
                    let (r, _) = ui.allocate_exact_size(Vec2::new(40.0, 32.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, CornerRadius::same(8), ACCENT);
                    p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), r.height() * 0.5)), CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, Color32::from_white_alpha(40));
                    let sq = 4.6;
                    for y in 0..4 {
                        for x in 0..5 {
                            let wave = (x as f32 * 1.1).sin() * 1.6;
                            let c = if (x + y) % 2 == 0 { Color32::from_rgb(20, 20, 24) } else { Color32::WHITE };
                            let q = Pos2::new(r.left() + 8.5 + x as f32 * sq, r.top() + 7.0 + y as f32 * sq + wave);
                            p.rect_filled(Rect::from_min_size(q, Vec2::splat(sq)), 0.0, c);
                        }
                    }
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(tr("LAP BOARD")).size(19.0).strong().color(TEXT));
                        ui.label(RichText::new(tr("Race control for your digital slot car track")).size(11.0).color(DIM));
                    });
                    // Which track is driven today (next to the name, so all tabs fit below).
                    ui.add_space(14.0);
                    self.track_picker(ui);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Language: English / Deutsch
                        let de = i18n::is_german();
                        for (code, german, tip) in [("DE", true, "Deutsch"), ("EN", false, "English")] {
                            let on = de == german;
                            let b = egui::Button::new(RichText::new(code).size(12.5).strong().color(if on { Color32::BLACK } else { DIM }))
                                .fill(if on { ACCENT } else { Color32::from_rgb(36, 40, 52) })
                                .min_size(Vec2::new(30.0, 22.0));
                            if ui.add(b).on_hover_text(tip).clicked() && !on {
                                i18n::set_german(german);
                                if self.screenshot.is_none() {
                                    i18n::save();
                                }
                            }
                        }
                        ui.separator();
                        self.sound_button(ui);
                        self.backup_button(ui);
                        self.web_button(ui);
                        let connected = !matches!(self.conn, Conn::Off);
                        if connected {
                            if ui.button(tr("Disconnect")).clicked() {
                                self.disconnect();
                                self.push_log("Disconnected.".into());
                            }
                        }
                        if ui.button(tr("▶ Demo")).on_hover_text(tr("Simulated cars, no track needed")).clicked() {
                            self.start_demo();
                        }
                        ui.separator();
                        if ui.add_enabled(!self.port.is_empty(), egui::Button::new(tr("🔌 USB"))).clicked() {
                            let p = self.port.clone();
                            self.connect(Transport::Serial(p), ctx);
                        }
                        let label = if self.port.is_empty() { "no port".to_string() } else { self.port.clone() };
                        egui::ComboBox::from_id_salt("port").width(76.0).selected_text(label).show_ui(ui, |ui| {
                            for p in self.ports.clone() {
                                ui.selectable_value(&mut self.port, p.clone(), p);
                            }
                        });
                        if ui.small_button(tr("⟳")).on_hover_text(tr("Search USB ports again")).clicked() {
                            self.ports = link::serial_ports();
                            if !self.ports.contains(&self.port) {
                                self.port = self.ports.first().cloned().unwrap_or_default();
                            }
                        }
                        ui.separator();
                        if ui.button(tr("📶 Bluetooth")).on_hover_text(tr("Connect to the AppConnect adapter")).clicked() {
                            self.connect(Transport::Bluetooth, ctx);
                        }
                        ui.add_space(6.0);
                        let (txt, col) = match &self.conn {
                            Conn::Off => ("Not connected".to_string(), DIM),
                            Conn::Connecting(s) => (s.clone(), ACCENT),
                            Conn::Online(s) => (format!("Connected · {s}"), GOOD),
                            Conn::Demo => ("Demo mode".to_string(), PURPLE),
                        };
                        ui.label(RichText::new(tr(txt)).color(col).strong());
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.5, col);
                    });
                });
            });
    }

    /// The kind of session: training, lap race, timed race, endurance or knockout, with its settings.
    fn race_type_ui(&mut self, ui: &mut egui::Ui) {
        #[derive(PartialEq, Clone, Copy)]
        enum Kind {
            Training,
            Race,
            Timed,
            Endurance,
            Knockout,
            Pursuit,
        }
        let kind = match self.race.mode {
            Mode::Training => Kind::Training,
            Mode::Race { .. } => Kind::Race,
            Mode::Timed { .. } => Kind::Timed,
            Mode::Endurance { .. } => Kind::Endurance,
            Mode::Knockout { .. } => Kind::Knockout,
            Mode::Pursuit { .. } => Kind::Pursuit,
        };
        let mut pick = kind;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (k, name, tip) in [
                (Kind::Training, "Training", "Free driving, ordered by the fastest lap"),
                (Kind::Race, "Race", "A fixed number of laps"),
                (Kind::Timed, "Timed", "As many laps as possible in a set time"),
                (Kind::Endurance, "Endurance", "A long timed race with compulsory pit stops"),
                (Kind::Knockout, "Knockout", "The last car is out every few laps"),
                (Kind::Pursuit, "Pursuit", "Two cars start on opposite sides of the track and try to catch each other"),
            ] {
                if ui.selectable_label(kind == k, RichText::new(tr(name)).size(15.0)).on_hover_text(tr(tip)).clicked() {
                    pick = k;
                }
            }
        });
        ui.add_space(4.0);
        // settings of the chosen kind
        ui.horizontal(|ui| match pick {
            Kind::Training => {}
            Kind::Race => {
                ui.label(tr("Race length"));
                ui.add(egui::DragValue::new(&mut self.race_laps).range(1..=999).suffix(tr(" laps")));
            }
            Kind::Timed => {
                ui.label(tr("Race time"));
                ui.add(egui::DragValue::new(&mut self.race_mins).range(1..=180).suffix(tr(" min")));
            }
            Kind::Endurance => {
                ui.label(tr("Time"));
                ui.add(egui::DragValue::new(&mut self.endur_mins).range(5..=600).suffix(tr(" min")));
                ui.label(tr("Pit stops"));
                ui.add(egui::DragValue::new(&mut self.endur_stops).range(0..=20)).on_hover_text(tr("Every car must stop in the pit lane this often. Each missing stop costs a lap at the finish."));
            }
            Kind::Knockout => {
                ui.label(tr("Last car out every"));
                ui.add(egui::DragValue::new(&mut self.ko_every).range(1..=50).suffix(tr(" laps")));
            }
            Kind::Pursuit => {
                ui.label(tr("Most laps"));
                ui.add(egui::DragValue::new(&mut self.pursuit_laps).range(0..=999).suffix(tr(" laps"))).on_hover_text(tr("0 = until one car catches the other"));
            }
        });
        let mode = match pick {
            Kind::Training => Mode::Training,
            Kind::Race => Mode::Race { laps: self.race_laps },
            Kind::Timed => Mode::Timed { mins: self.race_mins },
            Kind::Endurance => Mode::Endurance { mins: self.endur_mins, stops: self.endur_stops },
            Kind::Knockout => Mode::Knockout { every: self.ko_every },
            Kind::Pursuit => Mode::Pursuit { laps: self.pursuit_laps },
        };
        if mode != self.race.mode {
            self.race.mode = mode;
        }
        let hint = match pick {
            Kind::Training => "Order by fastest lap. No finish.".to_string(),
            Kind::Race => "When the first car has driven all laps, the others finish the lap they are on – then the race is over.".to_string(),
            Kind::Timed => "The clock starts with the first car over the line. When time is up, everyone finishes the lap they are on; most laps wins.".to_string(),
            Kind::Endurance => format!(
                "Like a timed race, but every car must stop in the pit lane {} time{}. Fuel and tyres count! Needs the track to report the pit lane.",
                self.endur_stops,
                if self.endur_stops == 1 { "" } else { "s" }
            ),
            Kind::Knockout => format!("Every {} laps of the leader, the last car is out – until one is left.", self.ko_every),
            Kind::Pursuit => "The first car starts at the start/finish line, the second on the opposite side. Whoever gains half a lap has caught the other and wins.".to_string(),
        };
        ui.add(egui::Label::new(RichText::new(tr(hint)).size(12.0).color(DIM)).wrap());
        if pick == Kind::Pursuit {
            let mut pair = self.race.pursuit;
            if self.pursuit_pickers(ui, &mut pair) {
                self.race.pursuit = pair;
            }
        }
    }

    fn start_lights(&self, ui: &mut egui::Ui) {
        // Start light value 2..=6 is read as 1..=5 red lamps (estimate).
        let s = self.race.status.start;
        let lit = if (2..=6).contains(&s) { (s - 1) as usize } else { 0 };
        let (r, _) = ui.allocate_exact_size(Vec2::new(5.0 * 22.0, 22.0), Sense::hover());
        for k in 0..5 {
            let c = r.left_center() + Vec2::new(11.0 + k as f32 * 22.0, 0.0);
            let on = k < lit;
            ui.painter().circle_filled(c, 8.0, if on { BAD } else { Color32::from_rgb(52, 30, 30) });
            ui.painter().circle_stroke(c, 8.0, Stroke::new(1.0_f32, Color32::from_gray(70)));
        }
    }

    fn log_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("log")
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 8)))
            .show(ctx, |ui| {
                for line in self.log.iter().rev().take(3).collect::<Vec<_>>().into_iter().rev() {
                    ui.label(RichText::new(tr(line)).size(12.5).color(DIM));
                }
            });
    }

    fn garage_page(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        page_header(
            ui,
            Page::Garage,
            "Drivers",
            "Add your drivers and give each one a colour. Cars are on the Vehicles page, who drives what on the Assign page.",
        );
        ui.add_space(12.0);
        let total = ui.available_width();
        // Each gap is 16 px of space plus the item spacing on both sides.
        let gap = 16.0 + 2.0 * ui.spacing().item_spacing.x;
        let side_w = (total * 0.32).clamp(300.0, 420.0);
        let col_w = (total - gap - side_w).floor() - 1.0;
        ui.horizontal_top(|ui| {
            // ---- drivers
            card(ui, col_w, |ui| {
                card_head(ui, "DRIVERS");
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.new_driver).hint_text(tr("Name of the driver")).desired_width(320.0));
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button(tr("+ Add")).clicked() || enter) && !self.new_driver.trim().is_empty() {
                        self.garage.drivers.push(self.new_driver.trim().to_string());
                        self.new_driver.clear();
                        changed = true;
                    }
                });
                ui.add_space(6.0);
                search_box(ui, &mut self.find_driver, "Search drivers…", 320.0);
                ui.add_space(6.0);
                let mut remove = None;
                let mut shown = 0;
                let mut picture = None;
                let mut no_picture = None;
                ui.label(RichText::new(tr("Click the round picture to give a driver a profile picture.")).size(11.5).color(DIM));
                egui::ScrollArea::vertical().id_salt("drivers").max_height(520.0).show(ui, |ui| {
                    for k in 0..self.garage.drivers.len() {
                        // where this driver sits now (set on the Assign page)
                        let slot = self.garage.slot_driver.iter().position(|d| *d == Some(k));
                        let seat = slot.map(|i| {
                            let car = self.garage.slot_car[i].and_then(|c| self.garage.cars.get(c)).map(|c| c.name.clone());
                            match car {
                                Some(c) => tr(format!("Controller {} · {}", i + 1, c)),
                                None => tr(format!("Controller {}", i + 1)),
                            }
                        });
                        let car_name = slot.and_then(|i| self.garage.slot_car[i]).and_then(|c| self.garage.cars.get(c)).map(|c| c.name.as_str()).unwrap_or("");
                        if !search_hit(&self.find_driver, &[&self.garage.drivers[k], car_name]) {
                            continue;
                        }
                        shown += 1;
                        let ctx = ui.ctx().clone();
                        let face = self.driver_texture(&ctx, k);
                        let has_face = self.garage.driver_photo(k).is_some();
                        let ring = self.garage.driver_color(k).or(slot.map(|i| self.color_of(i))).unwrap_or(Color32::from_gray(110));
                        ui.horizontal(|ui| {
                            // the profile picture; a click chooses one
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                            paint_avatar(ui.painter(), r.shrink(1.0), face.as_ref(), &self.garage.drivers[k], ring);
                            if resp.hovered() {
                                ui.painter().circle_filled(r.center(), 16.0, Color32::from_black_alpha(150));
                                ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("📷"), FontId::proportional(15.0), TEXT);
                            }
                            if resp.on_hover_text(tr("Choose a profile picture")).clicked() {
                                picture = Some(k);
                            }
                            // the driver's own colour (shown on the session screen)
                            match self.garage.driver_color(k) {
                                Some(mut c) => {
                                    if ui.color_edit_button_srgba(&mut c).on_hover_text(tr("Colour of this driver on the session screen")).changed() {
                                        self.garage.set_driver_color(k, Some(c));
                                        changed = true;
                                    }
                                }
                                None => {
                                    if ui
                                        .add(egui::Button::new(RichText::new(tr("🎨")).size(14.0)).min_size(Vec2::new(40.0, 20.0)))
                                        .on_hover_text(tr("Give this driver their own colour – otherwise the car colour is used"))
                                        .clicked()
                                    {
                                        self.garage.set_driver_color(k, Some(CAR_COLORS[k % 6]));
                                        changed = true;
                                    }
                                }
                            }
                            changed |= ui.add(egui::TextEdit::singleline(&mut self.garage.drivers[k]).desired_width(260.0)).changed();
                            if self.garage.driver_color(k).is_some() {
                                if ui.add_sized([32.0, 16.0], egui::Button::new(tr("✖"))).on_hover_text(tr("Use the car colour again")).clicked() {
                                    self.garage.set_driver_color(k, None);
                                    changed = true;
                                }
                            } else {
                                // keep the columns in line
                                ui.add_space(32.0 + ui.spacing().item_spacing.x);
                            }
                            if ui.small_button(tr("🗑")).on_hover_text(tr("Remove this driver")).clicked() {
                                remove = Some(k);
                            }
                            ui.add_space(10.0);
                            match seat {
                                Some(s) => ui.label(RichText::new(format!("🎮 {s}")).size(12.5).color(TEXT)),
                                None => ui.label(RichText::new(tr("not on a controller")).size(12.5).color(DIM)),
                            };
                            if has_face && ui.small_button(tr("Remove picture")).clicked() {
                                no_picture = Some(k);
                            }
                        });
                        ui.add_space(2.0);
                    }
                    if self.garage.drivers.is_empty() {
                        ui.label(RichText::new(tr("No drivers yet.")).color(DIM));
                    } else if shown == 0 {
                        ui.label(RichText::new(tr(format!("No driver matches \"{}\".", self.find_driver.trim()))).color(DIM));
                    }
                });
                if let Some(k) = no_picture {
                    self.garage.set_driver_photo(k, None);
                    changed = true;
                }
                if let Some(k) = picture {
                    self.pick_driver_photo(k);
                }
                if let Some(k) = remove {
                    self.garage.remove_driver(k);
                    changed = true;
                }
            });
            ui.add_space(16.0);
            // ---- cars and who drives what have their own pages
            card(ui, side_w, |ui| {
                card_head(ui, "CARS & CONTROLLERS");
                ui.label(RichText::new(tr("Cars and who drives what have their own pages:")).color(DIM));
                ui.add_space(8.0);
                let btn = |ui: &mut egui::Ui, page: Page, text: &str| {
                    ui.add(egui::Button::new(RichText::new(tr(text)).size(15.0)).min_size(Vec2::new(side_w - 28.0, 36.0))).clicked().then_some(page)
                };
                if let Some(p) = btn(ui, Page::Vehicles, "🚗 Vehicles – cars, brand, owner, photos  ▶") {
                    self.page = p;
                }
                ui.add_space(4.0);
                if let Some(p) = btn(ui, Page::Assign, "🎮 Assign – who drives which car  ▶") {
                    self.page = p;
                }
                ui.add_space(14.0);
                card_head(ui, "TIP");
                ui.label(
                    RichText::new(tr("A driver's own colour is shown on the race board. Without one, the car colour is used."))
                        .size(12.5)
                        .color(DIM),
                );
            });
        });
        if changed {
            self.garage_changed();
        }
    }

    fn track_data_page(&mut self, ui: &mut egui::Ui) {
        self.data_tabs(ui);
        ui.add_space(4.0);
        if self.traffic_view {
            ui.horizontal(|ui| page_title(ui, Page::TrackData, "Bluetooth / USB traffic"));
            ui.add_space(6.0);
            self.traffic_page(ui);
            return;
        }
        ui.horizontal(|ui| {
            page_title(ui, Page::TrackData, "Track data");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("Clear")).clicked() {
                    self.rec.clear();
                }
                if ui.button(tr("💾 Save log…")).on_hover_text(tr("Save every message as a table (CSV) you can open in Excel")).clicked() {
                    self.save_log();
                }
                ui.checkbox(&mut self.show_status, tr("Show status messages"));
            });
        });
        ui.label(
            RichText::new(tr("Everything the Control Unit sends, decoded. Use it to check that lap times from the track match real time."))
                .color(DIM),
        );
        ui.add_space(10.0);

        // ---- summary cards
        let total = ui.available_width();
        let gap = 16.0 + 2.0 * ui.spacing().item_spacing.x;
        let w = ((total - 2.0 * gap) / 3.0).floor() - 1.0;
        let small = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
            egui::Frame::new().fill(PANEL).corner_radius(CornerRadius::same(8)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(w - 28.0);
                ui.set_min_height(92.0);
                ui.vertical(|ui| add(ui));
            });
        };
        ui.horizontal_top(|ui| {
            small(ui, w, &mut |ui| {
                card_head(ui, "CONNECTION");
                let (txt, col) = match &self.conn {
                    Conn::Off => ("Not connected".to_string(), DIM),
                    Conn::Connecting(s) => (s.clone(), ACCENT),
                    Conn::Online(s) => (s.clone(), GOOD),
                    Conn::Demo => ("Demo (simulated track)".to_string(), PURPLE),
                };
                ui.label(RichText::new(tr(txt)).size(16.0).color(col));
                let fw = match (&self.rec.version, &self.conn) {
                    (Some(v), _) => format!("Firmware version {v}"),
                    (None, Conn::Online(_)) => "Firmware version: waiting for answer".into(),
                    _ => "Firmware version: –".into(),
                };
                ui.label(RichText::new(tr(fw)).color(DIM));
            });
            ui.add_space(16.0);
            small(ui, w, &mut |ui| {
                card_head(ui, "TRACK CLOCK CHECK");
                match self.rec.verdict() {
                    ClockVerdict::Waiting => {
                        ui.label(RichText::new(tr("Waiting for data…")).size(16.0).color(ACCENT));
                        ui.label(RichText::new(tr("Drive for at least 5 seconds. The app compares the track's clock with this computer's clock.")).size(12.0).color(DIM));
                    }
                    ClockVerdict::Milliseconds(r) => {
                        ui.label(RichText::new(tr("✔ Milliseconds confirmed")).size(16.0).color(GOOD));
                        ui.label(RichText::new(tr(format!("Track clock and computer agree ({:.3} track ticks per ms).", r))).size(12.0).color(DIM));
                    }
                    ClockVerdict::Unexpected(r) => {
                        ui.label(RichText::new(tr("⚠ Track clock does not match")).size(16.0).color(BAD));
                        ui.label(RichText::new(tr(format!("{:.3} track ticks per real millisecond – lap times may be wrong. Please save the log and share it.", r))).size(12.0).color(DIM));
                    }
                }
            });
            ui.add_space(16.0);
            small(ui, w, &mut |ui| {
                card_head(ui, "MESSAGES");
                ui.label(RichText::new(tr(format!("{} sensor messages", self.rec.timers))).size(16.0));
                ui.label(RichText::new(tr(format!("{} status changes", self.rec.statuses))).color(DIM));
            });
        });
        ui.add_space(12.0);

        // ---- message table
        let cols = [("TIME", 70.0), ("RAW MESSAGE", 170.0), ("CAR", 60.0), ("TRACK TIMESTAMP", 150.0), ("SENSOR", 110.0), ("LAP (TRACK)", 120.0), ("LAP (COMPUTER)", 130.0), ("DIFFERENCE", 110.0)];
        ui.horizontal(|ui| {
            for (name, w) in cols {
                ui.add_sized([w, 18.0], egui::Label::new(RichText::new(tr(name)).size(12.0).color(DIM)));
            }
        });
        ui.separator();
        let rows: Vec<&trackdata::Entry> = self.rec.entries.iter().rev().filter(|e| self.show_status || !e.is_status).take(300).collect();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if rows.is_empty() {
                ui.label(RichText::new(tr("No messages yet. Connect to the track (or start the demo) and drive.")).color(DIM));
            }
            for e in rows {
                ui.horizontal(|ui| {
                    let cell = |ui: &mut egui::Ui, w: f32, t: RichText| {
                        ui.add_sized([w, 20.0], egui::Label::new(t).truncate());
                    };
                    cell(ui, cols[0].1, RichText::new(tr(format!("{:.1} s", e.pc_s))).monospace().color(DIM));
                    cell(ui, cols[1].1, RichText::new(tr(&e.raw)).monospace());
                    if e.is_status {
                        cell(ui, cols[2].1, RichText::new(tr("–")).color(DIM));
                        cell(ui, cols[3].1, RichText::new(tr("status (fuel, lights, pit)")).color(DIM));
                        return;
                    }
                    match e.car {
                        Some(c) => cell(ui, cols[2].1, RichText::new(tr(format!("{}", c + 1))).strong().color(self.color_of(c))),
                        None => cell(ui, cols[2].1, RichText::new(tr("–"))),
                    }
                    cell(ui, cols[3].1, RichText::new(tr(e.timestamp.map(|t| t.to_string()).unwrap_or_default())).monospace());
                    let sensor = match e.sector {
                        1 => "finish line".to_string(),
                        n => format!("sector {n}"),
                    };
                    cell(ui, cols[4].1, RichText::new(tr(sensor)));
                    let lt = e.lap_track.map(fmt_ms).unwrap_or("–".into());
                    cell(ui, cols[5].1, RichText::new(tr(lt)).monospace());
                    let lp = e.lap_pc.map(fmt_ms).unwrap_or("–".into());
                    cell(ui, cols[6].1, RichText::new(tr(lp)).monospace().color(DIM));
                    match (e.lap_track, e.lap_pc) {
                        (Some(a), Some(b)) => {
                            let d = a as i64 - b as i64;
                            let c = if d.abs() <= 60 { GOOD } else { ACCENT };
                            cell(ui, cols[7].1, RichText::new(tr(format!("{:+} ms", d))).monospace().color(c));
                        }
                        _ => cell(ui, cols[7].1, RichText::new(tr("–")).color(DIM)),
                    }
                });
            }
        });
    }

    fn save_log(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Save track log")
            .set_file_name("track-log.csv")
            .add_filter("Table (CSV)", &["csv"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, self.rec.csv()) {
            Ok(()) => self.push_log(format!("Log saved: {}", path.display())),
            Err(e) => self.push_log(format!("Could not save the log: {e}")),
        }
    }
}

/// A driver's round profile picture in `r` (the middle square of the picture), with a ring
/// in `color`. Without a picture: the first letter of the name on that colour.
fn paint_avatar(p: &egui::Painter, r: Rect, tex: Option<&egui::TextureHandle>, name: &str, color: Color32) {
    let radius = CornerRadius::same((r.width() / 2.0).min(255.0) as u8);
    match tex {
        Some(t) => {
            let size = t.size_vec2();
            let uv = if size.x > size.y {
                Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(size.y / size.x.max(1.0), 1.0))
            } else {
                Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(1.0, size.x / size.y.max(1.0)))
            };
            p.add(egui::epaint::RectShape::filled(r, radius, Color32::WHITE).with_texture(t.id(), uv));
        }
        None => {
            p.circle_filled(r.center(), r.width() / 2.0, color);
            let letter: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            p.text(r.center(), Align2::CENTER_CENTER, letter, FontId::proportional(r.width() * 0.55), ink_on(color));
        }
    }
    p.circle_stroke(r.center(), r.width() / 2.0, Stroke::new((r.width() * 0.06).max(1.5), color));
}

fn car_badge(ui: &mut egui::Ui, i: usize, size: f32, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(5), color);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, tr(format!("{}", i + 1)), FontId::proportional(size * 0.6), ink_on(color));
}

/// Draw a car photo filling `rect` (cropped to fit), or a drawn car shape
/// in the car's colour when there is no photo.
fn paint_photo(ui: &egui::Ui, rect: Rect, tex: Option<&egui::TextureHandle>, color: Color32, radius: u8) {
    if let Some(t) = tex {
        let [tw, th] = t.size();
        let ta = tw as f32 / th.max(1) as f32;
        let ra = rect.width() / rect.height();
        let uv = if ta > ra {
            let w = ra / ta;
            Rect::from_min_max(Pos2::new(0.5 - w / 2.0, 0.0), Pos2::new(0.5 + w / 2.0, 1.0))
        } else {
            let h = ta / ra;
            Rect::from_min_max(Pos2::new(0.0, 0.5 - h / 2.0), Pos2::new(1.0, 0.5 + h / 2.0))
        };
        egui::Image::new((t.id(), rect.size())).uv(uv).corner_radius(CornerRadius::same(radius)).paint_at(ui, rect);
        return;
    }
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(radius), Color32::from_rgb(38, 42, 55));
    // Simple side view of a slot car: body, cabin, two wheels.
    let s = (rect.width() / 64.0).min(rect.height() / 42.0);
    let c = rect.center();
    let body = Rect::from_center_size(c + Vec2::new(0.0, 3.0 * s), Vec2::new(50.0 * s, 11.0 * s));
    let cabin = Rect::from_center_size(c + Vec2::new(-2.0 * s, -5.0 * s), Vec2::new(22.0 * s, 9.0 * s));
    p.rect_filled(cabin, CornerRadius::same((4.0 * s) as u8), color.gamma_multiply(0.7));
    p.rect_filled(body, CornerRadius::same((5.0 * s) as u8), color);
    for dx in [-15.0, 15.0] {
        let wc = c + Vec2::new(dx * s, 9.0 * s);
        p.circle_filled(wc, 5.0 * s, Color32::from_gray(20));
        p.circle_filled(wc, 2.0 * s, Color32::from_gray(150));
    }
}

/// Black or white text, whichever reads better on `bg`.
fn ink_on(bg: Color32) -> Color32 {
    let l = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if l > 140.0 { Color32::BLACK } else { Color32::WHITE }
}

/// A rounded panel of fixed width.
fn card(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, CARD_EDGE))
        .shadow(CARD_SHADOW)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            ui.set_min_height(480.0);
            ui.vertical(add);
        });
}

/// Thin edge and soft shadow of every card.
const CARD_EDGE: Color32 = Color32::from_rgb(40, 45, 60);
const CARD_SHADOW: egui::Shadow = egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(110) };

/// Icon, name and colour of each page (tabs and page banners).
fn page_meta(page: Page) -> (&'static str, &'static str, Color32) {
    match page {
        Page::Session => ("🏁", "Session", ACCENT),
        Page::Championship => ("🏆", "Championship", Color32::from_rgb(255, 150, 40)),
        Page::Garage => ("👤", "Drivers", Color32::from_rgb(70, 150, 255)),
        Page::Layout => ("🎨", "Layout", PURPLE),
        Page::Tuning => ("🔧", "Tuning", Color32::from_rgb(40, 200, 200)),
        Page::Tyres => ("◎", "Tyres", GOOD),
        Page::Penalties => ("⚖", "Penalties", BAD),
        Page::Stats => ("📈", "Stats", Color32::from_rgb(120, 220, 90)),
        Page::Tracks => ("🗺", "Tracks", Color32::from_rgb(40, 200, 200)),
        Page::Vehicles => ("🚗", "Vehicles", Color32::from_rgb(60, 190, 255)),
        Page::Assign => ("🔌", "Assign", Color32::from_rgb(255, 120, 80)),
        Page::Announce => ("🔊", "Announcements", Color32::from_rgb(255, 170, 60)),
        Page::TrackData => ("📡", "Data", Color32::from_rgb(150, 160, 185)),
    }
}

/// A rectangle filled with a colour that fades from left to right.
fn paint_fade(p: &egui::Painter, r: Rect, left: Color32, right: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), left);
    mesh.colored_vertex(r.right_top(), right);
    mesh.colored_vertex(r.right_bottom(), right);
    mesh.colored_vertex(r.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}

/// Coloured glow and a faint chequered flag behind the top of a page.
fn paint_page_backdrop(p: &egui::Painter, area: Rect, color: Color32) {
    let band = Rect::from_min_size(area.min, Vec2::new(area.width(), 92.0));
    paint_fade(p, band, color.gamma_multiply(0.16), Color32::TRANSPARENT);
    // fade the band out downwards
    let mut mesh = egui::Mesh::default();
    let below = Rect::from_min_size(band.left_bottom(), Vec2::new(area.width(), 40.0));
    mesh.colored_vertex(below.left_top(), color.gamma_multiply(0.16));
    mesh.colored_vertex(below.right_top(), Color32::TRANSPARENT);
    mesh.colored_vertex(below.right_bottom(), Color32::TRANSPARENT);
    mesh.colored_vertex(below.left_bottom(), Color32::TRANSPARENT);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
    // chequered flag pattern, fading towards the middle
    let sq = 12.0;
    let cols = 22;
    for y in 0..6 {
        for x in 0..cols {
            if (x + y) % 2 == 0 {
                let fade = x as f32 / cols as f32;
                let a = (fade * fade * 14.0) as u8;
                let r = Rect::from_min_size(Pos2::new(area.right() - (cols - x) as f32 * sq, area.top() + y as f32 * sq), Vec2::splat(sq));
                p.rect_filled(r, 0.0, Color32::from_white_alpha(a));
            }
        }
    }
    // a thin coloured line along the very top
    paint_fade(p, Rect::from_min_size(area.min, Vec2::new(area.width(), 2.0)), color, color.gamma_multiply(0.0));
}

/// The page's icon on a coloured tile.
fn page_icon(ui: &mut egui::Ui, page: Page) {
    let (icon, _, color) = page_meta(page);
    let (r, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(10), color);
    // a little shine on the upper half
    p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), r.height() * 0.5)), CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 }, Color32::from_white_alpha(28));
    p.text(r.center(), Align2::CENTER_CENTER, tr(icon), FontId::proportional(21.0), ink_on(color));
    ui.add_space(4.0);
}

/// Page title with a short explanation next to it.
fn page_header(ui: &mut egui::Ui, page: Page, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        page_title(ui, page, title);
        ui.add_space(14.0);
        ui.add(egui::Label::new(RichText::new(tr(subtitle)).color(DIM)).wrap());
    });
}

/// Big page title with its icon on a coloured tile.
fn page_title(ui: &mut egui::Ui, page: Page, title: &str) {
    page_icon(ui, page);
    ui.label(RichText::new(tr(title)).size(25.0).strong());
}

/// Card heading with an icon and colour that fit the title.
/// A small search box with a magnifier and a button to empty it.
fn search_box(ui: &mut egui::Ui, query: &mut String, hint: &str, width: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let frame = egui::Frame::new().fill(Color32::from_rgb(24, 27, 36)).stroke(Stroke::new(1.0_f32, CARD_EDGE)).corner_radius(CornerRadius::same(14)).inner_margin(egui::Margin::symmetric(10, 3));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("🔍").size(13.0).color(DIM));
                let w = (width - 70.0).max(60.0);
                ui.add(egui::TextEdit::singleline(query).hint_text(tr(hint)).frame(false).desired_width(w));
                if !query.is_empty() && ui.small_button("✖").on_hover_text(tr("Clear the search")).clicked() {
                    query.clear();
                }
            });
        });
    });
}

/// Does the search `query` match? Every word must appear in one of the `fields` (upper/lower case doesn't matter).
fn search_hit(query: &str, fields: &[&str]) -> bool {
    let hay = fields.join(" ").to_lowercase();
    query.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

fn card_head(ui: &mut egui::Ui, title: &str) {
    let t = title.to_uppercase();
    let has = |w: &str| t.contains(w);
    let blue = Color32::from_rgb(70, 150, 255);
    let teal = Color32::from_rgb(40, 200, 200);
    let orange = Color32::from_rgb(255, 150, 40);
    let (icon, color) = if has("PENALT") || has("REASON") {
        ("⚖", BAD)
    } else if has("WEATHER") {
        ("☔", blue)
    } else if has("TYRE") {
        ("◎", GOOD)
    } else if has("SESSION TYPE") {
        ("🏁", ACCENT)
    } else if has("TRACK CONTROL") {
        ("⚑", BAD)
    } else if has("SAFETY") {
        ("⚠", ACCENT)
    } else if has("TRACK RECORD") {
        ("🏆", ACCENT)
    } else if has("TRACK") || has("DETAILS") {
        ("🗺", teal)
    } else if has("SESSION SCREEN") || has("PREVIEW") || has("LOOK") {
        ("📺", PURPLE)
    } else if has("CHAMPIONSHIP") || has("POINTS") || has("NOW") || has("ROUNDS") {
        ("🏆", orange)
    } else if has("DRIVER") || has("WHO") {
        ("👤", blue)
    } else if has("CAR") {
        ("🚗", teal)
    } else if has("HISTORY") || has("RECORD") {
        ("📈", Color32::from_rgb(120, 220, 90))
    } else if has("CONNECTION") || has("MESSAGES") {
        ("📡", DIM)
    } else if has("CLOCK") {
        ("⏱", ACCENT)
    } else if has("STANDINGS") {
        ("🏆", ACCENT)
    } else {
        ("•", ACCENT)
    };
    section_head(ui, icon, title, color);
}

/// Section heading inside a card: a coloured bar, an icon and the title.
fn section_head(ui: &mut egui::Ui, icon: &str, title: &str, color: Color32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(4.0, 18.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(2), color);
        ui.label(RichText::new(tr(icon)).size(15.0).color(color));
        ui.label(RichText::new(tr(title)).size(13.5).color(Color32::from_rgb(205, 211, 224)).strong());
    });
    ui.add_space(2.0);
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned());
    let page = if args.iter().any(|a| a == "--garage") {
        Page::Garage
    } else if args.iter().any(|a| a == "--trackdata") {
        Page::TrackData
    } else if args.iter().any(|a| a == "--layout") {
        Page::Layout
    } else if args.iter().any(|a| a == "--tuning") {
        Page::Tuning
    } else if args.iter().any(|a| a == "--penalties") {
        Page::Penalties
    } else if args.iter().any(|a| a == "--champ") {
        Page::Championship
    } else if args.iter().any(|a| a == "--tyres") {
        Page::Tyres
    } else if args.iter().any(|a| a == "--announce") {
        Page::Announce
    } else if args.iter().any(|a| a == "--vehicles") {
        Page::Vehicles
    } else if args.iter().any(|a| a == "--assign") {
        Page::Assign
    } else if args.iter().any(|a| a == "--tracks") {
        Page::Tracks
    } else if args.iter().any(|a| a == "--stats") {
        Page::Stats
    } else {
        Page::Session
    };
    let sample_photo = args.iter().position(|a| a == "--sample-photo").and_then(|i| args.get(i + 1).cloned());
    let spectator_test = args.iter().any(|a| a == "--spectator");
    // Test aid: a championship in progress (round 1 done, round 2 race running).
    let args_champ = args.iter().any(|a| a == "--champ");
    let args_pick = args.iter().any(|a| a == "--pick");
    // Test aid: start with one of the ready-made layouts.
    let preset = args.iter().position(|a| a == "--preset").and_then(|i| args.get(i + 1).cloned());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lap Board – Settings")
        .with_inner_size([1280.0, 780.0])
        .with_min_inner_size([900.0, 560.0]);
    if screenshot.is_some() {
        // Taking a picture for a check: don't steal focus from the person.
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("Lap Board", options, Box::new(move |cc| {
        let mut app = App::new(cc, screenshot, page, sample_photo);
        app.spectator_in_main = spectator_test;
        if let (Some(k), true) = (args.iter().position(|a| a == "--layout-tab").and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<u8>().ok()), app.screenshot.is_some()) {
            // Test aid: open a tab of the layout page, with a personal look for tab 2.
            app.layout_tab = k.min(4);
            if k == 2 {
                app.layout.title = "Friday Night Cup".into();
                app.layout.accent = [70, 150, 255];
                app.layout.theme = layout::Theme::RacingRed;
            }
        }
        if spectator_test && app.screenshot.is_some() {
            // Test aid: show place-change arrows and a new-lap flash in the picture.
            let order = app.race.standings();
            let now = Instant::now();
            if order.len() >= 4 {
                app.board_moves[order[2]] = (1, Some(now));
                app.board_moves[order[3]] = (-1, Some(now));
                app.board_laps[order[1]] = (app.race.cars[order[1]].laps.len(), Some(now));
            }
            for i in 0..CARS {
                if app.board_laps[i].1.is_none() {
                    app.board_laps[i].0 = app.race.cars[i].laps.len();
                }
            }
            app.board_prev = order;
        }
        if spectator_test {
            app.second_screen = false;
        }
        if args.iter().any(|a| a == "--stats-drivers") && app.screenshot.is_some() {
            app.stats_tab = stats_page::StatsTab::Drivers;
        }
        if args.iter().any(|a| a == "--stats-cars") && app.screenshot.is_some() {
            app.stats_tab = stats_page::StatsTab::Cars;
        }
        // Test aid: times being deleted: one already gone, two picked (--stats-edit).
        if args.iter().any(|a| a == "--stats-edit") && app.screenshot.is_some() {
            app.stats_edit = true;
            if let Some((at, c)) = app.history.sessions.last().and_then(|s| s.entries.first().map(|e| (s.at, e.controller))) {
                app.history.remove_best(at, c);
                app.stats_pick = vec![(at, c, 4), (at, c, 6)];
            }
        }
        if args_pick && app.screenshot.is_some() {
            // Test aid: a penalty picked and waiting for "Confirm".
            app.pen_car = Some(1);
            app.pen_pick = Some(1);
        }
        if page == Page::Penalties && app.screenshot.is_some() {
            app.sample_penalties();
        }
        if args_champ && app.screenshot.is_some() {
            app.sample_championship();
        }
        match preset.as_deref() {
            Some("big") => app.layout = layout::Layout::big_screen(),
            Some("race") => app.layout = layout::Layout::race_focus(),
            Some("minimal") => app.layout = layout::Layout::minimal(),
            _ => {}
        }
        Ok(Box::new(app))
    }))
}
