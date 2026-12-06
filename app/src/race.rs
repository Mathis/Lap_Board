//! Race bookkeeping: laps, best laps, positions, gaps and penalties.

use crate::penalties::PenaltyKind;
use crate::protocol::{Frame, Status};
pub use crate::weather::TyreKind;
use std::time::{Duration, Instant};

pub const CARS: usize = 8;
/// Controller 8 is the pace car (safety car) of the Control Unit: never in the standings.
pub const PACE_CAR: usize = 7;
/// The pace car counts as "out" this long after its last crossing.
const PACE_OUT_SECS: u64 = 25;
/// Crossings closer together than this are treated as a double trigger.
const MIN_LAP_MS: u32 = 1_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Training,
    /// A race over a fixed number of laps.
    Race { laps: u32 },
    /// Drive as many laps as you can in `mins` minutes; then everyone finishes the lap they are on.
    Timed { mins: u32 },
    /// A long timed race in which every car must make `stops` pit stops (a missing stop costs a lap).
    Endurance { mins: u32, stops: u32 },
    /// Every `every` laps of the leader, the last car is knocked out, until one is left.
    Knockout { every: u32 },
    /// Two cars start on opposite sides of the track (half a lap apart); whoever catches
    /// the other wins. After `laps` laps (0 = no limit) the car that gained more wins.
    Pursuit { laps: u32 },
}

impl Mode {
    /// Every mode except free training is a race with a result.
    pub fn is_race(self) -> bool {
        !matches!(self, Mode::Training)
    }

    /// Minutes of a race against the clock.
    pub fn minutes(self) -> Option<u32> {
        match self {
            Mode::Timed { mins } | Mode::Endurance { mins, .. } => Some(mins),
            _ => None,
        }
    }

    /// Short name, e.g. for the statistics.
    pub fn label(self) -> String {
        match self {
            Mode::Training => "Free training".into(),
            Mode::Race { laps } => format!("Race ({laps} laps)"),
            Mode::Timed { mins } => format!("Timed race ({mins} min)"),
            Mode::Endurance { mins, stops } => format!("Endurance ({mins} min, {stops} stops)"),
            Mode::Knockout { every } => format!("Knockout (every {every} laps)"),
            Mode::Pursuit { laps } => format!("Pursuit race (max {laps} laps)"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Car {
    pub name: String,
    pub active: bool,
    /// Timestamps (ms, Control Unit clock) of each finish-line crossing.
    pub crossings: Vec<u32>,
    pub laps: Vec<u32>,
    /// Best lap that counts (deleted laps are left out).
    pub best: Option<u32>,
    pub fuel: u8,
    pub in_pit: bool,
    pub pit_stops: u32,
    pub finished: bool,
    // ---- penalties
    /// Seconds of time penalties, in ms.
    pub penalty_ms: u32,
    /// Laps taken away.
    pub penalty_laps: u32,
    /// Drive-throughs still to be served.
    pub drive_through: u32,
    pub warnings: u32,
    pub dsq: bool,
    /// Lap numbers (0-based) that don't count.
    pub deleted: Vec<usize>,
    /// Stop & go penalties still to serve (seconds each), oldest first.
    pub stop_go: Vec<u32>,
    /// When the car stopped in the pits to serve the first stop & go.
    pub serving_since: Option<Instant>,
    /// Show "GO!" until this moment after a stop & go was served.
    pub go_until: Option<Instant>,
    /// How many stop & go penalties were served / added as time at the finish.
    pub stop_go_served: u32,
    pub stop_go_converted: u32,
    // ---- tyres
    /// Tyre condition in percent (100 = new, 0 = worn out).
    pub tyre: f32,
    /// Laps driven on the current set.
    pub tyre_laps: u32,
    /// How many times the tyres were changed this session.
    pub tyre_changes: u32,
    /// When the car stopped in the pits for a tyre change.
    pub tyre_since: Option<Instant>,
    /// Show "NEW TYRES" until this moment after a change.
    pub tyre_done_until: Option<Instant>,
    /// Warnings already given for the current set (1 = low, 2 = worn out).
    pub tyre_warned: u8,
    /// Slicks or rain tyres.
    pub tyre_kind: TyreKind,
    /// Knockout race: the car was knocked out as the n-th (0 = first out).
    pub out_at: Option<usize>,
    /// Last crossing that did not count (empty tank or disqualified): the next
    /// counted lap is timed from here.
    pub resume_from: Option<u32>,
    /// Why the last crossing did not count (0 = it counted, 1 = empty tank, 2 = DSQ).
    pub blocked: u8,
    /// The connection was lost: the next crossing only starts the timing again.
    pub restart: bool,
}

impl Car {
    pub fn last(&self) -> Option<u32> {
        self.laps.last().copied()
    }

    /// Laps that count (after lap deductions).
    pub fn lap_count(&self) -> usize {
        self.laps.len().saturating_sub(self.penalty_laps as usize)
    }

    /// Time at the end of counted lap `n` (n ≥ 1), including time penalties.
    fn time_at(&self, n: usize) -> Option<u64> {
        let idx = n + self.penalty_laps as usize;
        self.crossings.get(idx).map(|&t| t as u64 + self.penalty_ms as u64)
    }

    fn race_time(&self) -> u64 {
        match self.lap_count() {
            0 => u64::MAX,
            n => self.time_at(n).unwrap_or(u64::MAX),
        }
    }

    fn recompute_best(&mut self) {
        self.best = self.laps.iter().enumerate().filter(|(k, _)| !self.deleted.contains(k)).map(|(_, &l)| l).min();
    }

    /// Seconds still to wait while serving a stop & go in the pits.
    pub fn stop_go_left(&self, now: Instant) -> Option<f32> {
        let since = self.serving_since?;
        let need = *self.stop_go.first()? as f32;
        Some((need - now.saturating_duration_since(since).as_secs_f32()).max(0.0))
    }

    /// Show "GO!" right after a stop & go was served.
    pub fn show_go(&self, now: Instant) -> bool {
        self.go_until.is_some_and(|t| now < t)
    }

    /// Seconds still to wait while the tyres are being changed in the pits.
    pub fn tyre_change_left(&self, now: Instant, secs: f32) -> Option<f32> {
        let since = self.tyre_since?;
        Some((secs - now.saturating_duration_since(since).as_secs_f32()).max(0.0))
    }

    /// Show "NEW TYRES" right after a change.
    pub fn show_new_tyres(&self, now: Instant) -> bool {
        self.tyre_done_until.is_some_and(|t| now < t)
    }

    /// Put on a fresh set of tyres.
    fn fit_new_tyres(&mut self, now: Instant, kind: TyreKind) {
        self.tyre_kind = kind;
        self.tyre = 100.0;
        self.tyre_laps = 0;
        self.tyre_changes += 1;
        self.tyre_since = None;
        self.tyre_warned = 0;
        self.tyre_done_until = Some(now + Duration::from_secs(3));
    }

    /// Short penalty tag for the board, e.g. "+5 s  −1 lap".
    pub fn penalty_tag(&self) -> Option<String> {
        if self.dsq {
            return Some("DSQ".into());
        }
        let now = Instant::now();
        let mut parts = Vec::new();
        if let Some(left) = self.stop_go_left(now) {
            parts.push(format!("WAIT {} s", left.ceil() as u32));
        } else if self.show_go(now) {
            parts.push("GO!".into());
        } else if let Some(&s) = self.stop_go.first() {
            parts.push(format!("STOP {s} s"));
        }
        if self.penalty_ms > 0 {
            parts.push(format!("+{} s", self.penalty_ms / 1000));
        }
        if self.penalty_laps > 0 {
            parts.push(format!("−{} lap{}", self.penalty_laps, if self.penalty_laps == 1 { "" } else { "s" }));
        }
        if self.drive_through > 0 {
            parts.push("DRIVE-THROUGH".into());
        }
        if self.warnings > 0 {
            parts.push(format!("{} warning{}", self.warnings, if self.warnings == 1 { "" } else { "s" }));
        }
        (!parts.is_empty()).then(|| parts.join("  "))
    }
}

/// Tyre wear for a normal set at wear speed 100 %: percent per lap (a set lasts about 25 laps).
pub const TYRE_WEAR_PER_LAP: f32 = 4.0;
/// Tyres below this are "worn" (warning, slower car).
pub const TYRE_LOW: f32 = 25.0;

/// Lowest setting of the engine power left on completely worn tyres (percent).
pub const WORN_POWER_MIN: u32 = 20;

/// How tyres wear and how they are changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TyreSettings {
    /// Tyres are simulated at all.
    pub enabled: bool,
    /// Wear speed: 1.0 = normal, 0.25 = very slow, 3.0 = extreme.
    pub wear: f32,
    /// How long a car must stand in the pit lane for new tyres (seconds, 0 = at once).
    pub change_secs: u32,
    /// Change tyres when a car stops in the pit lane.
    pub change_in_pits: bool,
    /// Worn tyres lower the car's engine power on the track.
    pub slow_car: bool,
    /// Engine power left on completely worn tyres, in percent of the car's own power.
    pub worn_power: u32,
}

impl Default for TyreSettings {
    fn default() -> Self {
        TyreSettings { enabled: true, wear: 1.0, change_secs: 3, change_in_pits: true, slow_car: true, worn_power: 50 }
    }
}

impl TyreSettings {
    /// Percent lost per lap.
    pub fn per_lap(&self) -> f32 {
        TYRE_WEAR_PER_LAP * self.wear
    }

    /// About how many laps a set lasts until it is worn out (None = never).
    pub fn laps_per_set(&self) -> Option<u32> {
        (self.enabled && self.wear > 0.001).then(|| (100.0 / self.per_lap()).round() as u32)
    }

    /// A word for the wear speed.
    pub fn wear_name(&self) -> &'static str {
        match self.wear {
            w if w <= 0.001 => "Off",
            w if w < 0.6 => "Slow",
            w if w < 0.9 => "Light",
            w if w <= 1.15 => "Normal",
            w if w <= 1.75 => "Fast",
            w if w <= 2.4 => "Very fast",
            _ => "Extreme",
        }
    }

    /// Engine power steps taken away from a car with power `speed` (0..=15) on tyres in
    /// condition `tyre`: nothing down to 50 %, then more and more, until a worn out set
    /// leaves only `worn_power` percent.
    pub fn speed_drop(&self, tyre: f32, speed: u8) -> u8 {
        if !self.enabled || !self.slow_car || tyre >= 50.0 {
            return 0;
        }
        let worn = (50.0 - tyre.max(0.0)) / 50.0;
        let keep = 1.0 - worn * (1.0 - self.worn_power.clamp(WORN_POWER_MIN, 100) as f32 / 100.0);
        // never stop a car completely, it still has to reach the pits
        speed.saturating_sub(((speed as f32 * keep).round() as u8).max(1))
    }

    fn file() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(std::path::PathBuf::from(base).join("LapBoard").join("tyres.txt"))
    }

    pub fn load() -> TyreSettings {
        let mut t = TyreSettings::default();
        let Some(text) = Self::file().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return t;
        };
        for line in text.lines() {
            match line.split_once('\t') {
                Some(("enabled", v)) => t.enabled = v == "1",
                Some(("wear", v)) => t.wear = v.parse::<f32>().unwrap_or(1.0).clamp(0.0, 3.0),
                Some(("change_secs", v)) => t.change_secs = v.parse::<u32>().unwrap_or(3).min(15),
                Some(("change_in_pits", v)) => t.change_in_pits = v == "1",
                Some(("slow_car", v)) => t.slow_car = v == "1",
                Some(("worn_power", v)) => t.worn_power = v.parse::<u32>().unwrap_or(50).clamp(WORN_POWER_MIN, 100),
                _ => {}
            }
        }
        t
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let f = |v: bool| if v { 1 } else { 0 };
        let text = format!(
            "enabled\t{}\nwear\t{:.2}\nchange_secs\t{}\nchange_in_pits\t{}\nslow_car\t{}\nworn_power\t{}\n",
            f(self.enabled),
            self.wear,
            self.change_secs,
            f(self.change_in_pits),
            f(self.slow_car),
            self.worn_power
        );
        let _ = std::fs::write(path, text);
    }
}

