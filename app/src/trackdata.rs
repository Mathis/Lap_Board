//! Records what the track sends, so it can be checked and saved.
//!
//! The Control Unit's timestamp unit is not officially documented (the
//! community says milliseconds). The clock check compares the track's
//! timestamps with this computer's clock to confirm it.

use crate::protocol::Frame;
use std::collections::VecDeque;
use std::time::Instant;

const KEEP: usize = 2000;

#[derive(Clone, Debug)]
pub struct Entry {
    /// Seconds since recording started (computer clock).
    pub pc_s: f64,
    pub raw: String,
    pub car: Option<usize>,
    pub timestamp: Option<u32>,
    pub sector: u8,
    /// Lap time from the track's clock.
    pub lap_track: Option<u32>,
    /// Same lap measured with this computer's clock.
    pub lap_pc: Option<u32>,
    pub is_status: bool,
}

pub struct Recorder {
    start: Instant,
    pub entries: VecDeque<Entry>,
    pub timers: u64,
    pub statuses: u64,
    pub version: Option<String>,
    first: Option<(u32, Instant)>,
    last: Option<(u32, Instant)>,
    pc_last_cross: [Option<Instant>; 8],
}

pub enum ClockVerdict {
    Waiting,
    Milliseconds(f64),
    Unexpected(f64),
}

impl Recorder {
    pub fn new() -> Recorder {
        Recorder::new_at(Instant::now())
    }

    pub fn new_at(start: Instant) -> Recorder {
        Recorder {
            start,
            entries: VecDeque::new(),
            timers: 0,
            statuses: 0,
            version: None,
            first: None,
            last: None,
            pc_last_cross: [None; 8],
        }
    }

    pub fn clear(&mut self) {
        let v = self.version.take();
        let start = self.start;
        *self = Recorder::new_at(start);
        self.version = v;
    }

    /// Record one message. `lap_track` is the lap the race board computed from it.
    pub fn record(&mut self, f: &Frame, raw: &str, at: Instant, lap_track: Option<u32>) {
        let pc_s = at.saturating_duration_since(self.start).as_secs_f64();
        let mut e = Entry { pc_s, raw: raw.to_string(), car: None, timestamp: None, sector: 0, lap_track, lap_pc: None, is_status: false };
        match f {
            Frame::Status(_) => {
                self.statuses += 1;
                e.is_status = true;
            }
            Frame::Timer { car, timestamp, sector } => {
                self.timers += 1;
                e.car = Some(*car);
                e.timestamp = Some(*timestamp);
                e.sector = *sector;
                self.clock_sample(*timestamp, at);
                if *sector == 1 && *car < 8 {
                    if lap_track.is_some() {
                        e.lap_pc = self.pc_last_cross[*car].map(|p| at.saturating_duration_since(p).as_millis() as u32);
                    }
                    self.pc_last_cross[*car] = Some(at);
                }
            }
        }
        self.entries.push_back(e);
        while self.entries.len() > KEEP {
            self.entries.pop_front();
        }
    }

    fn clock_sample(&mut self, ts: u32, at: Instant) {
        match self.last {
            // The track clock went backwards (reset): start the check again.
            Some((prev, _)) if ts < prev => self.first = Some((ts, at)),
            None => self.first = Some((ts, at)),
            _ => {}
        }
        self.last = Some((ts, at));
    }

    /// Track clock ticks per computer millisecond (needs 5 s of data).
    pub fn clock_ratio(&self) -> Option<f64> {
        let (ts0, at0) = self.first?;
        let (ts1, at1) = self.last?;
        let pc = at1.saturating_duration_since(at0).as_secs_f64() * 1000.0;
        if pc < 5000.0 {
            return None;
        }
        Some((ts1 - ts0) as f64 / pc)
    }

    pub fn verdict(&self) -> ClockVerdict {
        match self.clock_ratio() {
            None => ClockVerdict::Waiting,
            Some(r) if (0.97..=1.03).contains(&r) => ClockVerdict::Milliseconds(r),
            Some(r) => ClockVerdict::Unexpected(r),
        }
    }

    /// The whole log as CSV text.
    pub fn csv(&self) -> String {
        let mut s = String::from("pc_seconds,raw,car,timestamp,sector,lap_track_ms,lap_pc_ms\n");
        let o = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
        for e in &self.entries {
            s.push_str(&format!(
                "{:.3},\"{}\",{},{},{},{},{}\n",
                e.pc_s,
                e.raw.replace('"', "\"\""),
                e.car.map(|c| (c + 1).to_string()).unwrap_or_default(),
                o(e.timestamp),
                if e.is_status { String::new() } else { e.sector.to_string() },
                o(e.lap_track),
                o(e.lap_pc),
            ));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn clock_check_detects_milliseconds() {
        let mut r = Recorder::new();
        let t0 = Instant::now();
        for k in 0..4u32 {
            let ts = 10_000 + k * 6_000;
            let at = t0 + Duration::from_millis((k * 6_000) as u64);
            r.record(&Frame::Timer { car: 0, timestamp: ts, sector: 1 }, "?", at, if k > 0 { Some(6_000) } else { None });
        }
        assert!(matches!(r.verdict(), ClockVerdict::Milliseconds(_)));
        assert_eq!(r.entries.back().unwrap().lap_pc, Some(6_000));
        assert!(r.csv().lines().count() == 5);
    }
}
