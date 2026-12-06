//! Sounds and announcements: short tone signals and, if wanted, spoken
//! announcements with the voice built into Windows. Every event can be set up
//! on its own (on/off, tone, voice, own text). Tones are made on the fly.

use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};

/// Something worth hearing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    RainComing,
    Rain,
    Dry,
    SafetyOut,
    SafetyIn,
    Light,
    Go,
    Fastest,
    Flag,
    Winner,
    Finish,
    KnockedOut,
    Penalty,
    Warning,
    LowFuel,
    Test,
}

impl Cue {
    /// Every event that can be set up (in the order of the Announcements page).
    pub const ALL: [Cue; 15] = [
        Cue::RainComing,
        Cue::Rain,
        Cue::Dry,
        Cue::SafetyOut,
        Cue::SafetyIn,
        Cue::Light,
        Cue::Go,
        Cue::Fastest,
        Cue::Flag,
        Cue::Winner,
        Cue::Finish,
        Cue::KnockedOut,
        Cue::Penalty,
        Cue::Warning,
        Cue::LowFuel,
    ];

    fn index(self) -> usize {
        Cue::ALL.iter().position(|&c| c == self).unwrap_or(0)
    }

    fn key(self) -> &'static str {
        match self {
            Cue::RainComing => "rain_coming",
            Cue::Rain => "rain",
            Cue::Dry => "dry",
            Cue::SafetyOut => "safety_out",
            Cue::SafetyIn => "safety_in",
            Cue::Light => "light",
            Cue::Go => "go",
            Cue::Fastest => "fastest",
            Cue::Flag => "flag",
            Cue::Winner => "winner",
            Cue::Finish => "finish",
            Cue::KnockedOut => "knocked_out",
            Cue::Penalty => "penalty",
            Cue::Warning => "tyres",
            Cue::LowFuel => "low_fuel",
            Cue::Test => "test",
        }
    }

    /// Name on the Announcements page (English; translated where shown).
    pub fn title(self) -> &'static str {
        match self {
            Cue::RainComing => "☔ Rain is coming",
            Cue::Rain => "☔ It starts to rain",
            Cue::Dry => "☀ The track is dry again",
            Cue::SafetyOut => "⚠ Safety car out",
            Cue::SafetyIn => "🏁 Safety car in",
            Cue::Light => "⚑ Each start light",
            Cue::Go => "⚑ Lights out – go!",
            Cue::Fastest => "⏱ Fastest lap",
            Cue::Flag => "🏁 Last lap / time is up",
            Cue::Winner => "🏆 Winner",
            Cue::Finish => "🏁 A car finishes",
            Cue::KnockedOut => "✖ Knocked out",
            Cue::Penalty => "⚖ Penalty",
            Cue::Warning => "◎ Worn tyres",
            Cue::LowFuel => "⛽ Low fuel",
            Cue::Test => "Test",
        }
    }

    /// A made-up ticker message, to try an announcement.
    pub fn sample(self) -> &'static str {
        match self {
            Cue::RainComing => "☔ Rain is coming in 20 s!",
            Cue::Rain => "☔ It's raining! Cars are slower – box for rain tyres.",
            Cue::Dry => "☀ The rain stopped – the track is dry again. Box for slicks.",
            Cue::SafetyOut => "⚠ Safety car is out – no overtaking! All cars at power 6.",
            Cue::SafetyIn => "🏁 Safety car is in – race on!",
            Cue::Light => "",
            Cue::Go => "Go!",
            Cue::Fastest => "Fastest lap: Mia 6.437",
            Cue::Flag => "Time is up – chequered flag! Everybody finishes this lap.",
            Cue::Winner => "Mia takes the chequered flag – 1st!",
            Cue::Finish => "Leon finishes in position 2",
            Cue::KnockedOut => "Sam is knocked out! 3 cars left",
            Cue::Penalty => "Penalty: Alex – Jump start (5 s stop & go)",
            Cue::Warning => "Jona: tyres are worn out – box now!",
            Cue::LowFuel => "Lea: fuel below 10 % – box now!",
            Cue::Test => "Test",
        }
    }

    /// Spoken by default? (Start light beeps are only tones.)
    fn default_voice(self) -> bool {
        !matches!(self, Cue::Light)
    }

    /// The notes: (frequency Hz, start ms, length ms).
    fn notes(self) -> Vec<(f32, u64, u64)> {
        match self {
            Cue::RainComing => vec![(660.0, 0, 220), (523.0, 260, 220), (660.0, 600, 220), (523.0, 860, 320)],
            Cue::Rain => vec![(523.0, 0, 260), (440.0, 280, 260), (349.0, 560, 520)],
            Cue::Dry => vec![(392.0, 0, 200), (523.0, 220, 200), (659.0, 440, 420)],
            Cue::SafetyOut => (0..6).map(|k| (if k % 2 == 0 { 880.0 } else { 660.0 }, k * 260, 230)).collect(),
            Cue::SafetyIn => vec![(523.0, 0, 140), (659.0, 150, 140), (784.0, 300, 140), (1047.0, 450, 420)],
            Cue::Fastest => vec![(784.0, 0, 110), (988.0, 120, 110), (1175.0, 240, 260)],
            Cue::Light => vec![(440.0, 0, 220)],
            Cue::Go => vec![(880.0, 0, 700)],
            Cue::Flag => vec![(659.0, 0, 160), (659.0, 200, 160), (784.0, 400, 420)],
            Cue::Winner => vec![(523.0, 0, 180), (659.0, 200, 180), (784.0, 400, 180), (1047.0, 600, 700), (784.0, 1350, 160), (1047.0, 1520, 800)],
            Cue::Finish => vec![(784.0, 0, 160), (988.0, 180, 260)],
            Cue::Penalty => vec![(330.0, 0, 280), (262.0, 320, 520)],
            Cue::Warning => vec![(988.0, 0, 140), (988.0, 220, 140)],
            Cue::LowFuel => vec![(587.0, 0, 160), (440.0, 200, 160), (587.0, 400, 160), (440.0, 600, 260)],
            Cue::KnockedOut => vec![(392.0, 0, 220), (330.0, 240, 220), (262.0, 480, 520)],
            Cue::Test => vec![(523.0, 0, 160), (659.0, 180, 160), (784.0, 360, 360)],
        }
    }
}