#[derive(Clone, Debug)]
pub struct Race {
    pub cars: Vec<Car>,
    pub mode: Mode,
    pub status: Status,
    pub has_status: bool,
    pub running: bool,
    /// First car to take the chequered flag (the race is over for the leader).
    pub winner: Option<usize>,
    /// Car with the overall best lap that counts, for highlighting.
    pub best_overall: Option<(usize, u32)>,
    pub last_event_ts: u32,
    /// Chequered flag in a timed session: each car's next crossing is its last.
    pub flag: bool,
    /// Starting grid (cars in order) – decides the order before anyone has a lap.
    pub grid: Vec<usize>,
    /// Cars in the order they completed the full race distance.
    pub finish_order: Vec<usize>,
    /// The race was ended (all cars home, or by hand): no more laps count.
    pub ended: bool,
    /// Tyre wear and tyre changes.
    pub tyres: TyreSettings,
    /// Extra messages (tyre warnings) handed out by the next `tick`.
    notes: Vec<String>,
    /// Tyres fitted at a pit stop: rain tyres while it rains, else slicks.
    pub pit_kind: TyreKind,
    /// Races against the clock: when the first car crossed the line.
    pub clock_start: Option<Instant>,
    /// Knockout: how many cars are out, and the leader's lap of the last knockout.
    ko_count: usize,
    ko_last_lap: u32,
    /// When the pace car (controller 8) last crossed the line.
    pub pace_seen: Option<Instant>,
    /// The track is stopped (Stop key / start lights on the Control Unit) since this moment.
    pub stopped_since: Option<Instant>,
    /// The clocks have been held up to this moment.
    held_until: Option<Instant>,
    /// Last sensor message (track clock, computer clock) and how long the track stood since.
    clock_ref: Option<(u32, Instant)>,
    stopped_since_ref: Duration,
    /// Milliseconds of stops taken out of the track's clock.
    clock_offset: u32,
    /// Pursuit race: the car starting at the line and the one starting opposite.
    pub pursuit: [usize; 2],
    /// Pursuit race: how far the first car is ahead of the second (laps, estimated at each crossing).
    pub pursuit_gap: Option<f32>,
    /// Qualifying over a number of laps: each car is done after this many laps.
    pub quali_laps: Option<u32>,
}

pub const DEFAULT_NAMES: [&str; CARS] =
    ["Driver 1", "Driver 2", "Driver 3", "Driver 4", "Driver 5", "Driver 6", "Ghost car", "Pace car"];

impl Race {
    pub fn new() -> Race {
        let cars = (0..CARS)
            .map(|i| Car { name: DEFAULT_NAMES[i].to_string(), fuel: 15, tyre: 100.0, ..Default::default() })
            .collect();
        Race {
            cars,
            mode: Mode::Training,
            status: Status::default(),
            has_status: false,
            running: true,
            winner: None,
            best_overall: None,
            last_event_ts: 0,
            flag: false,
            grid: Vec::new(),
            finish_order: Vec::new(),
            ended: false,
            tyres: TyreSettings::default(),
            notes: Vec::new(),
            pit_kind: TyreKind::Slick,
            clock_start: None,
            ko_count: 0,
            ko_last_lap: 0,
            pace_seen: None,
            stopped_since: None,
            held_until: None,
            clock_ref: None,
            stopped_since_ref: Duration::ZERO,
            clock_offset: 0,
            pursuit: [0, 1],
            pursuit_gap: None,
            quali_laps: None,
        }
    }

    /// Race control fits new tyres on car `i` by hand.
    pub fn change_tyres(&mut self, i: usize) -> Option<String> {
        let kind = self.pit_kind;
        self.change_tyres_to(i, kind)
    }

    /// Race control fits a new set of `kind` tyres on car `i` by hand.
    pub fn change_tyres_to(&mut self, i: usize, kind: TyreKind) -> Option<String> {
        let c = self.cars.get_mut(i)?;
        c.fit_new_tyres(Instant::now(), kind);
        Some(format!("{}: new {} fitted", c.name, kind.name()))
    }

