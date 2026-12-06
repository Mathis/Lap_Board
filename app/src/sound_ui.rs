//! The app's side of sound: notice new events (ticker messages, start lights,
//! low fuel) and play them. The settings are on the Announcements page.

use super::*;
use crate::sound::{cue_for, Cue};
use std::time::Duration;

impl App {
    /// Called every frame: new ticker messages, the start lights and low fuel make sounds.
    pub(crate) fn sound_tick(&mut self) {
        // ---- low fuel: one message per car when it drops below the limit (again after refuelling)
        self.fuel_tick();
        // ---- new messages in the race ticker
        let n = self.race_log.len();
        let from = match &self.sound_last {
            _ if !self.sound_ready => n,
            None => 0,
            Some(last) => self.race_log.iter().rposition(|m| m == last).map(|k| k + 1).unwrap_or(0),
        };
        let fresh: Vec<String> = self.race_log[from.min(n)..].iter().rev().take(4).rev().cloned().collect();
        self.sound_last = self.race_log.last().cloned();
        self.sound_ready = true;
        for m in fresh {
            if let Some(cue) = cue_for(&m) {
                self.sound.cue(&self.sound_set, cue, &m);
            }
        }
        // ---- start lights: a beep for every red light, a long high tone when they go out,
        // and (if wanted) the spoken countdown "5, 4, 3, 2, 1 – go!" in time with the lights
        let st = self.race.status.start;
        let lit = if (2..=6).contains(&st) { st - 1 } else { 0 };
        let now = Instant::now();
        let spoken = self.sound_set.countdown && self.sound_set.voice && self.sound_set.enabled;
        let off = self.sound_set.count_offset as i64;
        if spoken && !self.countdown.warm {
            // start the voice before the first race, so "5" is not late
            self.countdown.warm = true;
            self.sound.warm_up(&self.sound_set);
        }
        if lit > self.sound_lights {
            if spoken {
                self.sound.tone(&self.sound_set, Cue::Light);
                self.countdown.light_on(self.sound_lights, lit, now, off);
            } else {
                self.sound.cue(&self.sound_set, Cue::Light, "");
            }
        } else if self.sound_lights >= 5 && lit == 0 {
            // lights out and the track runs: the session screen shows a big "GO!"
            if matches!(st, 0 | 7) {
                self.start_go = Some(now);
            }
            if spoken {
                self.sound.tone(&self.sound_set, Cue::Go);
                let go = crate::sound::announcement(&self.sound_set, Cue::Go, "Go!").unwrap_or_else(|| tr("Go!"));
                self.countdown.go(now, off, go);
            } else {
                self.sound.cue(&self.sound_set, Cue::Go, "Go!");
            }
        } else if lit == 0 && self.sound_lights > 0 {
            // the start was broken off (false start, reset): say nothing more
            self.countdown.abort();
        }
        self.sound_lights = lit;
        for item in self.countdown.due(now) {
            match item {
                Item::Say(text) => self.sound.speak(&self.sound_set, &text),
                Item::Tone(cue) => {
                    let mut s = self.sound_set.clone();
                    s.tones = true;
                    s.cue_mut(cue).on = true;
                    s.cue_mut(cue).tone = true;
                    self.sound.tone(&s, cue);
                }
            }
        }
    }

    /// "▶ Try" on the Announcements page: lights at the measured pace, voice with the set timing.
    pub(crate) fn try_countdown(&mut self) {
        let mut s = self.sound_set.clone();
        s.enabled = true;
        s.voice = true;
        self.sound.warm_up(&s);
        let go = crate::sound::announcement(&s, Cue::Go, "Go!").unwrap_or_else(|| tr("Go!"));
        // the voice needs a moment to start the first time
        let start = Instant::now() + Duration::from_millis(if self.countdown.warm { 400 } else { 1500 });
        self.countdown.warm = true;
        self.countdown.rehearse(start, self.sound_set.count_offset as i64, go);
    }
}

/// Something the countdown does at a set moment.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Item {
    Say(String),
    Tone(Cue),
}

/// The spoken start countdown: light 1 → "5", … light 5 → "1", lights out → "Go!".
/// The voice can be moved earlier or later than the lights (slider on the
/// Announcements page): later is simply waited for; earlier is done by
/// predicting the next light from the pace of the lights before.
#[derive(Debug)]
pub(crate) struct Countdown {
    /// When each light of the current start came on.
    times: Vec<Instant>,
    /// Number for light 1..=5 already planned.
    planned: [bool; 6],
    plan: Vec<(Instant, Item)>,
    /// Time between two lights, learned from the Control Unit (ms).
    pub pace_ms: u64,
    /// The voice was started ahead of time.
    pub warm: bool,
}