/// The countdown voice can be moved this many ms earlier or later.
pub const COUNT_OFFSET_MAX: i16 = 3000;

/// How one event sounds.
#[derive(Clone, Debug, PartialEq)]
pub struct CueSetting {
    pub on: bool,
    pub tone: bool,
    pub voice: bool,
    /// Own announcement; empty = the app's own sentence. `{driver}` and `{pos}` are filled in.
    pub text: String,
}

/// An announcement the person wrote and plays by hand (never by itself).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CustomCue {
    pub title: String,
    pub text: String,
    /// A short signal tone before the voice.
    pub tone: bool,
}

/// Most own announcements that can be kept.
pub const CUSTOM_MAX: usize = 30;

/// Sound settings (the Announcements page).
#[derive(Clone, Debug, PartialEq)]
pub struct SoundSettings {
    pub enabled: bool,
    /// 0..=100
    pub volume: u8,
    /// Master switches.
    pub tones: bool,
    pub voice: bool,
    /// Speaking speed, -5..=5.
    pub rate: i8,
    /// Announce low fuel below this many percent.
    pub fuel_pct: u8,
    /// Speak the start countdown ("5, 4, 3, 2, 1 – go!") with the start lights.
    pub countdown: bool,
    /// Timing of the spoken countdown against the lights in ms: minus = earlier, plus = later.
    pub count_offset: i16,
    /// One per `Cue::ALL`.
    pub cues: Vec<CueSetting>,
    /// The person's own announcements, played with a button.
    pub custom: Vec<CustomCue>,
}

impl Default for SoundSettings {
    fn default() -> Self {
        SoundSettings {
            enabled: true,
            volume: 70,
            tones: true,
            voice: true,
            rate: 0,
            fuel_pct: 10,
            countdown: true,
            count_offset: 0,
            cues: Cue::ALL.iter().map(|c| CueSetting { on: true, tone: true, voice: c.default_voice(), text: String::new() }).collect(),
            custom: Vec::new(),
        }
    }
}