    /// The pace car of the Control Unit is on the track (it crossed the line a short while ago).
    pub fn pace_car_out(&self, now: Instant) -> bool {
        self.pace_seen.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(PACE_OUT_SECS))
    }

    /// Forget everything driven on controller `i` (another car or driver took it over):
    /// its laps, times and penalties are gone and it leaves the board until it crosses the line again.
    pub fn reset_car(&mut self, i: usize) {
        let Some(c) = self.cars.get_mut(i) else { return };
        let name = std::mem::take(&mut c.name);
        let active = c.active;
        let fuel = c.fuel;
        *c = Car { name, active, fuel, tyre: 100.0, tyre_kind: self.pit_kind, ..Default::default() };
        self.finish_order.retain(|&x| x != i);
        self.grid.retain(|&x| x != i);
        if self.winner == Some(i) {
            self.winner = None;
        }
        self.recompute_best_overall();
    }

    /// End the race by hand: no more laps count, the current order is the result.
    pub fn end_race(&mut self) {
        self.ended = true;
        self.running = false;
    }

    /// The race (or timed session) is over: ended by hand or every car is home.
    pub fn is_over(&self) -> bool {
        self.ended || (self.mode.is_race() && self.all_finished())
    }

    /// Races against the clock: time still to drive (None before the start or in other modes).
    pub fn time_left(&self, now: Instant) -> Option<Duration> {
        let mins = self.mode.minutes()?;
        let start = self.clock_start?;
        Some(Duration::from_secs(mins as u64 * 60).saturating_sub(now.saturating_duration_since(start)))
    }

    /// Share of the race distance (or time) done, 0..=1, for the progress bar.
    pub fn progress(&self, now: Instant) -> f32 {
        let lead = self.standings().first().map(|&i| self.cars[i].lap_count()).unwrap_or(0) as f32;
        match self.mode {
            Mode::Training => 0.0,
            Mode::Race { laps } => (lead / laps.max(1) as f32).min(1.0),
            Mode::Timed { mins } | Mode::Endurance { mins, .. } => match self.time_left(now) {
                Some(left) => 1.0 - left.as_secs_f32() / (mins.max(1) as f32 * 60.0),
                None => 0.0,
            },
            Mode::Knockout { .. } => {
                let started = self.cars.iter().filter(|c| c.active && !c.crossings.is_empty() && !c.dsq).count();
                if started < 2 { 0.0 } else { self.ko_count as f32 / (started - 1) as f32 }
            }
            // the closer to catching (half a lap gained) or to the lap limit, the fuller
            Mode::Pursuit { laps } => {
                if self.ended {
                    return 1.0;
                }
                let caught = self.pursuit_gap.map(|g| g.abs() / 0.5).unwrap_or(0.0);
                let by_laps = if laps > 0 { lead / laps as f32 } else { 0.0 };
                caught.max(by_laps).min(1.0)
            }
        }
    }

    /// Knockout: cars still in the race.
    pub fn cars_left(&self) -> usize {
        self.cars.iter().filter(|c| c.active && !c.crossings.is_empty() && !c.dsq && c.out_at.is_none()).count()
    }

    /// Knockout: laps of the leader until the next car is out.
    pub fn laps_to_knockout(&self) -> Option<u32> {
        let Mode::Knockout { every } = self.mode else { return None };
        let lead = self.standings().first().map(|&i| self.cars[i].lap_count() as u32).unwrap_or(0);
        let every = every.max(1);
        Some(every - lead % every)
    }

    /// The leader just completed lap `n`: knock out the last car every few laps.
    fn knockout_check(&mut self, i: usize, every: u32) -> Option<String> {
        let remaining: Vec<usize> = self
            .standings()
            .into_iter()
            .filter(|&k| {
                let c = &self.cars[k];
                c.active && !c.crossings.is_empty() && !c.dsq && c.out_at.is_none()
            })
            .collect();
        if remaining.len() < 2 || remaining[0] != i {
            return None;
        }
        let n = self.cars[i].lap_count() as u32;
        if n == 0 || n % every.max(1) != 0 || n <= self.ko_last_lap {
            return None;
        }
        self.ko_last_lap = n;
        let last = *remaining.last()?;
        let c = &mut self.cars[last];
        c.out_at = Some(self.ko_count);
        c.finished = true;
        self.ko_count += 1;
        let out_name = c.name.clone();
        if remaining.len() == 2 {
            // only the leader is left: the winner
            self.winner = Some(i);
            self.cars[i].finished = true;
            self.finish_order.push(i);
            self.ended = true;
            self.running = false;
            return Some(format!("{out_name} is knocked out – {} wins the knockout!", self.cars[i].name));
        }
        Some(format!("{out_name} is knocked out! {} cars left", remaining.len() - 1))
    }

    /// Clear all times and penalties but keep names and active cars.
    pub fn reset(&mut self) {
        let tyre_kind = self.pit_kind;
        for c in &mut self.cars {
            let name = std::mem::take(&mut c.name);
            let active = c.active;
            *c = Car { name, active, fuel: 15, tyre: 100.0, tyre_kind, ..Default::default() };
        }
        self.winner = None;
        self.best_overall = None;
        self.running = true;
        self.flag = false;
        self.grid.clear();
        self.finish_order.clear();
        self.ended = false;
        self.notes.clear();
        self.clock_start = None;
        self.ko_count = 0;
        self.ko_last_lap = 0;
        self.pursuit_gap = None;
        self.quali_laps = None;
        self.clock_ref = None;
        self.stopped_since_ref = Duration::ZERO;
        self.clock_offset = 0;
        // a track that is stopped right now stays stopped for the new session
        self.stopped_since = self.stopped_since.map(|_| Instant::now());
        self.held_until = self.stopped_since;
    }

    /// The winner after penalties, once the race is over.
    pub fn final_winner(&self) -> Option<usize> {
        if self.winner.is_none() && !self.ended {
            return None;
        }
        self.standings().into_iter().find(|&i| !self.cars[i].dsq)
    }

    #[allow(dead_code)]
    pub fn handle(&mut self, f: &Frame) -> Option<String> {
        self.handle_at(f, Instant::now())
    }

    /// Handle one message from the track that arrived at `now`.
    pub fn handle_at(&mut self, f: &Frame, now: Instant) -> Option<String> {
        match f {
            Frame::Status(s) => {
                let mut msg = None;
                let ty = self.tyres;
                let kind = self.pit_kind;
                for (i, c) in self.cars.iter_mut().enumerate() {
                    if s.pit[i] && !c.in_pit {
                        // entering the pits
                        c.pit_stops += 1;
                        // New tyres when they wear, or when the weather needs the other kind.
                        let tyre_change = ty.change_in_pits && c.active && (ty.enabled || c.tyre_kind != kind);
                        if tyre_change {
                            if ty.change_secs == 0 {
                                c.fit_new_tyres(now, kind);
                            } else {
                                c.tyre_since = Some(now);
                            }
                        }
                        if let Some(&secs) = c.stop_go.first() {
                            c.serving_since = Some(now);
                            msg = Some(format!("{} is in the box – wait {} s!", c.name, secs));
                        } else if c.drive_through > 0 {
                            c.drive_through -= 1;
                            msg = Some(format!("{} served the drive-through", c.name));
                        } else if tyre_change && ty.change_secs > 0 {
                            msg = Some(format!("{} is in the pits – tyre change, wait {} s", c.name, ty.change_secs));
                        } else if tyre_change {
                            msg = Some(format!("{} is in the pits – new {} fitted", c.name, kind.name()));
                        } else if c.active {
                            msg = Some(format!("{} is in the pits", c.name));
                        }
                    } else if !s.pit[i] && c.in_pit && c.serving_since.is_some() {
                        // leaving the pits before the time was up
                        c.serving_since = None;
                        c.tyre_since = None;
                        msg = Some(format!("{} left the box too early – stop & go NOT served!", c.name));
                    } else if !s.pit[i] && c.in_pit && c.tyre_since.is_some() {
                        c.tyre_since = None;
                        msg = Some(format!("{} left before the tyre change was done – still on old tyres!", c.name));
                    }
                    c.in_pit = s.pit[i];
                    c.fuel = s.fuel[i];
                }
                // Lights off (0 or 7) = the cars can drive; anything else = stopped or starting.
                self.set_stopped(!matches!(s.start, 0 | 7), now);
                self.status = s.clone();
                self.has_status = true;
                msg
            }
            Frame::Timer { car, timestamp, sector } => {
                let ts = self.without_stops(*timestamp, now);
                // The pace car (safety car of the Control Unit) is never ranked: we only note that it is out.
                if *car == PACE_CAR {
                    if *sector == 1 {
                        self.pace_seen = Some(now);
                    }
                    return None;
                }
                // The clock of a timed race starts when the first car crosses the line.
                if self.clock_start.is_none() && self.running && *sector == 1 && *car < CARS {
                    self.clock_start = Some(now);
                }
                self.crossing(*car, ts, *sector)
            }
        }
    }

    /// The track stopped or started again.
    fn set_stopped(&mut self, stopped: bool, now: Instant) {
        match (self.stopped_since, stopped) {
            (None, true) => {
                self.stopped_since = Some(now);
                self.held_until = Some(now);
                self.notes.push("Track stopped – the clocks are paused".into());
            }
            (Some(since), false) => {
                // lap times: remember how long the track stood since the last sensor message
                if let Some((_, at)) = self.clock_ref {
                    self.stopped_since_ref += now.saturating_duration_since(since.max(at));
                }
                self.stopped_since = None;
                let secs = now.saturating_duration_since(since).as_secs();
                self.notes.push(format!("Track running again – {secs} s stop not counted"));
            }
            _ => {}
        }
    }

    /// While the track is stopped no time passes for the race: push the race clock and the
    /// waiting times in the pits forward. Returns by how much, for the other clocks of the app.
    pub fn hold_clocks(&mut self, now: Instant) -> Duration {
        let Some(from) = self.held_until else { return Duration::ZERO };
        let step = now.saturating_duration_since(from);
        // after the restart this is the last step
        self.held_until = self.stopped_since.map(|_| now.max(from));
        if let Some(t) = self.clock_start.as_mut() {
            *t += step;
        }
        for c in &mut self.cars {
            if let Some(t) = c.serving_since.as_mut() {
                *t += step;
            }
            if let Some(t) = c.tyre_since.as_mut() {
                *t += step;
            }
        }
        step
    }

    /// A track timestamp with all stops taken out, so that lap times only count driving.
    /// The first message after a stop tells whether the track's own clock kept running.
    fn without_stops(&mut self, raw: u32, now: Instant) -> u32 {
        if let Some((last, at)) = self.clock_ref {
            let mut stood = self.stopped_since_ref;
            if let Some(since) = self.stopped_since {
                stood += now.saturating_duration_since(since.max(at));
            }
            if !stood.is_zero() {
                let track = raw.wrapping_sub(last) as u128;
                let computer = now.saturating_duration_since(at).as_millis();
                // a clock that froze during the stop is behind the computer by about that long
                if track + stood.as_millis() / 2 > computer {
                    self.clock_offset = self.clock_offset.wrapping_add(stood.as_millis() as u32);
                }
            }
        }
        self.clock_ref = Some((raw, now));
        self.stopped_since_ref = Duration::ZERO;
        raw.wrapping_sub(self.clock_offset)
    }

    /// Time between `ahead` and `behind` at the line, `back` laps before the last lap of
    /// `behind` (0 = its last lap), in ms. None when they can't be compared yet.
    pub fn interval(&self, ahead: usize, behind: usize, back: usize) -> Option<u32> {
        let n = self.cars[behind].lap_count().checked_sub(back)?;
        if n == 0 {
            return None;
        }
        let a = self.cars[ahead].time_at(n)?;
        let b = self.cars[behind].time_at(n)?;
        // during an overtake the car now ahead was still behind at that line: the distance counts
        Some(a.abs_diff(b).min(u32::MAX as u64) as u32)
    }

    /// The connection is back after it was lost: laps driven in between were not seen, so each
    /// car's next crossing starts its timing afresh instead of making one very long lap.
    pub fn reconnected(&mut self) {
        for c in &mut self.cars {
            if !c.crossings.is_empty() {
                c.restart = true;
            }
        }
    }

    /// The connection is gone: forget what the track last reported.
    pub fn forget_track(&mut self) {
        self.status = Status::default();
        self.has_status = false;
        self.stopped_since = None;
        self.held_until = None;
        self.clock_ref = None;
        self.stopped_since_ref = Duration::ZERO;
    }

    /// Count down stop & go penalties of cars waiting in the pits.
    pub fn tick(&mut self, now: Instant) -> Vec<String> {
        let mut out = std::mem::take(&mut self.notes);
        let change_secs = self.tyres.change_secs as f32;
        let kind = self.pit_kind;
        for c in &mut self.cars {
            if c.tyre_change_left(now, change_secs) == Some(0.0) {
                c.fit_new_tyres(now, kind);
                out.push(format!("{}: new {} fitted", c.name, kind.name()));
            }
            if c.stop_go_left(now) == Some(0.0) {
                c.stop_go.remove(0);
                c.stop_go_served += 1;
                c.go_until = Some(now + Duration::from_secs(3));
                // A second stop & go starts right away while the car is still in the box.
                c.serving_since = if c.stop_go.is_empty() { None } else { Some(now) };
                out.push(format!("{} served the stop & go – GO!", c.name));
            }
        }
        // Races against the clock: when time is up, everyone finishes the lap they are on.
        if !self.flag && self.running && self.time_left(now).is_some_and(|l| l.is_zero()) {
            self.flag = true;
            out.push("Time is up – chequered flag! Everybody finishes this lap.".into());
        }
        out
    }

    /// Race control marks the oldest stop & go of car `i` as served by hand.
    pub fn serve_stop_go(&mut self, i: usize) -> Option<String> {
        let c = &mut self.cars[i];
        if c.stop_go.is_empty() {
            return None;
        }
        c.stop_go.remove(0);
        c.stop_go_served += 1;
        c.serving_since = None;
        Some(format!("{}: stop & go marked as served", c.name))
    }

    fn crossing(&mut self, i: usize, ts: u32, sector: u8) -> Option<String> {
        if i >= CARS || sector != 1 {
            return None;
        }
        self.last_event_ts = ts;
        let target = match self.mode {
            Mode::Race { laps } => Some(laps),
            _ => None,
        };
        let fuel_mode = self.has_status && self.status.mode & crate::protocol::MODE_FUEL != 0;
        let car = &mut self.cars[i];
        car.active = true;
        if !self.running || car.finished {
            return None;
        }
        if let Some(&counted) = car.crossings.last() {
            // after a lost connection the time since the last crossing is not a lap time
            if car.restart {
                car.restart = false;
                car.resume_from = Some(ts);
                return Some(format!("{}: timing starts again after the reconnect", car.name));
            }
            let prev = car.resume_from.unwrap_or(counted);
            let lap = ts.wrapping_sub(prev);
            if lap < MIN_LAP_MS {
                return None;
            }
            // No lap counts for a disqualified car or a car with an empty tank.
            let why = if car.dsq {
                2
            } else if fuel_mode && car.fuel == 0 {
                1
            } else {
                0
            };
            if why != 0 {
                car.resume_from = Some(ts);
                let first = car.blocked != why;
                car.blocked = why;
                // after the flag this was its last lap anyway: don't keep the race open
                if self.flag && matches!(self.mode, Mode::Race { .. }) {
                    car.finished = true;
                    self.finish_order.push(i);
                }
                return first.then(|| match why {
                    2 => format!("{} is disqualified – laps no longer count", car.name),
                    _ => format!("{}: tank empty – laps don't count until refuelled in the pits", car.name),
                });
            }
            let refuelled = (car.blocked == 1).then(|| format!("{} is refuelled – laps count again", car.name));
            car.blocked = 0;
            car.resume_from = None;
            car.crossings.push(ts);
            car.laps.push(lap);
            let mut msg = None;
            // Every lap takes a little off the tyres.
            if self.tyres.enabled {
                car.tyre = (car.tyre - self.tyres.per_lap()).max(0.0);
                car.tyre_laps += 1;
                if car.tyre <= 0.0 && car.tyre_warned < 2 {
                    car.tyre_warned = 2;
                    self.notes.push(format!("{}: tyres are worn out – box now!", car.name));
                } else if car.tyre < TYRE_LOW && car.tyre_warned < 1 {
                    car.tyre_warned = 1;
                    self.notes.push(format!("{}: tyres are getting worn ({:.0} %)", car.name, car.tyre));
                }
            }
            if car.best.map_or(true, |b| lap < b) {
                car.best = Some(lap);
            }
            if !car.dsq && self.best_overall.map_or(true, |(_, b)| lap < b) {
                self.best_overall = Some((i, lap));
                msg = Some(format!("Fastest lap: {} {}", car.name, fmt_ms(lap)));
            }
            // Qualifying is over: this was the last lap for this car (flag, or its laps are driven).
            if matches!(self.mode, Mode::Training) && (self.flag || self.quali_laps.is_some_and(|n| car.laps.len() as u32 >= n)) {
                car.finished = true;
                msg = Some(format!("{} finished the session", car.name));
            }
            // Races against the clock and lap races: once the flag is out, the next crossing
            // is the last one. In a lap race the flag falls when the first car has all laps.
            let lap_race = matches!(self.mode, Mode::Race { .. });
            let flag_done = (self.mode.minutes().is_some() || lap_race) && self.flag;
            let laps_done = target.is_some_and(|t| car.lap_count() as u32 >= t);
            if flag_done || laps_done {
                {
                    car.finished = true;
                    self.finish_order.push(i);
                    let first_home = self.winner.is_none() && self.finish_order.len() == 1;
                    let laps = car.lap_count();
                    msg = Some(if laps_done && first_home {
                        format!("{} takes the chequered flag – 1st!", car.name)
                    } else {
                        format!("{} takes the chequered flag after {} laps", car.name, laps)
                    });
                    // Endurance: every missing pit stop costs a lap.
                    if let Mode::Endurance { stops, .. } = self.mode {
                        let missing = stops.saturating_sub(car.pit_stops);
                        if missing > 0 {
                            car.penalty_laps += missing;
                            msg = Some(format!(
                                "{} finishes but missed {missing} pit stop{} – minus {missing} lap{}",
                                car.name,
                                if missing == 1 { "" } else { "s" },
                                if missing == 1 { "" } else { "s" }
                            ));
                        }
                    }
                    // Stop & go penalties not served by the finish are added as time.
                    if !car.stop_go.is_empty() {
                        let secs: u32 = car.stop_go.iter().sum();
                        car.penalty_ms += secs * 1000;
                        car.stop_go_converted += car.stop_go.len() as u32;
                        car.stop_go.clear();
                        car.serving_since = None;
                    }
                    if self.winner.is_none() {
                        self.winner = Some(i);
                    }
                }
                // the winner is home: the flag is out for everyone else
                if lap_race && !self.flag {
                    self.flag = true;
                    if !self.all_finished() {
                        self.notes.push("The winner is home – everyone else finishes the lap they are on, then the race is over.".into());
                    }
                }
            }
            if let Mode::Knockout { every } = self.mode {
                if let Some(m) = self.knockout_check(i, every) {
                    msg = Some(m);
                }
            }
            if let Some(m) = self.pursuit_check(i, ts) {
                msg = Some(m);
            }
            if let Some(n) = refuelled {
                self.notes.push(n);
            }
            msg
        } else {
            // First crossing starts the clock for this car.
            car.crossings.push(ts);
            let msg = format!("{} started lap 1", car.name);
            Some(self.pursuit_check(i, ts).unwrap_or(msg))
        }
    }

    /// Pursuit race: how far car `k` has driven since the start (in laps) when it crossed the line
    /// for the last time. The car starting opposite crosses the line for the first time after half a lap.
    fn pursuit_done(&self, k: usize) -> Option<f32> {
        let n = self.cars[k].crossings.len();
        let start = if k == self.pursuit[1] { 0.5 } else { 0.0 };
        (n > 0).then(|| start + (n - 1) as f32)
    }

    /// Pursuit race: car `i` crossed the line at `ts`. Has one car caught the other?
    fn pursuit_check(&mut self, i: usize, ts: u32) -> Option<String> {
        let Mode::Pursuit { laps } = self.mode else { return None };
        let [a, b] = self.pursuit;
        if a == b || (i != a && i != b) || self.ended {
            return None;
        }
        let j = if i == a { b } else { a };
        let here = self.pursuit_done(i)?;
        // where the other car is now: its last crossing plus the part of a lap since then
        let other = match (self.pursuit_done(j), self.cars[j].crossings.last()) {
            (Some(done), Some(&last)) => {
                let lap = self.cars[j].last().or(self.cars[j].best).or(self.cars[i].last()).unwrap_or(10_000).max(MIN_LAP_MS);
                let since = ts.wrapping_sub(last);
                let part = if since > lap * 3 { 0.0 } else { (since as f32 / lap as f32).min(0.999) };
                done + part
            }
            // the car starting opposite has not reached the line yet: it is on its first half lap
            _ if j == b => {
                let first = *self.cars[a].crossings.first()?;
                let lap = self.cars[a].last().unwrap_or(10_000).max(MIN_LAP_MS);
                (ts.wrapping_sub(first) as f32 / lap as f32).min(0.499)
            }
            _ => return None,
        };
        let gap = if i == a { here - other } else { other - here };
        self.pursuit_gap = Some(gap);
        let name = |k: usize| self.cars[k].name.clone();
        let (winner, loser, msg) = if gap >= 0.5 {
            (a, b, format!("{} catches {} – {} wins the pursuit!", name(a), name(b), name(a)))
        } else if gap <= -0.5 {
            (b, a, format!("{} catches {} – {} wins the pursuit!", name(b), name(a), name(b)))
        } else if laps > 0 && self.cars[i].lap_count() as u32 >= laps {
            let (w, l) = if gap >= 0.0 { (a, b) } else { (b, a) };
            (w, l, format!("{} wins the pursuit – {:.2} laps gained after {} laps", name(w), gap.abs(), laps))
        } else {
            return None;
        };
        self.winner = Some(winner);
        self.finish_order = vec![winner, loser];
        self.cars[winner].finished = true;
        self.cars[loser].finished = true;
        self.ended = true;
        self.running = false;
        Some(msg)
    }

    /// Pursuit race: place of car `i` (the two pursuit cars first, the one ahead in front).
    fn pursuit_rank(&self, i: usize) -> usize {
        if let Some(p) = self.finish_order.iter().position(|&k| k == i) {
            return p;
        }
        let [a, b] = self.pursuit;
        let a_ahead = self.pursuit_gap.unwrap_or(0.0) >= 0.0;
        match i {
            _ if i == a => usize::from(!a_ahead),
            _ if i == b => usize::from(a_ahead),
            _ => 2 + i,
        }
    }

    fn recompute_best_overall(&mut self) {
        self.best_overall = (0..CARS)
            .filter(|&i| !self.cars[i].dsq)
            .filter_map(|i| self.cars[i].best.map(|b| (i, b)))
            .min_by_key(|&(_, b)| b);
    }

    /// Apply a penalty. Returns the deleted lap for "delete best lap" (needed to undo it).
    pub fn apply_penalty(&mut self, i: usize, kind: PenaltyKind, amount: u32) -> Option<usize> {
        let c = &mut self.cars[i];
        let mut deleted = None;
        match kind {
            PenaltyKind::Warning => c.warnings += 1,
            PenaltyKind::Time => c.penalty_ms += amount * 1000,
            PenaltyKind::Laps => c.penalty_laps += amount,
            PenaltyKind::DriveThrough => c.drive_through += 1,
            PenaltyKind::StopAndGo => {
                c.stop_go.push(amount.max(1));
                // Already standing in the box? Then the time starts now.
                if c.in_pit && c.serving_since.is_none() && c.stop_go.len() == 1 {
                    c.serving_since = Some(Instant::now());
                }
            }
            PenaltyKind::Disqualify => c.dsq = true,
            PenaltyKind::DeleteBestLap => {
                let best = c.laps.iter().enumerate().filter(|(k, _)| !c.deleted.contains(k)).min_by_key(|(_, &l)| l).map(|(k, _)| k);
                if let Some(k) = best {
                    c.deleted.push(k);
                    c.recompute_best();
                    deleted = Some(k);
                }
            }
        }
        self.recompute_best_overall();
        deleted
    }

    /// Take a penalty back.
    pub fn revert_penalty(&mut self, i: usize, kind: PenaltyKind, amount: u32, lap_idx: Option<usize>) {
        let c = &mut self.cars[i];
        match kind {
            PenaltyKind::Warning => c.warnings = c.warnings.saturating_sub(1),
            PenaltyKind::Time => c.penalty_ms = c.penalty_ms.saturating_sub(amount * 1000),
            PenaltyKind::Laps => c.penalty_laps = c.penalty_laps.saturating_sub(amount),
            PenaltyKind::DriveThrough => c.drive_through = c.drive_through.saturating_sub(1),
            PenaltyKind::StopAndGo => {
                // Take back the newest open one with this length (if it is still open).
                if let Some(pos) = c.stop_go.iter().rposition(|&s| s == amount.max(1)) {
                    c.stop_go.remove(pos);
                    if pos == 0 {
                        c.serving_since = None;
                    }
                }
            }
            PenaltyKind::Disqualify => {
                c.dsq = false;
                c.blocked = 0;
            }
            PenaltyKind::DeleteBestLap => {
                if let Some(k) = lap_idx {
                    c.deleted.retain(|&d| d != k);
                    c.recompute_best();
                }
            }
        }
        self.recompute_best_overall();
    }

    fn grid_pos(&self, i: usize) -> usize {
        self.grid.iter().position(|&g| g == i).unwrap_or(usize::MAX - CARS + i)
    }

    /// All cars still running have taken the flag (or the race is over for everyone).
    pub fn all_finished(&self) -> bool {
        // a disqualified car is not waited for
        let active: Vec<&Car> = self.cars.iter().filter(|c| c.active && !c.crossings.is_empty() && !c.dsq).collect();
        !active.is_empty() && active.iter().all(|c| c.finished)
    }

    /// Active cars ordered by position. Race: most counted laps, then lowest
    /// time including penalties. Training: fastest counted lap. DSQ last.
    pub fn standings(&self) -> Vec<usize> {
        // Only cars that have crossed the start/finish line at least once are "registered" and shown;
        // a championship starting grid is shown before the start.
        let mut v: Vec<usize> = (0..CARS)
            .filter(|&i| i != PACE_CAR && self.cars[i].active && (!self.cars[i].crossings.is_empty() || self.grid.contains(&i)))
            .collect();
        match self.mode {
            Mode::Training => v.sort_by_key(|&i| (self.cars[i].dsq, self.cars[i].best.unwrap_or(u32::MAX))),
            Mode::Pursuit { .. } => v.sort_by_key(|&i| (self.cars[i].dsq, self.pursuit_rank(i))),
            _ => v.sort_by(|&a, &b| {
                let ca = &self.cars[a];
                let cb = &self.cars[b];
                ca.dsq
                    .cmp(&cb.dsq)
                    // knockout: cars still in front; of those out, the later one ranks higher
                    .then(ca.out_at.is_some().cmp(&cb.out_at.is_some()))
                    .then(cb.out_at.cmp(&ca.out_at))
                    .then(cb.lap_count().cmp(&ca.lap_count()))
                    .then(ca.race_time().cmp(&cb.race_time()))
                    .then(cb.crossings.len().cmp(&ca.crossings.len()))
                    .then(self.grid_pos(a).cmp(&self.grid_pos(b)))
            }),
        }
        v
    }

    /// Gap of `i` to the car in front of the standings (`leader`).
    pub fn gap(&self, leader: usize, i: usize) -> String {
        let c = &self.cars[i];
        if c.dsq {
            return "DSQ".into();
        }
        if c.out_at.is_some() {
            return "OUT".into();
        }
        if leader == i {
            return "Leader".into();
        }
        let l = &self.cars[leader];
        if let Mode::Pursuit { .. } = self.mode {
            // how much of a lap the car behind has lost (caught at 0.50)
            return match self.pursuit_gap {
                Some(g) if self.pursuit.contains(&i) && self.pursuit.contains(&leader) => format!("+{:.2} lap", g.abs()),
                _ => "–".into(),
            };
        }
        if let Mode::Training = self.mode {
            return match (l.best, c.best) {
                (Some(a), Some(b)) => format!("+{}", fmt_gap(b.saturating_sub(a))),
                _ => "–".into(),
            };
        }
        let n = c.lap_count();
        if n == 0 {
            return "–".into();
        }
        if l.lap_count() > n {
            let behind = l.lap_count() - n;
            return format!("+{} lap{}", behind, if behind == 1 { "" } else { "s" });
        }
        match (c.time_at(n), l.time_at(n)) {
            (Some(a), Some(b)) => format!("+{}", fmt_gap(a.saturating_sub(b).min(u32::MAX as u64) as u32)),
            _ => "–".into(),
        }
    }
}

