//! Statistics: every finished session is saved (results and all lap times),
//! so past races, driver records and car records can be looked at later.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Most sessions kept on disk (oldest are dropped).
const KEEP: usize = 300;

/// One car in a saved session.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct EntryRecord {
    /// Controller number 0..=5.
    pub controller: usize,
    pub driver: String,
    #[serde(default)]
    pub car: Option<String>,
    /// Car colour (r, g, b).
    pub color: [u8; 3],
    /// Final position, 1 = winner.
    pub pos: usize,
    /// Every lap time in ms, in order.
    pub laps: Vec<u32>,
    /// Lap numbers (0-based) that did not count.
    #[serde(default)]
    pub deleted: Vec<usize>,
    /// Lap numbers (0-based) whose time was deleted by hand: gone from every list and record
    /// (the race result and positions stay as they were).
    #[serde(default)]
    pub removed: Vec<usize>,
    /// Best lap that counts.
    pub best: Option<u32>,
    /// Laps that count (after lap penalties).
    pub counted: usize,
    #[serde(default)]
    pub penalty_ms: u32,
    #[serde(default)]
    pub dsq: bool,
    #[serde(default)]
    pub pit_stops: u32,
    /// Gap to the winner as shown on the board, e.g. "+1.234" or "+2 laps".
    #[serde(default)]
    pub gap: String,
}

impl EntryRecord {
    /// Laps that count, as times.
    pub fn good_laps(&self) -> impl Iterator<Item = u32> + '_ {
        self.laps.iter().enumerate().filter(|(k, _)| self.counts(*k)).map(|(_, &t)| t)
    }

    /// Does the time of lap `k` (0-based) count (not struck by a penalty, not deleted)?
    pub fn counts(&self, k: usize) -> bool {
        !self.deleted.contains(&k) && !self.removed.contains(&k)
    }

    /// Average of the laps that count.
    pub fn average(&self) -> Option<u32> {
        let v: Vec<u32> = self.good_laps().collect();
        (!v.is_empty()).then(|| (v.iter().map(|&t| t as u64).sum::<u64>() / v.len() as u64) as u32)
    }
}

/// A saved session.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SessionRecord {
    /// Seconds since 1970 when it was saved (also its id).
    pub at: i64,
    /// "Race", "Free training" or "Championship – Round 2".
    pub kind: String,
    #[serde(default)]
    pub is_race: bool,
    /// Planned race distance in laps.
    #[serde(default)]
    pub race_laps: Option<u32>,
    /// Driven with the simulated demo cars.
    #[serde(default)]
    pub demo: bool,
    #[serde(default)]
    pub duration_s: u64,
    /// It rained at some point.
    #[serde(default)]
    pub rain: bool,
    /// The track it was driven on (id and name at the time).
    #[serde(default)]
    pub track_id: Option<u64>,
    #[serde(default)]
    pub track: String,
    /// Cars in final order.
    pub entries: Vec<EntryRecord>,
}

impl SessionRecord {
    pub fn date(&self) -> String {
        use chrono::TimeZone;
        match chrono::Local.timestamp_opt(self.at, 0).single() {
            Some(t) => t.format("%d.%m.%Y %H:%M").to_string(),
            None => "?".into(),
        }
    }

    pub fn short_date(&self) -> String {
        use chrono::TimeZone;
        match chrono::Local.timestamp_opt(self.at, 0).single() {
            Some(t) => t.format("%d.%m. %H:%M").to_string(),
            None => "?".into(),
        }
    }

    pub fn winner(&self) -> Option<&EntryRecord> {
        self.entries.iter().find(|e| !e.dsq)
    }

    pub fn total_laps(&self) -> usize {
        self.entries.iter().map(|e| e.laps.len()).sum()
    }

    pub fn best(&self) -> Option<(&EntryRecord, u32)> {
        self.entries.iter().filter_map(|e| e.best.map(|b| (e, b))).min_by_key(|&(_, b)| b)
    }

    /// Position of every car after each lap (1-based), for the race chart.
    /// `out[k][n]` = position of entry k after lap n+1 (None once it has no more laps).
    pub fn positions_by_lap(&self) -> Vec<Vec<Option<usize>>> {
        let most = self.entries.iter().map(|e| e.laps.len()).max().unwrap_or(0);
        let mut out = vec![vec![None; most]; self.entries.len()];
        // running time after each lap
        let cum: Vec<Vec<u64>> = self
            .entries
            .iter()
            .map(|e| {
                let mut s = 0u64;
                e.laps.iter().map(|&t| {
                    s += t as u64;
                    s
                }).collect()
            })
            .collect();
        for n in 0..most {
            let mut at: Vec<(usize, u64)> = cum.iter().enumerate().filter_map(|(k, c)| c.get(n).map(|&t| (k, t))).collect();
            at.sort_by_key(|&(_, t)| t);
            for (p, (k, _)) in at.into_iter().enumerate() {
                out[k][n] = Some(p + 1);
            }
        }
        out
    }
}

