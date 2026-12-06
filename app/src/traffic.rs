//! Monitor of everything that goes between the laptop and the track
//! (Bluetooth or USB cable): every message sent and received, as bytes and
//! in plain words. The connection thread writes into it; the Data page shows it.

use crate::protocol::{self, Frame};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Oldest lines are dropped beyond this.
const MAX_ENTRIES: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    /// Laptop → track.
    Sent,
    /// Track → laptop.
    Received,
    /// About the connection itself.
    Info,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub at: chrono::DateTime<chrono::Local>,
    pub dir: Dir,
    pub raw: Vec<u8>,
    /// What it means (English; translated where shown).
    pub text: String,
    /// How often the same message came in a row (when repeats are collected).
    pub count: u32,
}

#[derive(Default)]
pub struct Traffic {
    pub entries: VecDeque<Entry>,
    /// One line for every repeat instead of counting them.
    pub every: bool,
    pub paused: bool,
    pub sent: u64,
    pub received: u64,
}

pub type Shared = Arc<Mutex<Traffic>>;

impl Traffic {
    pub fn push(&mut self, dir: Dir, raw: &[u8], text: String) {
        if self.paused {
            return;
        }
        match dir {
            Dir::Sent => self.sent += 1,
            Dir::Received => self.received += 1,
            Dir::Info => {}
        }
        if !self.every {
            // the same as the last message in this direction: only count it
            if let Some(e) = self.entries.iter_mut().rev().take(50).find(|e| e.dir == dir) {
                if e.raw == raw && e.text == text {
                    e.count += 1;
                    return;
                }
            }
        }
        self.entries.push_back(Entry { at: chrono::Local::now(), dir, raw: raw.to_vec(), text, count: 1 });
        if self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.sent = 0;
        self.received = 0;
    }

    /// The whole record as a table (CSV, opens in Excel).
    pub fn csv(&self) -> String {
        let mut out = String::from("time;direction;message;hex;meaning;times\r\n");
        for e in &self.entries {
            let dir = match e.dir {
                Dir::Sent => "laptop -> track",
                Dir::Received => "track -> laptop",
                Dir::Info => "info",
            };
            let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
            out.push_str(&format!("{};{};{};{};{};{}\r\n", e.at.format("%H:%M:%S%.3f"), dir, q(&readable(&e.raw)), hex(&e.raw), q(&e.text), e.count));
        }
        out
    }
}

/// Bytes as text; anything that isn't a normal character as \xNN.
pub fn readable(raw: &[u8]) -> String {
    raw.iter().map(|&b| if (0x20..0x7F).contains(&b) { (b as char).to_string() } else { format!("\\x{b:02X}") }).collect()
}

pub fn hex(raw: &[u8]) -> String {
    raw.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// A command from the laptop (without the cable's framing) in plain words.
pub fn describe_sent(payload: &[u8]) -> String {
    match payload {
        p if p == protocol::REQ_POLL => "Ask: status or lap times?".into(),
        p if p == protocol::REQ_VERSION => "Ask: firmware version?".into(),
        p if p == protocol::REQ_START => "Press the Start key".into(),
        p if p == protocol::REQ_ESC => "Press the Pace car / ESC key".into(),
        p if p == protocol::REQ_RESET_TIMER => "Reset the lap timer".into(),
        p if p.len() >= 5 && p[0] == b'J' => {
            let byte = (p[1] & 0x0F) | ((p[2] & 0x0F) << 4);
            let (word, car, value) = (byte & 0x1F, (byte >> 5) + 1, p[3] & 0x0F);
            match word {
                0 => format!("Controller {car}: set engine power {value}"),
                1 => format!("Controller {car}: set brake {value}"),
                2 => format!("Controller {car}: set fuel {value}"),
                _ => format!("Controller {car}: set value {word} to {value}"),
            }
        }
        _ => "Command".into(),
    }
}

/// An answer from the track (in the shape the app reads it) in plain words.
/// `after_command`: it came as the answer to a command, not to a question.
pub fn describe_received(reply: &[u8], after_command: bool) -> String {
    let meaning = if let Ok(f) = protocol::parse_poll(reply) {
        match f {
            Frame::Timer { car, timestamp, sector } => format!("Controller {} passed sensor {} at track time {} ms", car + 1, sector, timestamp),
            Frame::Status(s) => {
                let fuel = s.fuel[..6].iter().map(|f| f.to_string()).collect::<Vec<_>>().join(" ");
                let pit: Vec<String> = (0..8).filter(|&i| s.pit[i]).map(|i| (i + 1).to_string()).collect();
                let pit = if pit.is_empty() { "–".to_string() } else { pit.join(" ") };
                format!("Status: start lights {} · fuel {} · in the pits {} · mode {}", s.start, fuel, pit, s.mode)
            }
        }
    } else if after_command {
        return "Answer to the command".into();
    } else if let Some(v) = protocol::parse_version(reply) {
        format!("Firmware version {v}")
    } else if protocol::parse_poll(reply) == Err(protocol::ParseError::Checksum) {
        "Answer with a checksum error".into()
    } else {
        "Other answer".into()
    };
    meaning
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_explained() {
        assert_eq!(describe_sent(b"?"), "Ask: status or lap times?");
        assert_eq!(describe_sent(&protocol::set_word(protocol::WORD_SPEED, 2, 8, 2)), "Controller 3: set engine power 8");
        assert_eq!(describe_sent(&protocol::set_word(protocol::WORD_FUEL, 5, 15, 2)), "Controller 6: set fuel 15");
        let timer = protocol::encode_timer(1, 12_345, 1);
        assert_eq!(describe_received(&timer, false), "Controller 2 passed sensor 1 at track time 12345 ms");
        assert_eq!(describe_received(b"J??", true), "Answer to the command");
        assert_eq!(readable(&[b'?', 0, b'$']), "?\\x00$");
        assert_eq!(hex(&[0x3F, 0x24]), "3F 24");
    }

    #[test]
    fn repeats_are_counted_unless_all_are_wanted() {
        let mut t = Traffic::default();
        for _ in 0..3 {
            t.push(Dir::Sent, b"?", "ask".into());
            t.push(Dir::Received, b"x", "status".into());
        }
        assert_eq!(t.entries.len(), 2);
        assert_eq!((t.entries[0].count, t.sent, t.received), (3, 3, 3));
        t.push(Dir::Received, b"y", "other".into());
        t.push(Dir::Received, b"x", "status".into());
        assert_eq!(t.entries.len(), 4, "a change starts a new line");
        t.every = true;
        t.push(Dir::Sent, b"?", "ask".into());
        t.push(Dir::Sent, b"?", "ask".into());
        assert_eq!(t.entries.len(), 6);
        t.paused = true;
        t.push(Dir::Sent, b"z", "no".into());
        assert_eq!(t.entries.len(), 6);
    }
}