impl Default for Countdown {
    fn default() -> Self {
        Countdown { times: Vec::new(), planned: [false; 6], plan: Vec::new(), pace_ms: 1000, warm: false }
    }
}

fn number(light: u8) -> String {
    (6 - light.clamp(1, 5)).to_string()
}

impl Countdown {
    /// Something is planned (the window must be redrawn often for exact timing).
    pub fn busy(&self) -> bool {
        !self.plan.is_empty()
    }

    fn add(&mut self, light: u8, at: Instant) {
        let k = light as usize;
        if k < self.planned.len() && !self.planned[k] {
            self.planned[k] = true;
            self.plan.push((at, Item::Say(number(light))));
        }
    }

    /// Light(s) `before+1 ..= lit` came on at `now`.
    pub fn light_on(&mut self, before: u8, lit: u8, now: Instant, off: i64) {
        if before == 0 {
            self.times.clear();
            self.planned = [false; 6];
            self.plan.clear();
        }
        for _ in before..lit {
            self.times.push(now);
        }
        // learn the pace of the lights (several lights at once say nothing about it)
        if let [.., a, b] = self.times[..] {
            let ms = b.duration_since(a).as_millis() as u64;
            if (300..=3000).contains(&ms) {
                self.pace_ms = ms;
            }
        }
        if off >= 0 {
            self.add(lit, now + Duration::from_millis(off as u64));
        } else {
            self.plan_ahead(lit, now, off);
        }
    }

    /// Voice earlier than the lights: plan the numbers of this light and all following ones
    /// from the pace of the lights (moved again with every light, as the pace becomes known).
    /// A number that would be due more than half a light ago is left out, so the voice stays
    /// in step with the lights instead of piling numbers up.
    fn plan_ahead(&mut self, lit: u8, now: Instant, off: i64) {
        let pace = self.pace_ms as i64;
        for j in lit..=5u8 {
            let k = j as usize;
            let text = number(j);
            let pending = self.plan.iter().position(|(_, i)| *i == Item::Say(text.clone()));
            if self.planned[k] && pending.is_none() {
                continue; // already said
            }
            let rel = (j - lit) as i64 * pace + off;
            if rel < -(pace / 2) {
                if let Some(p) = pending {
                    self.plan.remove(p);
                }
                self.planned[k] = true;
                continue;
            }
            let at = now + Duration::from_millis(rel.max(0) as u64);
            match pending {
                Some(p) => self.plan[p].0 = at,
                None => {
                    self.planned[k] = true;
                    self.plan.push((at, Item::Say(text)));
                }
            }
        }
    }

    /// The lights went out.
    pub fn go(&mut self, now: Instant, off: i64, text: String) {
        // lights out comes at a random moment: it can't be said early
        self.plan.push((now + Duration::from_millis(off.max(0) as u64), Item::Say(text)));
    }

    pub fn abort(&mut self) {
        self.plan.clear();
        self.times.clear();
        self.planned = [false; 6];
    }

    /// Everything due by `now`, in order.
    pub fn due(&mut self, now: Instant) -> Vec<Item> {
        self.plan.sort_by_key(|p| p.0);
        let n = self.plan.iter().take_while(|p| p.0 <= now).count();
        self.plan.drain(..n).map(|p| p.1).collect()
    }