/// Everything saved.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct History {
    pub sessions: Vec<SessionRecord>,
}

/// One row of the driver or car table.
#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub name: String,
    pub color: [u8; 3],
    pub sessions: usize,
    pub races: usize,
    pub wins: usize,
    pub podiums: usize,
    pub laps: usize,
    /// Best lap ever: time, with which car/driver, when.
    pub best: Option<(u32, String, String)>,
    /// Where that best lap was driven: session (its `at`) and controller.
    pub best_ref: Option<(i64, usize)>,
    /// Last session: date, position text, best lap there.
    pub last: Option<(String, String, Option<u32>)>,
    /// Average lap of the last session.
    pub last_avg: Option<u32>,
    /// Best lap of each session, oldest first (for the little trend line).
    pub trend: Vec<u32>,
}

impl History {
    fn file() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("LapBoard").join("history.json"))
    }

    pub fn load() -> History {
        Self::file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<History>(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(t) = serde_json::to_string(self) {
            let _ = std::fs::write(path, t);
        }
    }

    pub fn add(&mut self, s: SessionRecord) {
        self.sessions.push(s);
        if self.sessions.len() > KEEP {
            let extra = self.sessions.len() - KEEP;
            self.sessions.drain(0..extra);
        }
    }

    /// The car of `controller` in the session saved at `at`.
    fn entry_mut(&mut self, at: i64, controller: usize) -> Option<&mut EntryRecord> {
        self.sessions.iter_mut().find(|s| s.at == at)?.entries.iter_mut().find(|e| e.controller == controller)
    }

    /// Delete the time of lap `lap` (0-based) for good (e.g. a faulty measurement).
    pub fn remove_time(&mut self, at: i64, controller: usize, lap: usize) {
        let Some(e) = self.entry_mut(at, controller) else { return };
        if lap >= e.laps.len() || e.removed.contains(&lap) {
            return;
        }
        e.removed.push(lap);
        e.deleted.retain(|&k| k != lap);
        e.best = e.good_laps().min();
    }

    /// Delete the best lap of that car in that session (from the record tables).
    pub fn remove_best(&mut self, at: i64, controller: usize) {
        let Some(e) = self.entry_mut(at, controller) else { return };
        let Some(best) = e.best else { return };
        match (0..e.laps.len()).find(|&k| e.laps[k] == best && e.counts(k)) {
            Some(k) => self.remove_time(at, controller, k),
            // a saved best without its lap: forget the best
            None => e.best = None,
        }
    }

    /// Sessions to look at, oldest first.
    /// `track`: only sessions on that track (None = all tracks).
    pub fn shown(&self, demo: bool, track: Option<u64>) -> Vec<&SessionRecord> {
        self.sessions.iter().filter(|s| (demo || !s.demo) && (track.is_none() || s.track_id == track)).collect()
    }

    /// Track record: (lap time, driver, car, date) of the fastest lap ever on `track`.
    pub fn track_record(&self, track: u64, demo: bool) -> Option<(u32, String, Option<String>, String)> {
        self.shown(demo, Some(track))
            .into_iter()
            .flat_map(|s| s.entries.iter().filter(|e| !e.dsq).filter_map(move |e| e.best.map(|b| (b, e.driver.clone(), e.car.clone(), s.short_date()))))
            .min_by_key(|r| r.0)
    }

    /// Totals per driver (`by_car` = false) or per car model (`by_car` = true), best lap first.
    pub fn totals(&self, demo: bool, by_car: bool, track: Option<u64>) -> Vec<Totals> {
        let mut map: BTreeMap<String, Totals> = BTreeMap::new();
        for s in self.shown(demo, track) {
            for e in &s.entries {
                let key = if by_car {
                    match &e.car {
                        Some(c) => c.clone(),
                        None => continue,
                    }
                } else {
                    e.driver.clone()
                };
                let other = if by_car { e.driver.clone() } else { e.car.clone().unwrap_or_default() };
                let t = map.entry(key.clone()).or_insert_with(|| Totals { name: key.clone(), ..Default::default() });
                t.color = e.color;
                t.sessions += 1;
                t.laps += e.laps.len();
                if s.is_race {
                    t.races += 1;
                    if !e.dsq && e.pos == 1 {
                        t.wins += 1;
                    }
                    if !e.dsq && e.pos <= 3 {
                        t.podiums += 1;
                    }
                }
                if let Some(b) = e.best {
                    if t.best.as_ref().is_none_or(|(old, _, _)| b < *old) {
                        t.best = Some((b, other.clone(), s.short_date()));
                        t.best_ref = Some((s.at, e.controller));
                    }
                    t.trend.push(b);
                }
                let place = if e.dsq {
                    "DSQ".to_string()
                } else if s.is_race {
                    format!("P{} of {}", e.pos, s.entries.len())
                } else {
                    format!("P{} (training)", e.pos)
                };
                t.last = Some((s.short_date(), place, e.best));
                t.last_avg = e.average();
            }
        }
        let mut v: Vec<Totals> = map.into_values().collect();
        v.sort_by_key(|t| t.best.as_ref().map(|b| b.0).unwrap_or(u32::MAX));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(driver: &str, car: &str, pos: usize, laps: &[u32]) -> EntryRecord {
        EntryRecord {
            driver: driver.into(),
            car: Some(car.into()),
            pos,
            laps: laps.to_vec(),
            best: laps.iter().copied().min(),
            counted: laps.len(),
            ..Default::default()
        }
    }

    #[test]
    fn faulty_times_can_be_deleted() {
        let mut h = History::default();
        h.add(SessionRecord { at: 7, is_race: true, entries: vec![entry("A", "Red", 1, &[6400, 2100, 6300])], ..Default::default() });
        let top = h.totals(true, false, None);
        assert_eq!(top[0].best.as_ref().unwrap().0, 2100);
        assert_eq!(top[0].best_ref, Some((7, 0)));
        // the faulty 2.1 s is deleted from the records
        h.remove_best(7, 0);
        let e = &h.sessions[0].entries[0];
        assert_eq!(e.removed, vec![1]);
        assert_eq!(e.good_laps().collect::<Vec<_>>(), vec![6400, 6300]);
        assert_eq!(e.average(), Some(6350));
        assert_eq!(e.laps.len(), 3, "the race itself (positions, lap count) stays");
        assert_eq!(h.totals(true, false, None)[0].best.as_ref().unwrap().0, 6300);
        // deleting every time leaves no best
        h.remove_time(7, 0, 0);
        h.remove_time(7, 0, 2);
        assert!(h.totals(true, false, None)[0].best.is_none());
        // it survives saving and loading; files from before have nothing removed
        let json = serde_json::to_string(&h).unwrap();
        let back: History = serde_json::from_str(&json).unwrap();
        assert_eq!(back.sessions[0].entries[0].removed.len(), 3);
        let old: EntryRecord = serde_json::from_str("{\"controller\":0,\"driver\":\"A\",\"color\":[0,0,0],\"pos\":1,\"laps\":[5000],\"best\":5000,\"counted\":1}").unwrap();
        assert!(old.removed.is_empty() && old.counts(0));
    }

    #[test]
    fn positions_follow_the_running_time() {
        let s = SessionRecord {
            is_race: true,
            entries: vec![entry("A", "Red", 1, &[7000, 6000, 6000]), entry("B", "Blue", 2, &[6500, 7000, 6800])],
            ..Default::default()
        };
        let p = s.positions_by_lap();
        // after lap 1 B leads (6.5 < 7.0), after lap 2 A leads (13.0 < 13.5)
        assert_eq!(p[0], vec![Some(2), Some(1), Some(1)]);
        assert_eq!(p[1], vec![Some(1), Some(2), Some(2)]);
    }

    #[test]
    fn totals_count_wins_and_keep_the_best_lap() {
        let mut h = History::default();
        h.add(SessionRecord { at: 1, is_race: true, entries: vec![entry("A", "Red", 1, &[6400, 6300]), entry("B", "Blue", 2, &[6600])], ..Default::default() });
        h.add(SessionRecord { at: 2, is_race: true, entries: vec![entry("B", "Red", 1, &[6100]), entry("A", "Blue", 2, &[6500])], demo: true, ..Default::default() });
        let all = h.totals(true, false, None);
        assert_eq!(all[0].name, "B");
        assert_eq!(all[0].best.as_ref().unwrap().0, 6100);
        assert_eq!(all[0].wins, 1);
        let a = all.iter().find(|t| t.name == "A").unwrap();
        assert_eq!((a.races, a.wins, a.podiums, a.laps), (2, 1, 2, 3));
        // without demo sessions only the first race counts
        let real = h.totals(false, false, None);
        assert_eq!(real.iter().find(|t| t.name == "B").unwrap().best.as_ref().unwrap().0, 6600);
        // cars: Red has the best lap 6.100 by B
        let cars = h.totals(true, true, None);
        assert_eq!(cars[0].name, "Red");
        assert_eq!(cars[0].best.as_ref().unwrap().1, "B");
    }
}