pub fn fmt_ms(ms: u32) -> String {
    let m = ms / 60_000;
    let s = (ms / 1000) % 60;
    let t = ms % 1000;
    if m > 0 {
        format!("{m}:{s:02}.{t:03}")
    } else {
        format!("{s}.{t:03}")
    }
}

pub fn fmt_gap(ms: u32) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn race_with_laps() -> Race {
        let mut r = Race::new();
        r.mode = Mode::Race { laps: 50 };
        // car 0 slightly faster than car 1
        for k in 0..6u32 {
            r.handle(&Frame::Timer { car: 0, timestamp: 1_000 + k * 6_000, sector: 1 });
            r.handle(&Frame::Timer { car: 1, timestamp: 1_500 + k * 6_000, sector: 1 });
        }
        r
    }

    #[test]
    fn time_penalty_changes_order_and_undo_restores_it() {
        let mut r = race_with_laps();
        assert_eq!(r.standings()[0], 0);
        r.apply_penalty(0, PenaltyKind::Time, 5);
        assert_eq!(r.standings()[0], 1);
        assert_eq!(r.gap(1, 0), "+4.500");
        r.revert_penalty(0, PenaltyKind::Time, 5, None);
        assert_eq!(r.standings()[0], 0);
    }

    #[test]
    fn lap_deduction_and_dsq() {
        let mut r = race_with_laps();
        r.apply_penalty(0, PenaltyKind::Laps, 1);
        assert_eq!(r.cars[0].lap_count(), 4);
        assert_eq!(r.standings()[0], 1);
        assert_eq!(r.gap(1, 0), "+1 lap");
        r.revert_penalty(0, PenaltyKind::Laps, 1, None);
        r.apply_penalty(0, PenaltyKind::Disqualify, 0);
        assert_eq!(r.standings(), vec![1, 0]);
        assert_eq!(r.gap(1, 0), "DSQ");
    }

    #[test]
    fn pursuit_ends_when_one_car_catches_the_other() {
        // car 0 starts at the line (6.0 s laps), car 1 opposite (6.5 s laps: first crossing after half a lap)
        let mut r = Race::new();
        r.mode = Mode::Pursuit { laps: 0 };
        r.pursuit = [0, 1];
        let mut caught_at = None;
        for (ts, car) in pursuit_events(1_000, 6_000, 4_250, 6_500) {
            let m = r.handle(&Frame::Timer { car, timestamp: ts, sector: 1 });
            if ts <= 25_000 {
                assert!(!r.ended);
            }
            if ts == 25_000 {
                let g = r.pursuit_gap.unwrap();
                assert!(g > 0.2 && g < 0.5, "car 0 gains but has not caught yet: {g}");
                assert_eq!(r.standings()[..2], [0, 1]);
                assert!(r.gap(0, 1).starts_with("+0."));
            }
            if r.ended {
                assert!(m.unwrap().contains("catches"));
                caught_at = Some(ts);
                break;
            }
        }
        // half a lap gained after about 39 s
        assert_eq!(caught_at, Some(43_000));
        assert_eq!(r.winner, Some(0));
        assert_eq!(r.finish_order, vec![0, 1]);
    }

    /// Crossings of two pursuit cars in time order: (timestamp, car).
    fn pursuit_events(a0: u32, a_lap: u32, b0: u32, b_lap: u32) -> Vec<(u32, usize)> {
        let mut v: Vec<(u32, usize)> = (0..20).map(|k| (a0 + k * a_lap, 0)).chain((0..20).map(|k| (b0 + k * b_lap, 1))).collect();
        v.sort();
        v
    }

    #[test]
    fn pursuit_lap_limit_decides() {
        // car 2 at the line (6.1 s laps), car 3 opposite and a little quicker (6.0 s)
        let mut r = Race::new();
        r.mode = Mode::Pursuit { laps: 3 };
        r.pursuit = [2, 3];
        for (ts, k) in pursuit_events(1_000, 6_100, 4_000, 6_000) {
            r.handle(&Frame::Timer { car: k + 2, timestamp: ts, sector: 1 });
            if r.ended {
                break;
            }
        }
        assert!(r.ended);
        assert_eq!(r.winner, Some(3));
    }

    #[test]
    fn qualifying_over_laps_ends_each_car_after_its_laps() {
        let mut r = Race::new();
        r.quali_laps = Some(2);
        for k in 0..4u32 {
            r.handle(&Frame::Timer { car: 0, timestamp: 1_000 + k * 6_000, sector: 1 });
        }
        assert_eq!(r.cars[0].laps.len(), 2);
        assert!(r.cars[0].finished && r.all_finished());
    }

    #[test]
    fn a_stopped_track_does_not_count_as_time() {
        let status = |start: u8| Frame::Status(Status { fuel: [15; 8], start, ..Default::default() });
        let lap = |ts: u32| Frame::Timer { car: 0, timestamp: ts, sector: 1 };
        // once with a track clock that keeps running during the stop, once with one that freezes
        for frozen in [false, true] {
            let mut r = Race::new();
            r.mode = Mode::Timed { mins: 5 };
            let t0 = Instant::now();
            let at = |ms: u64| t0 + Duration::from_millis(ms);
            r.handle_at(&lap(1_000), at(1_000));
            r.handle_at(&lap(7_000), at(7_000));
            // stopped 2 s into the lap, for 20 s (countdown included)
            r.handle_at(&status(1), at(9_000));
            for k in 1..=20u64 {
                r.hold_clocks(at(9_000 + k * 1_000));
            }
            assert_eq!(r.time_left(at(29_000)).unwrap().as_secs(), 300 - 8, "race clock paused");
            r.handle_at(&status(4), at(25_000));
            r.handle_at(&status(0), at(29_000));
            r.hold_clocks(at(29_000));
            // 4 s more driving
            let raw = if frozen { 13_000 } else { 33_000 };
            r.handle_at(&lap(raw), at(33_000));
            assert_eq!(r.cars[0].last(), Some(6_000), "frozen track clock: {frozen}");
            // the next lap is a normal one again
            r.handle_at(&lap(raw + 6_500), at(39_500));
            assert_eq!(r.cars[0].last(), Some(6_500));
            assert_eq!(r.time_left(at(39_500)).unwrap().as_millis(), 300_000 - 18_500);
        }
    }

    #[test]
    fn after_a_reconnect_the_gap_is_not_a_lap() {
        let mut r = Race::new();
        let lap = |ts: u32| Frame::Timer { car: 0, timestamp: ts, sector: 1 };
        r.handle(&lap(1_000));
        r.handle(&lap(7_000));
        assert_eq!(r.cars[0].laps, vec![6_000]);
        r.reconnected();
        // 40 s later: only the timing starts again
        assert!(r.handle(&lap(47_000)).unwrap().contains("reconnect"));
        assert_eq!(r.cars[0].laps, vec![6_000]);
        r.handle(&lap(53_500));
        assert_eq!(r.cars[0].laps, vec![6_000, 6_500]);
    }

    #[test]
    fn lap_race_ends_one_lap_after_the_winner() {
        let mut r = Race::new();
        r.mode = Mode::Race { laps: 3 };
        let lap = |car: usize, ts: u32| Frame::Timer { car, timestamp: ts, sector: 1 };
        // car 0: 6 s laps, car 1: 7 s, car 2: 10 s (will be lapped), car 3 is disqualified
        for car in 0..4 {
            r.handle(&lap(car, 1_000 + car as u32 * 100));
        }
        r.apply_penalty(3, PenaltyKind::Disqualify, 0);
        for (car, ts) in [(0, 7_000), (1, 8_100), (2, 11_200), (0, 13_000), (1, 15_100)] {
            r.handle(&lap(car, ts));
        }
        assert!(!r.flag);
        assert!(r.handle(&lap(0, 19_000)).unwrap().contains("1st"));
        assert!(r.flag && !r.is_over(), "the others still finish their lap");
        // car 2 is a lap behind: its next crossing ends its race after 2 laps
        assert!(r.handle(&lap(2, 21_200)).unwrap().contains("after 2 laps"));
        assert!(!r.is_over());
        r.handle(&lap(1, 22_100));
        assert!(r.is_over(), "all running cars are home");
        assert_eq!(r.standings()[..3], [0, 1, 2]);
        // nothing counts afterwards
        r.handle(&lap(2, 31_200));
        assert_eq!(r.cars[2].lap_count(), 2);
    }

    #[test]
    fn disqualified_car_counts_no_more_laps() {
        let mut r = race_with_laps();
        assert_eq!(r.cars[0].lap_count(), 5);
        r.apply_penalty(0, PenaltyKind::Disqualify, 0);
        let m = r.handle(&Frame::Timer { car: 0, timestamp: 37_000, sector: 1 });
        assert!(m.unwrap().contains("disqualified"));
        assert!(r.handle(&Frame::Timer { car: 0, timestamp: 43_000, sector: 1 }).is_none());
        assert_eq!(r.cars[0].lap_count(), 5);
        // undone: laps count again, timed from the last crossing
        r.revert_penalty(0, PenaltyKind::Disqualify, 0, None);
        r.handle(&Frame::Timer { car: 0, timestamp: 49_100, sector: 1 });
        assert_eq!(r.cars[0].lap_count(), 6);
        assert_eq!(r.cars[0].last(), Some(6_100));
    }

    #[test]
    fn empty_tank_counts_no_laps_until_refuelled() {
        let mut r = Race::new();
        let status = |fuel: u8, mode: u8| {
            let mut f = [15u8; 8];
            f[0] = fuel;
            Frame::Status(Status { fuel: f, mode, ..Default::default() })
        };
        r.handle(&status(15, crate::protocol::MODE_FUEL));
        r.handle(&Frame::Timer { car: 0, timestamp: 1_000, sector: 1 });
        r.handle(&Frame::Timer { car: 0, timestamp: 7_000, sector: 1 });
        assert_eq!(r.cars[0].lap_count(), 1);
        r.handle(&status(0, crate::protocol::MODE_FUEL));
        let m = r.handle(&Frame::Timer { car: 0, timestamp: 15_000, sector: 1 });
        assert!(m.unwrap().contains("tank empty"));
        assert_eq!(r.cars[0].lap_count(), 1);
        // refuelled in the pits: the next lap counts from the last crossing
        r.handle(&status(9, crate::protocol::MODE_FUEL));
        r.handle(&Frame::Timer { car: 0, timestamp: 21_500, sector: 1 });
        assert_eq!(r.cars[0].lap_count(), 2);
        assert_eq!(r.cars[0].last(), Some(6_500));
        assert!(r.tick(Instant::now()).iter().any(|n| n.contains("refuelled")));
        // without the fuel mode of the Control Unit an empty value is ignored
        r.handle(&status(0, 0));
        r.handle(&Frame::Timer { car: 0, timestamp: 28_000, sector: 1 });
        assert_eq!(r.cars[0].lap_count(), 3);
    }

    #[test]
    fn delete_best_lap() {
        let mut r = Race::new();
        for (k, t) in [0u32, 6_000, 11_500, 17_800].iter().enumerate() {
            let _ = k;
            r.handle(&Frame::Timer { car: 0, timestamp: 1_000 + t, sector: 1 });
        }
        assert_eq!(r.cars[0].best, Some(5_500));
        let idx = r.apply_penalty(0, PenaltyKind::DeleteBestLap, 0);
        assert_eq!(r.cars[0].best, Some(6_000));
        r.revert_penalty(0, PenaltyKind::DeleteBestLap, 0, idx);
        assert_eq!(r.cars[0].best, Some(5_500));
    }

    fn pit(car: usize, on: bool) -> Frame {
        let mut pit = [false; 8];
        pit[car] = on;
        Frame::Status(Status { pit, ..Default::default() })
    }

    fn lap(r: &mut Race, car: usize, ts: u32, at: Instant) -> Option<String> {
        r.handle_at(&Frame::Timer { car, timestamp: ts, sector: 1 }, at)
    }

    #[test]
    fn the_pace_car_is_never_ranked() {
        let mut r = race_with_laps();
        let t0 = Instant::now();
        assert!(!r.pace_car_out(t0));
        for k in 0..4u32 {
            r.handle_at(&Frame::Timer { car: PACE_CAR, timestamp: 2_000 + k * 3_000, sector: 1 }, t0);
        }
        assert!(r.pace_car_out(t0 + Duration::from_secs(5)), "the pace car is out");
        assert!(!r.pace_car_out(t0 + Duration::from_secs(60)), "and back in after a while");
        assert!(!r.standings().contains(&PACE_CAR));
        assert!(r.cars[PACE_CAR].laps.is_empty(), "no lap times for the pace car");
        assert_ne!(r.best_overall.map(|(c, _)| c), Some(PACE_CAR), "its fast laps don't count");
    }

    #[test]
    fn a_new_car_on_a_controller_starts_from_zero() {
        let mut r = race_with_laps();
        assert_eq!(r.best_overall.map(|(c, _)| c), Some(0), "car 0 has the fastest lap");
        r.cars[0].penalty_ms = 5000;
        r.reset_car(0);
        let c = &r.cars[0];
        assert!(c.laps.is_empty() && c.crossings.is_empty() && c.best.is_none() && c.penalty_ms == 0);
        assert_eq!(r.standings(), vec![1], "only the other car is shown until car 0 crosses again");
        assert_eq!(r.best_overall.map(|(c, _)| c), Some(1), "the fastest lap is now car 1's");
        r.handle(&Frame::Timer { car: 0, timestamp: 90_000, sector: 1 });
        assert_eq!(r.standings().len(), 2);
    }

    #[test]
    fn only_cars_that_crossed_the_line_are_shown() {
        let mut r = Race::new();
        r.mode = Mode::Race { laps: 10 };
        // six drivers assigned to controllers, but only two drive
        for c in r.cars.iter_mut().take(6) {
            c.active = true;
        }
        assert!(r.standings().is_empty(), "nobody has crossed the line yet");
        r.handle(&Frame::Timer { car: 3, timestamp: 1_000, sector: 1 });
        r.handle(&Frame::Timer { car: 0, timestamp: 1_400, sector: 1 });
        let s = r.standings();
        assert_eq!(s.len(), 2);
        assert!(s.contains(&0) && s.contains(&3));
        // a championship grid is shown before the start
        let mut g = Race::new();
        g.mode = Mode::Race { laps: 10 };
        g.cars[1].active = true;
        g.cars[2].active = true;
        g.grid = vec![2, 1];
        assert_eq!(g.standings(), vec![2, 1]);
    }

    #[test]
    fn timed_race_ends_with_the_lap_after_time_is_up() {
        let mut r = Race::new();
        r.mode = Mode::Timed { mins: 1 };
        let t0 = Instant::now();
        lap(&mut r, 0, 1_000, t0);
        lap(&mut r, 1, 1_500, t0);
        lap(&mut r, 0, 30_000, t0 + Duration::from_secs(29));
        assert!(r.tick(t0 + Duration::from_secs(30)).is_empty(), "still time left");
        assert!(r.time_left(t0 + Duration::from_secs(30)).unwrap().as_secs() == 30);
        let m = r.tick(t0 + Duration::from_secs(61));
        assert!(m.iter().any(|x| x.contains("Time is up")) && r.flag);
        // each car's next crossing is its last
        lap(&mut r, 0, 62_000, t0 + Duration::from_secs(62));
        assert!(r.cars[0].finished && !r.is_over());
        lap(&mut r, 1, 63_000, t0 + Duration::from_secs(63));
        assert!(r.is_over());
        assert_eq!(r.standings()[0], 0, "car 0 drove more laps");
    }

    #[test]
    fn endurance_missing_pit_stop_costs_a_lap() {
        let mut r = Race::new();
        r.mode = Mode::Endurance { mins: 1, stops: 1 };
        let t0 = Instant::now();
        for k in 0..4u32 {
            lap(&mut r, 0, 1_000 + k * 6_000, t0);
            lap(&mut r, 1, 1_500 + k * 6_000, t0);
        }
        // car 1 makes its stop, car 0 does not
        r.handle_at(&pit(1, true), t0);
        r.handle_at(&pit(1, false), t0);
        r.tick(t0 + Duration::from_secs(61));
        lap(&mut r, 0, 30_000, t0);
        lap(&mut r, 1, 30_500, t0);
        assert_eq!(r.cars[0].penalty_laps, 1);
        assert_eq!(r.cars[1].penalty_laps, 0);
        assert_eq!(r.standings()[0], 1, "the car that made its stop wins");
    }

    #[test]
    fn knockout_drops_the_last_car_until_one_is_left() {
        let mut r = Race::new();
        r.mode = Mode::Knockout { every: 2 };
        let t0 = Instant::now();
        // car 0 fastest, car 2 slowest
        let mut msgs = Vec::new();
        for k in 0..8u32 {
            for c in 0..3usize {
                if let Some(m) = lap(&mut r, c, 1_000 + k * 6_000 + c as u32 * 700, t0) {
                    msgs.push(m);
                }
            }
        }
        assert!(msgs.iter().any(|m| m.contains("Car 3") || m.contains("Driver 3")), "{msgs:?}");
        assert_eq!(r.cars[2].out_at, Some(0));
        assert_eq!(r.cars[1].out_at, Some(1));
        assert!(r.is_over());
        assert_eq!(r.final_winner(), Some(0));
        assert_eq!(r.standings(), vec![0, 1, 2]);
        assert_eq!(r.gap(0, 2), "OUT");
    }

    #[test]
    fn stop_and_go_must_wait_in_the_box() {
        let mut r = race_with_laps();
        r.tyres.change_in_pits = false; // only the penalty here
        r.apply_penalty(0, PenaltyKind::StopAndGo, 5);
        let t0 = Instant::now();
        // enters the box, leaves after 2 s: not served
        r.handle_at(&pit(0, true), t0);
        assert_eq!(r.cars[0].stop_go_left(t0 + Duration::from_secs(2)), Some(3.0));
        let msg = r.handle_at(&pit(0, false), t0 + Duration::from_secs(2)).unwrap();
        assert!(msg.contains("too early"));
        assert_eq!(r.cars[0].stop_go, vec![5]);
        // comes back and waits the full 5 s
        let t1 = t0 + Duration::from_secs(20);
        r.handle_at(&pit(0, true), t1);
        assert!(r.tick(t1 + Duration::from_secs(4)).is_empty());
        let done = r.tick(t1 + Duration::from_secs(5));
        assert!(done[0].contains("GO"));
        assert!(r.cars[0].stop_go.is_empty());
        assert_eq!(r.cars[0].stop_go_served, 1);
    }

    #[test]
    fn unserved_stop_and_go_becomes_time_at_the_finish() {
        let mut r = Race::new();
        r.mode = Mode::Race { laps: 2 };
        r.handle(&Frame::Timer { car: 0, timestamp: 1_000, sector: 1 });
        r.apply_penalty(0, PenaltyKind::StopAndGo, 10);
        r.handle(&Frame::Timer { car: 0, timestamp: 7_000, sector: 1 });
        r.handle(&Frame::Timer { car: 0, timestamp: 13_000, sector: 1 });
        assert!(r.cars[0].finished);
        assert_eq!(r.cars[0].penalty_ms, 10_000);
        assert_eq!(r.cars[0].stop_go_converted, 1);
    }

    #[test]
    fn every_car_drives_the_full_distance_and_the_finish_order_is_counted() {
        let mut r = Race::new();
        r.mode = Mode::Race { laps: 2 };
        let mut c = Race::new();
        c.mode = Mode::Race { laps: 2 };
        // car 0 fast, car 1 slow, car 2 in between
        for (car, t) in [(0, 0), (1, 300), (2, 600), (0, 6_000), (2, 7_000), (1, 8_000), (0, 12_000)] {
            r.handle(&Frame::Timer { car, timestamp: 1_000 + t, sector: 1 });
        }
        assert_eq!(r.winner, Some(0));
        assert!(!r.is_over(), "the race goes on after the winner");
        // car 1 has only 1 lap: its next crossing is NOT its finish
        r.handle(&Frame::Timer { car: 1, timestamp: 15_000, sector: 1 });
        assert!(r.cars[1].finished, "car 1 completes its 2nd lap");
        assert_eq!(r.finish_order, vec![0, 1]);
        assert!(!r.is_over(), "car 2 is still racing");
        r.handle(&Frame::Timer { car: 2, timestamp: 16_000, sector: 1 });
        assert_eq!(r.finish_order, vec![0, 1, 2]);
        assert!(r.is_over());
        assert_eq!(r.standings(), vec![0, 1, 2]);

        // ending by hand: later crossings no longer count
        for (car, t) in [(0, 0), (1, 300), (0, 6_000)] {
            c.handle(&Frame::Timer { car, timestamp: 1_000 + t, sector: 1 });
        }
        c.end_race();
        assert!(c.is_over());
        c.handle(&Frame::Timer { car: 1, timestamp: 9_000, sector: 1 });
        assert_eq!(c.cars[1].laps.len(), 0);
        assert_eq!(c.standings()[0], 0);

        let mut q = Race::new();
        q.handle(&Frame::Timer { car: 0, timestamp: 1_000, sector: 1 });
        q.handle(&Frame::Timer { car: 0, timestamp: 7_000, sector: 1 });
        q.flag = true;
        q.handle(&Frame::Timer { car: 0, timestamp: 13_000, sector: 1 });
        assert!(q.cars[0].finished);
        assert_eq!(q.cars[0].laps.len(), 2, "the lap running at the flag still counts");
    }

    #[test]
    fn grid_orders_cars_before_the_start() {
        let mut r = Race::new();
        r.mode = Mode::Race { laps: 5 };
        for c in &mut r.cars[0..3] {
            c.active = true;
        }
        r.grid = vec![2, 0, 1];
        assert_eq!(r.standings(), vec![2, 0, 1]);
    }

    #[test]
    fn tyres_wear_each_lap_by_the_chosen_speed() {
        let mut r = Race::new();
        r.tyres.wear = 2.0; // 8 % per lap
        for k in 0..4u32 {
            r.handle(&Frame::Timer { car: 0, timestamp: 1_000 + k * 6_000, sector: 1 });
        }
        assert_eq!(r.cars[0].tyre_laps, 3);
        assert!((r.cars[0].tyre - 76.0).abs() < 0.01);
        r.tyres.wear = 0.0;
        r.handle(&Frame::Timer { car: 0, timestamp: 30_000, sector: 1 });
        assert!((r.cars[0].tyre - 76.0).abs() < 0.01, "wear speed 0 = no wear");
        assert_eq!(r.tyres.speed_drop(76.0, 15), 0);
        assert_eq!(r.tyres.speed_drop(50.0, 15), 0);
        // half power on a worn out set (default), in between on the way there
        assert_eq!(r.tyres.speed_drop(25.0, 15), 4);
        assert_eq!(r.tyres.speed_drop(0.0, 15), 7);
        r.tyres.worn_power = 20;
        assert_eq!(r.tyres.speed_drop(0.0, 15), 12);
        assert_eq!(r.tyres.speed_drop(0.0, 2), 1, "never stands still");
        r.tyres.slow_car = false;
        assert_eq!(r.tyres.speed_drop(0.0, 15), 0);
    }

    #[test]
    fn tyres_are_changed_only_after_waiting_in_the_pits() {
        let mut r = race_with_laps();
        r.cars[0].tyre = 30.0;
        r.tyres.change_secs = 3;
        let t0 = Instant::now();
        r.handle_at(&pit(0, true), t0);
        assert!(r.tick(t0 + Duration::from_secs(1)).is_empty());
        // leaves too early: old tyres
        let msg = r.handle_at(&pit(0, false), t0 + Duration::from_secs(1)).unwrap();
        assert!(msg.contains("old tyres"));
        assert_eq!(r.cars[0].tyre, 30.0);
        // waits long enough
        let t1 = t0 + Duration::from_secs(10);
        r.handle_at(&pit(0, true), t1);
        let done = r.tick(t1 + Duration::from_secs(3));
        assert!(done.iter().any(|m| m.contains("new slicks")), "{done:?}");
        assert_eq!(r.cars[0].tyre, 100.0);
        assert_eq!(r.cars[0].tyre_changes, 1);
        // by hand
        r.cars[1].tyre = 5.0;
        r.change_tyres(1);
        assert_eq!(r.cars[1].tyre, 100.0);
    }

    #[test]
    fn rain_tyres_are_fitted_in_the_pits_when_it_rains() {
        let mut r = race_with_laps();
        r.tyres.enabled = false; // even without wear, the weather needs a change
        r.tyres.change_secs = 2;
        r.pit_kind = TyreKind::Rain;
        let t0 = Instant::now();
        r.handle_at(&pit(0, true), t0);
        let done = r.tick(t0 + Duration::from_secs(2));
        assert!(done.iter().any(|m| m.contains("rain tyres")), "{done:?}");
        assert_eq!(r.cars[0].tyre_kind, TyreKind::Rain);
        // already on rain tyres: no change at the next stop
        r.handle_at(&pit(0, false), t0 + Duration::from_secs(3));
        r.handle_at(&pit(0, true), t0 + Duration::from_secs(9));
        assert!(r.cars[0].tyre_since.is_none());
    }

    #[test]
    fn drive_through_served_in_pit() {
        let mut r = race_with_laps();
        r.apply_penalty(1, PenaltyKind::DriveThrough, 0);
        let mut pit = [false; 8];
        pit[1] = true;
        let msg = r.handle(&Frame::Status(Status { pit, ..Default::default() }));
        assert_eq!(r.cars[1].drive_through, 0);
        assert!(msg.unwrap().contains("served"));
    }
}