impl SoundSettings {
    pub fn cue(&self, c: Cue) -> CueSetting {
        if c == Cue::Test {
            return CueSetting { on: true, tone: true, voice: true, text: String::new() };
        }
        self.cues.get(c.index()).cloned().unwrap_or(CueSetting { on: true, tone: true, voice: true, text: String::new() })
    }

    pub fn cue_mut(&mut self, c: Cue) -> &mut CueSetting {
        let i = c.index();
        &mut self.cues[i]
    }

    fn file() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(std::path::PathBuf::from(base).join("LapBoard").join("sound.txt"))
    }

    pub fn load() -> SoundSettings {
        let Some(text) = Self::file().and_then(|p| std::fs::read_to_string(p).ok()) else { return SoundSettings::default() };
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> SoundSettings {
        let mut s = SoundSettings::default();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["enabled", v] => s.enabled = *v == "1",
                ["volume", v] => s.volume = v.parse::<u8>().unwrap_or(70).min(100),
                ["tones", v] => s.tones = *v == "1",
                ["voice", v] => s.voice = *v == "1",
                ["rate", v] => s.rate = v.parse::<i8>().unwrap_or(0).clamp(-5, 5),
                ["fuel_pct", v] => s.fuel_pct = v.parse::<u8>().unwrap_or(10).clamp(1, 50),
                ["countdown", v] => s.countdown = *v == "1",
                ["count_offset", v] => s.count_offset = v.parse::<i16>().unwrap_or(0).clamp(-COUNT_OFFSET_MAX, COUNT_OFFSET_MAX),
                ["custom", title, text, tone] if s.custom.len() < CUSTOM_MAX => {
                    s.custom.push(CustomCue { title: title.to_string(), text: text.to_string(), tone: *tone == "1" });
                }
                ["cue", key, on, tone, voice, rest @ ..] => {
                    if let Some(&c) = Cue::ALL.iter().find(|c| c.key() == *key) {
                        let set = s.cue_mut(c);
                        set.on = *on == "1";
                        set.tone = *tone == "1";
                        set.voice = *voice == "1";
                        set.text = rest.first().map(|t| t.to_string()).unwrap_or_default();
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.to_text());
    }

    pub fn to_text(&self) -> String {
        let f = |b: bool| if b { 1 } else { 0 };
        let mut text = format!(
            "enabled\t{}\nvolume\t{}\ntones\t{}\nvoice\t{}\nrate\t{}\nfuel_pct\t{}\ncountdown\t{}\ncount_offset\t{}\n",
            f(self.enabled),
            self.volume,
            f(self.tones),
            f(self.voice),
            self.rate,
            self.fuel_pct,
            f(self.countdown),
            self.count_offset
        );
        for c in Cue::ALL {
            let s = self.cue(c);
            let t: String = s.text.chars().map(|ch| if ch == '\t' || ch == '\n' || ch == '\r' { ' ' } else { ch }).collect();
            text.push_str(&format!("cue\t{}\t{}\t{}\t{}\t{}\n", c.key(), f(s.on), f(s.tone), f(s.voice), t));
        }
        let clean = |s: &str| -> String { s.chars().map(|ch| if ch == '\t' || ch == '\n' || ch == '\r' { ' ' } else { ch }).collect() };
        for c in &self.custom {
            text.push_str(&format!("custom\t{}\t{}\t{}\n", clean(&c.title), clean(&c.text), f(c.tone)));
        }
        text
    }
}

/// Plays tones and speaks. Started lazily on the first sound; silent in tests.
pub struct Player {
    tones: Option<Sender<(Cue, f32)>>,
    #[cfg(windows)]
    voice: Option<(std::process::Child, std::process::ChildStdin)>,
    voice_lang: Option<bool>,
    /// No sound at all (pictures, tests).
    pub muted: bool,
    last_fastest: Option<Instant>,
}

impl Player {
    pub fn new(muted: bool) -> Player {
        Player {
            tones: None,
            #[cfg(windows)]
            voice: None,
            voice_lang: None,
            muted,
            last_fastest: None,
        }
    }

    /// Play the event: its tone and (if wanted) the announcement for the ticker message `msg`.
    pub fn cue(&mut self, set: &SoundSettings, cue: Cue, msg: &str) {
        let s = set.cue(cue);
        if self.muted || !set.enabled || !s.on {
            return;
        }
        // fastest laps come often at the start: at most one every 8 seconds
        if cue == Cue::Fastest {
            if self.last_fastest.is_some_and(|t| t.elapsed() < Duration::from_secs(8)) {
                return;
            }
            self.last_fastest = Some(Instant::now());
        }
        let vol = set.volume as f32 / 100.0;
        if set.tones && s.tone {
            self.play(cue, vol);
        }
        if set.voice && s.voice {
            if let Some(text) = announcement(set, cue, msg) {
                self.say(&text, set.volume, set.rate);
            }
        }
    }

    /// Only the tone of an event (if tones are on).
    pub fn tone(&mut self, set: &SoundSettings, cue: Cue) {
        let s = set.cue(cue);
        if self.muted || !set.enabled || !s.on || !set.tones || !s.tone {
            return;
        }
        self.play(cue, set.volume as f32 / 100.0);
    }

    /// Speak a sentence right now (if spoken announcements are on).
    pub fn speak(&mut self, set: &SoundSettings, text: &str) {
        if self.muted || !set.enabled || !set.voice || text.trim().is_empty() {
            return;
        }
        self.say(text, set.volume, set.rate);
    }

    /// Start the voice ahead of time: the first word then comes without the start-up delay.
    pub fn warm_up(&mut self, set: &SoundSettings) {
        if self.muted || !set.enabled || !set.voice {
            return;
        }
        #[cfg(windows)]
        if self.voice.is_none() {
            self.start_voice();
        }
    }

    fn play(&mut self, cue: Cue, vol: f32) {
        if self.tones.is_none() {
            let (tx, rx) = channel::<(Cue, f32)>();
            let ok = std::thread::Builder::new()
                .name("sound".into())
                .spawn(move || {
                    use rodio::source::{Function, SignalGenerator, Source};
                    // the output device lives in this thread for as long as the app runs
                    let Ok(mut sink) = rodio::DeviceSinkBuilder::open_default_sink() else { return };
                    sink.log_on_drop(false);
                    let rate = std::num::NonZero::new(48_000).unwrap();
                    while let Ok((cue, vol)) = rx.recv() {
                        for (f, start, len) in cue.notes() {
                            let fade = Duration::from_millis((len / 6).clamp(10, 60));
                            let tone = SignalGenerator::new(rate, f, Function::Triangle)
                                .amplify(0.35 * vol)
                                .take_duration(Duration::from_millis(len))
                                .fade_in(Duration::from_millis(8))
                                .fade_out(fade)
                                .delay(Duration::from_millis(start));
                            sink.mixer().add(tone);
                        }
                    }
                })
                .is_ok();
            if ok {
                self.tones = Some(tx);
            }
        }
        if let Some(tx) = &self.tones {
            if tx.send((cue, vol)).is_err() {
                self.tones = None;
            }
        }
    }

    /// Speak a sentence with the Windows voice (in the app's language when such a voice is installed).
    #[cfg(windows)]
    fn say(&mut self, text: &str, volume: u8, rate: i8) {
        use std::io::Write;
        if self.voice.is_none() {
            self.start_voice();
        }
        let german = crate::i18n::is_german();
        let Some((_, stdin)) = self.voice.as_mut() else { return };
        let mut lines = String::new();
        if self.voice_lang != Some(german) {
            lines.push_str(if german { "#LANG de-DE\n" } else { "#LANG en-US\n" });
            self.voice_lang = Some(german);
        }
        lines.push_str(&format!("#VOL {}\n#RATE {}\n", volume.min(100), rate.clamp(-5, 5)));
        let clean: String = text.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        lines.push_str(&clean);
        lines.push('\n');
        if stdin.write_all(lines.as_bytes()).and_then(|_| stdin.flush()).is_err() {
            // the voice stopped; start it again next time
            self.voice = None;
        }
    }

    /// Start the hidden Windows voice (it keeps running and reads one sentence per line).
    #[cfg(windows)]
    fn start_voice(&mut self) {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        {
            const SCRIPT: &str = "[Console]::InputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; \
                $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; \
                while($null -ne ($l=[Console]::In.ReadLine())){ \
                  if($l.StartsWith('#VOL ')){ $s.Volume=[int]$l.Substring(5) } \
                  elseif($l.StartsWith('#RATE ')){ $s.Rate=[int]$l.Substring(6) } \
                  elseif($l.StartsWith('#LANG ')){ try { $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::NotSet,[System.Speech.Synthesis.VoiceAge]::NotSet,0,[System.Globalization.CultureInfo]::new($l.Substring(6))) } catch {} } \
                  else { try { $s.Speak($l) } catch {} } }";
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let child = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
            let Ok(mut child) = child else { return };
            let Some(stdin) = child.stdin.take() else { return };
            self.voice = Some((child, stdin));
            self.voice_lang = None;
        }
        // choose the voice for the language now, so the first sentence is not delayed by it
        let german = crate::i18n::is_german();
        let Some((_, stdin)) = self.voice.as_mut() else { return };
        let lang = if german { "#LANG de-DE\n" } else { "#LANG en-US\n" };
        if stdin.write_all(lang.as_bytes()).and_then(|_| stdin.flush()).is_ok() {
            self.voice_lang = Some(german);
        }
    }

    #[cfg(not(windows))]
    fn say(&mut self, _text: &str, _volume: u8, _rate: i8) {}
}

impl Drop for Player {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some((mut child, _)) = self.voice.take() {
            let _ = child.kill();
        }
    }
}

