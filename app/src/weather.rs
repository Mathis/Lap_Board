//! Dynamic weather: rain can start at random. In the rain cars are slower on
//! slicks; rain tyres give back some speed (but not all of it).

use std::time::{Duration, Instant};

/// Which tyres a car has on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TyreKind {
    #[default]
    Slick,
    Rain,
}

impl TyreKind {
    pub fn name(self) -> &'static str {
        match self {
            TyreKind::Slick => "slicks",
            TyreKind::Rain => "rain tyres",
        }
    }
}

/// How the weather behaves (the sliders on the Session page).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherSettings {
    /// Rain can start by itself.
    pub enabled: bool,
    /// How often it rains, 0..=100 %.
    pub chance: u32,
    /// How long a shower lasts, about (minutes).
    pub rain_min: u32,
    /// Speed in the rain on slicks (percent of full speed).
    pub slick_wet: u32,
    /// Speed in the rain on rain tyres.
    pub rain_wet: u32,
    /// Speed on a dry track on rain tyres.
    pub rain_dry: u32,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        WeatherSettings { enabled: false, chance: 40, rain_min: 4, slick_wet: 60, rain_wet: 80, rain_dry: 90 }
    }
}

/// Seconds between two rolls of the dice while it is dry.
const ROLL_SECS: u64 = 20;
/// Warning before the rain starts.
pub const WARN_SECS: u64 = 20;

impl WeatherSettings {
    /// Chance per roll that rain is on its way.
    fn per_roll(&self) -> f32 {
        self.chance.min(100) as f32 / 100.0 * 0.08
    }

    /// About how many minutes it stays dry between showers (None = never rains).
    pub fn dry_minutes(&self) -> Option<u32> {
        let p = self.per_roll();
        (p > 0.0).then(|| ((ROLL_SECS as f32 / p + WARN_SECS as f32) / 60.0).round().max(1.0) as u32)
    }

    /// Speed in percent for a car on `kind` tyres.
    pub fn speed_pct(&self, raining: bool, kind: TyreKind) -> u32 {
        match (raining, kind) {
            (false, TyreKind::Slick) => 100,
            (false, TyreKind::Rain) => self.rain_dry,
            (true, TyreKind::Slick) => self.slick_wet,
            (true, TyreKind::Rain) => self.rain_wet,
        }
        .clamp(10, 100)
    }

    /// Engine power steps taken away from a car tuned to `speed` (0..=15).
    pub fn power_drop(&self, speed: u8, raining: bool, kind: TyreKind) -> u8 {
        let pct = self.speed_pct(raining, kind) as f32 / 100.0;
        let keep = (speed as f32 * pct).round() as u8;
        speed.saturating_sub(keep)
    }

    fn file() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(std::path::PathBuf::from(base).join("LapBoard").join("weather.txt"))
    }

    pub fn load() -> WeatherSettings {
        let mut w = WeatherSettings::default();
        let Some(text) = Self::file().and_then(|p| std::fs::read_to_string(p).ok()) else {
            return w;
        };
        let pct = |v: &str, d: u32| v.parse::<u32>().unwrap_or(d).clamp(10, 100);
        for line in text.lines() {
            match line.split_once('\t') {
                Some(("enabled", v)) => w.enabled = v == "1",
                Some(("chance", v)) => w.chance = v.parse::<u32>().unwrap_or(40).min(100),
                Some(("rain_min", v)) => w.rain_min = v.parse::<u32>().unwrap_or(4).clamp(1, 20),
                Some(("slick_wet", v)) => w.slick_wet = pct(v, 60),
                Some(("rain_wet", v)) => w.rain_wet = pct(v, 80),
                Some(("rain_dry", v)) => w.rain_dry = pct(v, 90),
                _ => {}
            }
        }
        w
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = format!(
            "enabled\t{}\nchance\t{}\nrain_min\t{}\nslick_wet\t{}\nrain_wet\t{}\nrain_dry\t{}\n",
            if self.enabled { 1 } else { 0 },
            self.chance,
            self.rain_min,
            self.slick_wet,
            self.rain_wet,
            self.rain_dry
        );
        let _ = std::fs::write(path, text);
    }
}