// ---------------------------------------------------------------- demo

/// A small simulation that produces the same events as a real track.
pub struct Demo {
    clock_ms: u32,
    next: [u32; CARS],
    base: [u32; CARS],
    seed: u64,
    cars: usize,
    fuel: [u32; CARS],
    pit_until: [u32; CARS],
    /// Tuning per car: speed, brake, fuel tank (0..=15).
    tune: [(u8, u8, u8); CARS],
    /// Cars that must come into the pits on their next lap (drive-through).
    pit_request: [bool; CARS],
    /// Cars that must stop and wait this many seconds on their next lap (stop & go).
    stop_request: [u32; CARS],
    /// Fuel use in percent of normal (100 = normal, 200 = twice as fast).
    pub fuel_rate: u32,
}

impl Demo {
    pub fn new(cars: usize) -> Demo {
        let base = [6_420, 6_610, 6_880, 7_150, 7_400, 7_700, 8_000, 9_000];
        let mut next = [0; CARS];
        for (i, n) in next.iter_mut().enumerate() {
            *n = 1_200 + i as u32 * 380;
        }
        Demo {
            clock_ms: 0,
            next,
            base,
            seed: 0x9E37_79B9_7F4A_7C15,
            cars,
            fuel: [1500; CARS],
            pit_until: [0; CARS],
            tune: [(15, 15, 15); CARS],
            pit_request: [false; CARS],
            stop_request: [0; CARS],
            fuel_rate: 100,
        }
    }

