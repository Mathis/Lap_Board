//! Championship: several rounds, each with a qualifying (minutes) and a race
//! (laps). Points per finishing place plus bonus points for pole and fastest lap.
//! Saved as JSON next to the other settings.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoundCfg {
    pub name: String,
    /// Length of the qualifying in minutes (0 = no qualifying).
    pub quali_minutes: u32,
    /// Length of the race in laps.
    pub race_laps: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QualiLine {
    pub car: usize,
    pub driver: String,
    pub car_name: String,
    pub best: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RaceLine {
    pub car: usize,
    pub driver: String,
    pub car_name: String,
    pub laps: u32,
    /// Gap to the winner as shown on the board ("Leader", "+2.398", "+1 lap", "DSQ").
    pub gap: String,
    pub best: Option<u32>,
    pub dsq: bool,
    /// Points for the finishing place (bonus points are added in the table).
    pub points: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoundRecord {
    pub quali: Vec<QualiLine>,
    pub race: Vec<RaceLine>,
    pub pole: Option<String>,
    pub fastest: Option<String>,
}

impl RoundRecord {
    pub fn quali_done(&self) -> bool {
        !self.quali.is_empty()
    }
    pub fn race_done(&self) -> bool {
        !self.race.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Championship {
    pub name: String,
    pub rounds: Vec<RoundCfg>,
    /// Points for 1st, 2nd, 3rd … place.
    pub points: Vec<u32>,
    pub pole_bonus: u32,
    pub fastest_bonus: u32,
    /// One record per round (same length as `rounds`).
    pub records: Vec<RoundRecord>,
    /// Round being driven now (index into `rounds`).
    pub current: usize,
}

/// One line of the championship table.
#[derive(Clone, Debug)]
pub struct TableLine {
    pub driver: String,
    pub total: u32,
    pub per_round: Vec<Option<u32>>,
    pub wins: u32,
    pub poles: u32,
}

impl Default for Championship {
    fn default() -> Championship {
        let r = |n: usize, q: u32, l: u32| RoundCfg { name: format!("Round {n}"), quali_minutes: q, race_laps: l };
        Championship {
            name: "Home Championship".into(),
            rounds: vec![r(1, 3, 15), r(2, 3, 20), r(3, 5, 30)],
            points: vec![10, 8, 6, 5, 4, 3, 2, 1],
            pole_bonus: 1,
            fastest_bonus: 1,
            records: vec![RoundRecord::default(); 3],
            current: 0,
        }
    }
}

impl Championship {
    fn file() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("LapBoard").join("championship.json"))
    }

    pub fn load() -> Championship {
        Self::file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Championship>(&t).ok())
            .map(|mut c| {
                c.fix();
                c
            })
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

    /// Keep records in step with the rounds after editing.
    pub fn fix(&mut self) {
        self.records.resize(self.rounds.len(), RoundRecord::default());
        if self.current >= self.rounds.len().max(1) {
            self.current = self.rounds.len().saturating_sub(1);
        }
    }

    /// Clear all results and start again with round 1.
    pub fn restart(&mut self) {
        self.records = vec![RoundRecord::default(); self.rounds.len()];
        self.current = 0;
    }

    pub fn finished(&self) -> bool {
        !self.records.is_empty() && self.records.iter().all(|r| r.race_done())
    }

    pub fn points_for(&self, place: usize) -> u32 {
        self.points.get(place).copied().unwrap_or(0)
    }

    /// Points of `driver` in round `k` (race + bonuses), None if not driven.
    pub fn round_points(&self, k: usize, driver: &str) -> Option<u32> {
        let rec = self.records.get(k)?;
        if !rec.race_done() {
            return None;
        }
        let line = rec.race.iter().find(|l| l.driver == driver);
        let mut p = line.map(|l| l.points).unwrap_or(0);
        if rec.pole.as_deref() == Some(driver) {
            p += self.pole_bonus;
        }
        if rec.fastest.as_deref() == Some(driver) && line.is_some_and(|l| !l.dsq) {
            p += self.fastest_bonus;
        }
        (line.is_some() || p > 0).then_some(p)
    }

    /// The championship table, best first (ties: more wins first).
    pub fn table(&self) -> Vec<TableLine> {
        let mut drivers: Vec<String> = Vec::new();
        for rec in &self.records {
            for name in rec.race.iter().map(|l| &l.driver).chain(rec.quali.iter().map(|l| &l.driver)) {
                if !drivers.contains(name) {
                    drivers.push(name.clone());
                }
            }
        }
        let mut lines: Vec<TableLine> = drivers
            .into_iter()
            .map(|d| {
                let per_round: Vec<Option<u32>> = (0..self.records.len()).map(|k| self.round_points(k, &d)).collect();
                let total = per_round.iter().flatten().sum();
                let wins = self.records.iter().filter(|r| r.race.first().is_some_and(|l| l.driver == d && !l.dsq)).count() as u32;
                let poles = self.records.iter().filter(|r| r.pole.as_deref() == Some(d.as_str())).count() as u32;
                TableLine { driver: d, total, per_round, wins, poles }
            })
            .collect();
        lines.sort_by(|a, b| b.total.cmp(&a.total).then(b.wins.cmp(&a.wins)).then(a.driver.cmp(&b.driver)));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(driver: &str, points: u32, dsq: bool) -> RaceLine {
        RaceLine { car: 0, driver: driver.into(), car_name: String::new(), laps: 10, gap: String::new(), best: None, dsq, points }
    }

    #[test]
    fn table_adds_points_and_bonuses() {
        let mut c = Championship::default();
        c.records[0] = RoundRecord {
            quali: vec![],
            race: vec![line("Mia", 10, false), line("Leon", 8, false)],
            pole: Some("Leon".into()),
            fastest: Some("Mia".into()),
        };
        c.records[1] = RoundRecord { quali: vec![], race: vec![line("Leon", 10, false), line("Mia", 0, true)], pole: None, fastest: Some("Mia".into()) };
        let t = c.table();
        assert_eq!(t[0].driver, "Leon");
        assert_eq!(t[0].total, 8 + 1 + 10);
        assert_eq!(t[1].total, 10 + 1); // no fastest-lap bonus when disqualified
        assert_eq!(t[0].wins, 1);
    }

    #[test]
    fn json_roundtrip() {
        let c = Championship::default();
        let t = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Championship>(&t).unwrap(), c);
    }
}
