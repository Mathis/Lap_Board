//! Penalty catalogue (editable, saved) and the penalties given in a session.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PenaltyKind {
    /// Just a warning, no effect on the result.
    Warning,
    /// Seconds added to the race time.
    Time,
    /// Laps taken away.
    Laps,
    /// Must drive through the pit lane; cleared when the car enters the pits.
    DriveThrough,
    /// Must stop in the pits and wait the given seconds before leaving.
    StopAndGo,
    /// The driver's best lap does not count.
    DeleteBestLap,
    /// Disqualified: last place, marked DSQ.
    Disqualify,
}

impl PenaltyKind {
    pub const ALL: [PenaltyKind; 7] = [
        PenaltyKind::Warning,
        PenaltyKind::StopAndGo,
        PenaltyKind::Time,
        PenaltyKind::Laps,
        PenaltyKind::DriveThrough,
        PenaltyKind::DeleteBestLap,
        PenaltyKind::Disqualify,
    ];

    fn key(self) -> &'static str {
        match self {
            PenaltyKind::Warning => "warning",
            PenaltyKind::Time => "time",
            PenaltyKind::Laps => "laps",
            PenaltyKind::DriveThrough => "drivethrough",
            PenaltyKind::StopAndGo => "stopgo",
            PenaltyKind::DeleteBestLap => "deletebest",
            PenaltyKind::Disqualify => "dsq",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PenaltyKind::Warning => "Warning",
            PenaltyKind::Time => "Time penalty (seconds)",
            PenaltyKind::Laps => "Lap deduction",
            PenaltyKind::DriveThrough => "Drive-through",
            PenaltyKind::StopAndGo => "Stop & go in the pits (seconds)",
            PenaltyKind::DeleteBestLap => "Delete best lap",
            PenaltyKind::Disqualify => "Disqualification",
        }
    }

    pub fn uses_amount(self) -> bool {
        matches!(self, PenaltyKind::Time | PenaltyKind::Laps | PenaltyKind::StopAndGo)
    }

    /// Short effect text, e.g. "+5 s" or "−1 lap".
    pub fn effect(self, amount: u32) -> String {
        match self {
            PenaltyKind::Warning => "warning".into(),
            PenaltyKind::Time => format!("+{amount} s"),
            PenaltyKind::Laps => format!("−{amount} lap{}", if amount == 1 { "" } else { "s" }),
            PenaltyKind::DriveThrough => "drive-through".into(),
            PenaltyKind::StopAndGo => format!("{amount} s stop & go"),
            PenaltyKind::DeleteBestLap => "best lap deleted".into(),
            PenaltyKind::Disqualify => "disqualified".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Penalty {
    pub name: String,
    pub kind: PenaltyKind,
    pub amount: u32,
}

impl Penalty {
    pub fn new(name: &str, kind: PenaltyKind, amount: u32) -> Penalty {
        Penalty { name: name.to_string(), kind, amount }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Catalog {
    pub items: Vec<Penalty>,
    /// Time penalties are served by waiting in the pits (stop & go)
    /// instead of being added to the race time.
    pub serve_in_box: bool,
}

impl Catalog {
    pub fn default_list() -> Catalog {
        use PenaltyKind::*;
        Catalog {
            items: vec![
                Penalty::new("Warning", Warning, 0),
                Penalty::new("Jump start", StopAndGo, 5),
                Penalty::new("Cutting / shortcut", DeleteBestLap, 0),
                Penalty::new("Caused a crash", StopAndGo, 10),
                Penalty::new("Unsportsmanlike", Laps, 1),
                Penalty::new("Ignored yellow flag", DriveThrough, 0),
                Penalty::new("Disqualification", Disqualify, 0),
            ],
            serve_in_box: true,
        }
    }

    /// How a catalogue entry is applied: with "serve in the box" switched on,
    /// time penalties become stop & go penalties of the same length.
    pub fn effective(&self, p: &Penalty) -> (PenaltyKind, u32) {
        if self.serve_in_box && p.kind == PenaltyKind::Time {
            (PenaltyKind::StopAndGo, p.amount)
        } else {
            (p.kind, p.amount)
        }
    }

    fn file() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("LapBoard").join("penalties.txt"))
    }

    pub fn load() -> Catalog {
        match Self::file().and_then(|p| std::fs::read_to_string(p).ok()) {
            Some(t) => Catalog::parse(&t),
            None => Catalog::default_list(),
        }
    }

    pub fn parse(text: &str) -> Catalog {
        let mut items = Vec::new();
        let mut serve_in_box = true;
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["pen", name, kind, amount] => {
                    if let Some(k) = PenaltyKind::ALL.into_iter().find(|k| k.key() == *kind) {
                        items.push(Penalty { name: name.to_string(), kind: k, amount: amount.parse().unwrap_or(0) });
                    }
                }
                ["serve_in_box", v] => serve_in_box = *v == "1",
                _ => {}
            }
        }
        Catalog { items, serve_in_box }
    }

    pub fn to_text(&self) -> String {
        let mut s: String = self
            .items
            .iter()
            .map(|p| format!("pen\t{}\t{}\t{}\n", p.name.replace(['\t', '\n', '\r'], " "), p.kind.key(), p.amount))
            .collect();
        s.push_str(&format!("serve_in_box\t{}\n", if self.serve_in_box { 1 } else { 0 }));
        s
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.to_text());
    }
}

/// A penalty given to a driver during the session.
#[derive(Clone, Debug)]
pub struct Given {
    /// Seconds since the session started.
    pub at_s: u64,
    pub car: usize,
    pub driver: String,
    pub name: String,
    pub kind: PenaltyKind,
    pub amount: u32,
    pub reason: String,
    /// For "delete best lap": which lap was deleted (to undo it).
    pub lap_idx: Option<usize>,
    pub undone: bool,
}

impl Given {
    pub fn text(&self) -> String {
        let mut s = format!("{} – {} ({})", self.driver, self.name, self.kind.effect(self.amount));
        if !self.reason.is_empty() {
            s.push_str(&format!(": {}", self.reason));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_roundtrip() {
        let c = Catalog::default_list();
        assert_eq!(Catalog::parse(&c.to_text()), c);
    }
}