/// What to play for a ticker message (written in English in the code).
pub fn cue_for(msg: &str) -> Option<Cue> {
    let m = msg.to_lowercase();
    let cue = if m.contains("rain is coming") {
        Cue::RainComing
    } else if m.contains("it's raining") {
        Cue::Rain
    } else if m.contains("rain stopped") {
        Cue::Dry
    } else if m.contains("safety car is out") {
        Cue::SafetyOut
    } else if m.contains("safety car is in") {
        Cue::SafetyIn
    } else if m.starts_with("fastest lap:") {
        Cue::Fastest
    } else if m.contains("wins the knockout") || m.contains("takes the chequered flag – 1st") || (m.contains(" wins ") && m.ends_with('!')) {
        Cue::Winner
    } else if m.contains("time is up") || m.contains("chequered flag – finish") {
        Cue::Flag
    } else if m.contains("knocked out") {
        Cue::KnockedOut
    } else if m.contains("finishes in position") || m.contains("takes the chequered flag after") || m.contains("race ended by race control") {
        Cue::Finish
    } else if m.starts_with("penalty:") || m.contains("stop & go not served") {
        Cue::Penalty
    } else if m.contains("fuel below") {
        Cue::LowFuel
    } else if m.contains("worn out") || m.contains("tyres are getting worn") || m.contains("box for rain tyres") {
        Cue::Warning
    } else {
        return None;
    };
    Some(cue)
}