    /// A pretend start: the light tones at the learned pace and the voice with offset `off`,
    /// just like a real start from the Control Unit.
    pub fn rehearse(&mut self, start: Instant, off: i64, go: String) {
        self.abort();
        let pace = Duration::from_millis(self.pace_ms);
        for k in 1..=5u8 {
            let t = start + pace * (k as u32 - 1);
            self.plan.push((t, Item::Tone(Cue::Light)));
            if off >= 0 {
                self.plan.push((t + Duration::from_millis(off as u64), Item::Say(number(k))));
            }
        }
        // earlier: planned at the first light, exactly as at a real start
        if off < 0 {
            self.plan_ahead(1, start, off);
        }
        let out = start + pace * 5;
        self.plan.push((out, Item::Tone(Cue::Go)));
        self.plan.push((out + Duration::from_millis(off.max(0) as u64), Item::Say(go)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(items: Vec<Item>) -> Vec<String> {
        items.into_iter().filter_map(|i| if let Item::Say(s) = i { Some(s) } else { None }).collect()
    }

    #[test]
    fn countdown_on_time() {
        let mut c = Countdown::default();
        let t0 = Instant::now();
        let ms = |m: u64| t0 + Duration::from_millis(m);
        for k in 1..=5u8 {
            c.light_on(k - 1, k, ms((k as u64 - 1) * 800), 0);
            assert_eq!(said(c.due(ms((k as u64 - 1) * 800))), vec![number(k)]);
        }
        assert_eq!(c.pace_ms, 800);
        c.go(ms(5000), 0, "Go!".into());
        assert_eq!(said(c.due(ms(5000))), vec!["Go!".to_string()]);
        assert!(!c.busy());
    }

    #[test]
    fn countdown_earlier_and_later() {
        let t0 = Instant::now();
        let ms = |m: u64| t0 + Duration::from_millis(m);
        // 300 ms earlier: after two lights the pace is known, "3" comes 300 ms before light 3
        let mut c = Countdown::default();
        c.light_on(0, 1, ms(0), -300);
        assert_eq!(said(c.due(ms(0))), vec!["5"]);
        assert_eq!(said(c.due(ms(700))), vec!["4"]); // expected light 2 at 1000
        c.light_on(1, 2, ms(1000), -300);
        assert!(said(c.due(ms(1000))).is_empty());
        assert_eq!(said(c.due(ms(1700))), vec!["3"]);
        c.light_on(2, 3, ms(2000), -300);
        assert!(said(c.due(ms(2000))).is_empty());
        assert_eq!(said(c.due(ms(2700))), vec!["2"]);
        // a whole second earlier (the app sees each light about a second late): every number
        // comes one light ahead, "5" is left out because it is already past
        let mut c = Countdown::default();
        c.light_on(0, 1, ms(0), -1000);
        assert_eq!(said(c.due(ms(0))), vec!["4"]);
        c.light_on(1, 2, ms(1000), -1000);
        assert_eq!(said(c.due(ms(1000))), vec!["3"]);
        c.light_on(2, 3, ms(2000), -1000);
        assert_eq!(said(c.due(ms(2000))), vec!["2"]);
        c.light_on(3, 4, ms(3000), -1000);
        assert_eq!(said(c.due(ms(3000))), vec!["1"]);
        c.light_on(4, 5, ms(4000), -1000);
        assert!(said(c.due(ms(4000))).is_empty());
        // two seconds earlier with a learned pace of 800 ms
        let mut c = Countdown { pace_ms: 800, ..Countdown::default() };
        c.light_on(0, 1, ms(0), -2000);
        assert_eq!(said(c.due(ms(0))), vec!["3"], "two and a half lights ahead: 5 and 4 are past");
        // the rehearsal plans the same way
        let mut c = Countdown::default();
        c.rehearse(ms(0), -1000, "Go!".into());
        assert_eq!(said(c.due(ms(0))), vec!["4"]);
        // 400 ms later
        let mut c = Countdown::default();
        c.light_on(0, 1, ms(0), 400);
        assert!(said(c.due(ms(399))).is_empty());
        assert_eq!(said(c.due(ms(400))), vec!["5"]);
        // a broken-off start says nothing more
        c.light_on(1, 2, ms(1000), 400);
        c.abort();
        assert!(said(c.due(ms(5000))).is_empty());
    }
}

impl App {
    /// Put "X: fuel below 10 % – box now!" in the ticker when a car runs low (only when the track counts fuel).
    fn fuel_tick(&mut self) {
        let fuel_on = self.demo.is_some() || (self.race.has_status && self.race.status.mode & protocol::MODE_FUEL != 0);
        let limit = self.sound_set.fuel_pct.clamp(1, 50) as f32;
        for i in 0..6 {
            let c = &self.race.cars[i];
            if !fuel_on || !c.active || c.crossings.is_empty() || c.finished {
                self.fuel_warned[i] = false;
                continue;
            }
            let pct = c.fuel as f32 / 15.0 * 100.0;
            if pct < limit && !self.fuel_warned[i] {
                self.fuel_warned[i] = true;
                let msg = format!("{}: fuel below {} % – box now!", c.name, limit as u32);
                self.race_log.push(msg.clone());
                self.push_log(msg);
            } else if pct >= limit + 10.0 {
                self.fuel_warned[i] = false;
            }
        }
    }

    /// Loudspeaker button in the header: opens the Announcements page.
    pub(crate) fn sound_button(&mut self, ui: &mut egui::Ui) {
        let (icon, col) = if self.sound_set.enabled { ("🔊", TEXT) } else { ("🔇", DIM) };
        if ui
            .add(egui::Button::new(RichText::new(icon).size(15.0).color(col)).fill(Color32::from_rgb(36, 40, 52)).min_size(Vec2::new(30.0, 22.0)))
            .on_hover_text(tr("Sounds and announcements"))
            .clicked()
        {
            self.page = Page::Announce;
        }
    }
}