    /// The simulated "track" receives tuning just like a real Control Unit.
    pub fn set_tune(&mut self, car: usize, speed: u8, brake: u8, fuel: u8) {
        if car < CARS {
            self.tune[car] = (speed, brake, fuel);
        }
    }

    /// A simulated driver obeys a drive-through on the next lap.
    pub fn request_pit(&mut self, car: usize) {
        if car < CARS {
            self.pit_request[car] = true;
        }
    }

    /// A simulated driver serves a stop & go of `secs` seconds on the next lap.
    pub fn request_stop(&mut self, car: usize, secs: u32) {
        if car < CARS {
            self.stop_request[car] = secs.max(1);
        }
    }

    fn rand(&mut self) -> u32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 32) as u32
    }

    /// Advance the simulated clock and return the events that happened.
    pub fn step(&mut self, dt_ms: u32) -> Vec<Frame> {
        let mut out = Vec::new();
        let end = self.clock_ms + dt_ms;
        loop {
            // Next crossing among all cars within this step.
            let (i, t) = match (0..self.cars).map(|i| (i, self.next[i])).min_by_key(|&(_, t)| t) {
                Some(x) => x,
                None => break,
            };
            if t > end {
                break;
            }
            self.clock_ms = t;
            out.push(Frame::Timer { car: i, timestamp: t, sector: 1 });
            let r = self.rand();
            let (speed, brake, tank) = self.tune[i];
            // Less engine power: slower laps. Weaker brakes: more slides. Smaller tank: earlier stops.
            let mut lap = self.base[i] + self.base[i] * (15 - speed.min(15)) as u32 * 35 / 1000 + r % 520;
            let slide_every = 23 - (15 - brake.min(15)) as u32;
            if r % slide_every == 0 {
                lap += 1_800 + r % 1_500; // slid off the track
            }
            self.fuel[i] = self.fuel[i].saturating_sub((70 + r % 30) * self.fuel_rate.clamp(10, 500) / 100);
            if self.fuel[i] < 250 {
                lap += 3_500; // pit stop
                self.fuel[i] = 1500 * (tank.min(15) as u32 + 5) / 20;
                self.pit_until[i] = t + 3_000;
            } else if self.stop_request[i] > 0 {
                let secs = self.stop_request[i];
                self.stop_request[i] = 0;
                lap += secs * 1000 + 2_500; // waits in the box, a bit longer to be safe
                self.pit_until[i] = t + secs * 1000 + 1_500;
            } else if self.pit_request[i] {
                self.pit_request[i] = false;
                lap += 2_000; // drive-through
                self.pit_until[i] = t + 1_500;
            }
            self.next[i] = t + lap;
        }
        self.clock_ms = end;
        let mut fuel = [0u8; 8];
        let mut pit = [false; 8];
        for i in 0..CARS {
            fuel[i] = if i < self.cars { (self.fuel[i] / 100).min(15) as u8 } else { 0 };
            pit[i] = i < self.cars && self.pit_until[i] > self.clock_ms;
        }
        out.push(Frame::Status(Status { fuel, start: 0, mode: 0x5, pit, display: 8 }));
        out
    }
}