/// The driver named in a ticker message, and the position if there is one.
pub fn details(msg: &str, cue: Cue) -> (Option<String>, Option<String>) {
    let text = msg.trim_start_matches(|c: char| !c.is_alphanumeric());
    let before = |pat: &str| text.split_once(pat).map(|(a, _)| a.trim().to_string());
    let driver = match cue {
        Cue::Fastest => text.strip_prefix("Fastest lap: ").map(|r| r.rsplit_once(' ').map(|(n, _)| n).unwrap_or(r).to_string()),
        Cue::Winner => {
            if let Some((_, rest)) = text.split_once(" – ") {
                rest.split_once(" wins").map(|(n, _)| n.trim().to_string())
            } else {
                before(" takes the chequered flag").or_else(|| before(" wins "))
            }
        }
        Cue::Finish => before(" finishes").or_else(|| before(" takes the chequered flag")),
        Cue::KnockedOut => before(" is knocked out"),
        Cue::Penalty => text.strip_prefix("Penalty: ").and_then(|r| r.split_once(" – ").map(|(n, _)| n.to_string())),
        Cue::Warning | Cue::LowFuel => before(":"),
        _ => None,
    };
    let pos = text.split_once("position ").map(|(_, p)| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).filter(|p| !p.is_empty());
    (driver, pos)
}