/// The weather right now.
#[derive(Clone, Debug)]
pub struct Weather {
    pub raining: bool,
    /// Rain is on its way and starts at this moment.
    pub coming_at: Option<Instant>,
    /// The shower ends at this moment (None = until stopped by hand).
    pub until: Option<Instant>,
    next_roll: Instant,
    seed: u64,
}

impl Weather {
    pub fn new(now: Instant) -> Weather {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        Weather { raining: false, coming_at: None, until: None, next_roll: now + Duration::from_secs(ROLL_SECS), seed }
    }

    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Let it rain now. With dynamic weather the shower ends by itself.
    pub fn start_rain(&mut self, set: &WeatherSettings, now: Instant) -> String {
        self.raining = true;
        self.coming_at = None;
        self.until = set.enabled.then(|| {
            let mins = set.rain_min.max(1) as f32 * (0.6 + 0.8 * self.rand());
            now + Duration::from_secs_f32(mins * 60.0)
        });
        "☔ It's raining! Cars are slower – box for rain tyres.".into()
    }

    /// Dry track again.
    pub fn stop_rain(&mut self, now: Instant) -> String {
        self.raining = false;
        self.coming_at = None;
        self.until = None;
        self.next_roll = now + Duration::from_secs(ROLL_SECS * 3);
        "☀ The rain stopped – the track is dry again. Box for slicks.".into()
    }

    /// Seconds until the rain starts, if it is on its way.
    pub fn coming_in(&self, now: Instant) -> Option<u64> {
        self.coming_at.map(|t| t.saturating_duration_since(now).as_secs() + 1)
    }

    /// Seconds of rain left (dynamic weather only).
    pub fn rain_left(&self, now: Instant) -> Option<u64> {
        self.until.filter(|_| self.raining).map(|t| t.saturating_duration_since(now).as_secs())
    }

    /// Move the weather on. Returns a message for the ticker when something changes.
    pub fn tick(&mut self, set: &WeatherSettings, now: Instant) -> Option<String> {
        if !set.enabled {
            self.coming_at = None;
            return None;
        }
        if self.raining {
            if self.until.is_none() {
                // Rain started by hand before dynamic weather was on: let it end by itself too.
                let mins = set.rain_min.max(1) as f32 * (0.6 + 0.8 * self.rand());
                self.until = Some(now + Duration::from_secs_f32(mins * 60.0));
            }
            if self.until.is_some_and(|t| now >= t) {
                return Some(self.stop_rain(now));
            }
            return None;
        }
        if let Some(t) = self.coming_at {
            if now >= t {
                return Some(self.start_rain(set, now));
            }
            return None;
        }
        if now >= self.next_roll {
            self.next_roll = now + Duration::from_secs(ROLL_SECS);
            if self.rand() < set.per_roll() {
                self.coming_at = Some(now + Duration::from_secs(WARN_SECS));
                return Some(format!("☔ Rain is coming in {WARN_SECS} s!"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_tyres_give_back_some_speed() {
        let w = WeatherSettings::default();
        // Full engine power 15: dry slicks lose nothing.
        assert_eq!(w.power_drop(15, false, TyreKind::Slick), 0);
        // In the rain on slicks (60 %): 15 → 9.
        assert_eq!(w.power_drop(15, true, TyreKind::Slick), 6);
        // In the rain on rain tyres (80 %): 15 → 12.
        assert_eq!(w.power_drop(15, true, TyreKind::Rain), 3);
        assert!(w.speed_pct(true, TyreKind::Rain) > w.speed_pct(true, TyreKind::Slick));
    }

    #[test]
    fn rain_starts_after_warning_and_stops() {
        let set = WeatherSettings { enabled: true, chance: 100, rain_min: 1, ..Default::default() };
        let t0 = Instant::now();
        let mut w = Weather::new(t0);
        w.seed = 7;
        // Roll often enough that rain must be announced.
        let mut t = t0;
        let mut announced = false;
        for _ in 0..400 {
            t += Duration::from_secs(ROLL_SECS);
            if w.tick(&set, t).is_some() {
                announced = true;
                break;
            }
        }
        assert!(announced && w.coming_at.is_some() && !w.raining);
        let msg = w.tick(&set, t + Duration::from_secs(WARN_SECS)).unwrap();
        assert!(w.raining, "{msg}");
        let msg = w.tick(&set, t + Duration::from_secs(WARN_SECS + 200)).unwrap();
        assert!(!w.raining, "{msg}");
    }
}
