//! Tracks: the person's different track layouts (name, length, details) and
//! which one is driven today. Saved as JSON next to the other settings.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How demanding a layout is.
pub const DIFFICULTY: [&str; 4] = ["Easy", "Medium", "Hard", "Very hard"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: u64,
    pub name: String,
    /// Length of one lap in metres (the lane the cars drive on).
    pub length_m: f32,
    /// Number of lanes.
    #[serde(default = "two")]
    pub lanes: u8,
    #[serde(default)]
    pub curves: u32,
    #[serde(default)]
    pub lane_changes: u32,
    #[serde(default)]
    pub pit_lane: bool,
    #[serde(default)]
    pub bridge: bool,
    /// 0 = easy … 3 = very hard.
    #[serde(default)]
    pub difficulty: u8,
    /// Where it is set up, e.g. "Basement" or "Living room".
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub photo: Option<String>,
    /// Colour of the track's marker.
    #[serde(default = "teal")]
    pub color: [u8; 3],
}

fn two() -> u8 {
    2
}

fn teal() -> [u8; 3] {
    [40, 200, 200]
}

impl Track {
    pub fn new(id: u64, name: &str) -> Track {
        Track {
            id,
            name: name.to_string(),
            length_m: 8.0,
            lanes: 2,
            curves: 0,
            lane_changes: 0,
            pit_lane: false,
            bridge: false,
            difficulty: 1,
            place: String::new(),
            notes: String::new(),
            photo: None,
            color: teal(),
        }
    }

    /// Average speed in km/h for a lap of `ms` milliseconds (real, not scale).
    pub fn kmh(&self, ms: u32) -> Option<f32> {
        (self.length_m > 0.0 && ms > 0).then(|| self.length_m / (ms as f32 / 1000.0) * 3.6)
    }

    /// The same speed for a real car of 1:32 size.
    pub fn scale_kmh(&self, ms: u32) -> Option<f32> {
        self.kmh(ms).map(|v| v * 32.0)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tracks {
    pub list: Vec<Track>,
    /// The track driven today (saved with every session).
    pub active: Option<u64>,
}

impl Tracks {
    fn file() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("LapBoard").join("tracks.json"))
    }

    pub fn load() -> Tracks {
        Self::file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Tracks>(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, t);
        }
    }

    pub fn get(&self, id: u64) -> Option<&Track> {
        self.list.iter().find(|t| t.id == id)
    }

    pub fn active_track(&self) -> Option<&Track> {
        self.get(self.active?)
    }

    /// Add a new track and return its id.
    pub fn add(&mut self, name: &str) -> u64 {
        let id = self.list.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        let mut t = Track::new(id, name);
        // a different marker colour for each new track
        const COLORS: [[u8; 3]; 6] = [[40, 200, 200], [255, 150, 40], [190, 110, 255], [70, 210, 120], [235, 70, 70], [70, 150, 255]];
        t.color = COLORS[(id as usize - 1) % COLORS.len()];
        self.list.push(t);
        id
    }

    pub fn remove(&mut self, id: u64) {
        self.list.retain(|t| t.id != id);
        if self.active == Some(id) {
            self.active = None;
        }
    }

    /// Two sample tracks for pictures and tests.
    pub fn sample() -> Tracks {
        let mut ts = Tracks::default();
        let a = ts.add("Big ring");
        if let Some(t) = ts.list.iter_mut().find(|t| t.id == a) {
            t.length_m = 12.4;
            t.curves = 14;
            t.lane_changes = 3;
            t.pit_lane = true;
            t.bridge = true;
            t.difficulty = 2;
            t.place = "Basement".into();
            t.notes = "Long straight along the wall, tight hairpin after the bridge. Lane change 2 is tricky.".into();
        }
        let b = ts.add("Kids' oval");
        if let Some(t) = ts.list.iter_mut().find(|t| t.id == b) {
            t.length_m = 5.6;
            t.curves = 4;
            t.lane_changes = 1;
            t.difficulty = 0;
            t.place = "Living room".into();
        }
        ts.active = Some(a);
        ts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_from_length_and_lap_time() {
        let t = Track { length_m: 10.0, ..Track::new(1, "x") };
        // 10 m in 5 s = 2 m/s = 7.2 km/h, at 1:32 = 230.4 km/h
        assert!((t.kmh(5_000).unwrap() - 7.2).abs() < 0.01);
        assert!((t.scale_kmh(5_000).unwrap() - 230.4).abs() < 0.1);
    }

    #[test]
    fn add_remove_and_active() {
        let mut ts = Tracks::sample();
        assert_eq!(ts.active_track().unwrap().name, "Big ring");
        let id = ts.add("New");
        assert_eq!(id, 3);
        ts.remove(1);
        assert!(ts.active.is_none());
        let text = serde_json::to_string(&ts).unwrap();
        let back: Tracks = serde_json::from_str(&text).unwrap();
        assert_eq!(back.list, ts.list);
    }
}