/// What to say: the own text (with `{driver}` and `{pos}` filled in) or the app's own sentence.
pub fn announcement(set: &SoundSettings, cue: Cue, msg: &str) -> Option<String> {
    let own = set.cue(cue).text;
    let (driver, pos) = details(msg, cue);
    if !own.trim().is_empty() {
        return Some(own.replace("{driver}", driver.as_deref().unwrap_or("")).replace("{pos}", pos.as_deref().unwrap_or("")));
    }
    if msg.is_empty() {
        return None;
    }
    let text = msg.trim_start_matches(|c: char| !c.is_alphanumeric()).to_string();
    match cue {
        // the lap time would be read out digit by digit: name only
        Cue::Fastest => Some(crate::i18n::tr(format!("Fastest lap by {}", driver.unwrap_or_default()))),
        _ => Some(crate::i18n::tr(text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_get_the_right_sound() {
        assert_eq!(cue_for("☔ Rain is coming in 20 s!"), Some(Cue::RainComing));
        assert_eq!(cue_for("☔ It's raining! Cars are slower – box for rain tyres."), Some(Cue::Rain));
        assert_eq!(cue_for("☀ The rain stopped – the track is dry again. Box for slicks."), Some(Cue::Dry));
        assert_eq!(cue_for("⚠ Safety car is out – no overtaking! All cars at power 6."), Some(Cue::SafetyOut));
        assert_eq!(cue_for("Fastest lap: Mia 6.437"), Some(Cue::Fastest));
        assert_eq!(cue_for("Leon takes the chequered flag – 1st!"), Some(Cue::Winner));
        assert_eq!(cue_for("Sam finishes in position 2"), Some(Cue::Finish));
        assert_eq!(cue_for("Penalty: Leon – Warning (warning)"), Some(Cue::Penalty));
        assert_eq!(cue_for("Mia: tyres are worn out – box now!"), Some(Cue::Warning));
        assert_eq!(cue_for("Lea: fuel below 10 % – box now!"), Some(Cue::LowFuel));
        assert_eq!(cue_for("Jona started lap 1"), None);
        // every sample message belongs to its own event
        for c in Cue::ALL {
            if !c.sample().is_empty() && c != Cue::Go {
                assert_eq!(cue_for(c.sample()), Some(c), "{c:?}");
            }
        }
    }

    #[test]
    fn own_announcements_are_saved_and_read_back() {
        let mut s = SoundSettings::default();
        s.custom.push(CustomCue { title: "Start soon".into(), text: "Drivers, to your cars!".into(), tone: true });
        s.custom.push(CustomCue { title: "Break\tTime".into(), text: "Line one\nline two".into(), tone: false });
        let back = SoundSettings::parse(&s.to_text());
        assert_eq!(back.custom.len(), 2);
        assert_eq!(back.custom[0], s.custom[0]);
        // tabs and line breaks can't break the file
        assert_eq!(back.custom[1].title, "Break Time");
        assert_eq!(back.custom[1].text, "Line one line two");
        assert!(!back.custom[1].tone);
        // the normal settings are untouched
        assert_eq!(back.volume, s.volume);
        assert!(SoundSettings::parse("nonsense").custom.is_empty());
    }

    #[test]
    fn own_texts_get_the_driver_and_position() {
        let mut s = SoundSettings::default();
        s.cue_mut(Cue::Finish).text = "{driver} is home, place {pos}".into();
        assert_eq!(announcement(&s, Cue::Finish, "Leon finishes in position 2").as_deref(), Some("Leon is home, place 2"));
        s.cue_mut(Cue::LowFuel).text = "Fuel, {driver}!".into();
        assert_eq!(announcement(&s, Cue::LowFuel, "Lea: fuel below 10 % – box now!").as_deref(), Some("Fuel, Lea!"));
        assert_eq!(details("Penalty: Alex – Jump start (5 s stop & go)", Cue::Penalty).0.as_deref(), Some("Alex"));
        assert_eq!(details("Sam is knocked out – Mia wins the knockout!", Cue::Winner).0.as_deref(), Some("Mia"));
        // (the language may be switched by another test at the same time, so only the name is checked)
        assert!(announcement(&SoundSettings::default(), Cue::Fastest, "Fastest lap: Mia Lena 6.437").unwrap().contains("Mia Lena"));
    }
}
