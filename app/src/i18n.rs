//! English / German. Every text is written in English in the code and
//! translated where it is shown: `tr("Race")` gives "Rennen" in German.
//! Texts with numbers or names in them are matched against templates with
//! `{}` placeholders, e.g. "{} finishes in position {}".

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static GERMAN: AtomicBool = AtomicBool::new(false);

pub fn is_german() -> bool {
    GERMAN.load(Ordering::Relaxed)
}

pub fn set_german(on: bool) {
    GERMAN.store(on, Ordering::Relaxed);
    CACHE.with(|c| c.borrow_mut().clear());
}

fn file() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(std::path::PathBuf::from(base).join("LapBoard").join("language.txt"))
}

/// Load the saved language (English if none was chosen yet).
pub fn load() {
    let de = file().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| t.trim() == "de").unwrap_or(false);
    set_german(de);
}

pub fn save() {
    let Some(path) = file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, if is_german() { "de" } else { "en" });
}

/// Exact texts and templates (with `{}`), English → German.
struct Table {
    exact: HashMap<&'static str, &'static str>,
    /// (English parts between the placeholders, German template), most specific first.
    templates: Vec<(Vec<&'static str>, &'static str)>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let mut exact = HashMap::new();
        let mut templates = Vec::new();
        for &(en, de) in crate::i18n_de::DE {
            if en.contains("{}") {
                let parts: Vec<&'static str> = en.split("{}").collect();
                templates.push((parts, de));
            } else {
                exact.insert(en, de);
            }
        }
        // Templates with more fixed text are tried first.
        templates.sort_by_key(|(parts, _)| std::cmp::Reverse(parts.iter().map(|p| p.len()).sum::<usize>()));
        Table { exact, templates }
    })
}

thread_local! {
    static CACHE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// The text in the chosen language.
pub fn tr<S: AsRef<str>>(s: S) -> String {
    let s = s.as_ref();
    if !is_german() || s.is_empty() {
        return s.to_string();
    }
    if let Some(hit) = CACHE.with(|c| c.borrow().get(s).cloned()) {
        return hit;
    }
    let out = translate(s, 0);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 20_000 {
            c.clear();
        }
        c.insert(s.to_string(), out.clone());
    });
    out
}

/// A text with `{}` filled in from `args`, in the chosen language (for building texts in code).
#[allow(dead_code)]
pub fn trf(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let caps: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    if is_german() {
        if let Some((_, de)) = table().templates.iter().find(|(parts, _)| parts.join("{}") == template) {
            return fill(de, &caps);
        }
    }
    fill(template, &caps)
}

fn translate(s: &str, depth: u8) -> String {
    let t = table();
    if let Some(de) = t.exact.get(s) {
        return de.to_string();
    }
    // Keep leading symbols and spaces (icons) and translate the rest.
    let trimmed = s.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '"' && c != '(' && c != '+' && c != '−' && c != '-');
    if trimmed.len() != s.len() && !trimmed.is_empty() {
        let lead = &s[..s.len() - trimmed.len()];
        if let Some(de) = t.exact.get(trimmed) {
            return format!("{lead}{de}");
        }
        if depth < 3 {
            let inner = translate(trimmed, depth + 1);
            if inner != trimmed {
                return format!("{lead}{inner}");
            }
        }
    }
    if depth >= 3 {
        return s.to_string();
    }
    for (parts, de) in &t.templates {
        if let Some(caps) = match_template(s, parts) {
            // A placeholder may be empty only if German leaves it out (the plural "s").
            let used = used_placeholders(de, caps.len());
            if caps.iter().enumerate().any(|(k, c)| c.is_empty() && used[k]) {
                continue;
            }
            let caps: Vec<String> = caps.iter().map(|c| translate(c, depth + 1)).collect();
            return fill(de, &caps);
        }
    }
    s.to_string()
}

/// Match `s` against the English parts; returns the pieces in the gaps.
fn match_template<'a>(s: &'a str, parts: &[&str]) -> Option<Vec<&'a str>> {
    let first = parts.first()?;
    let last = parts.last()?;
    if !s.starts_with(first) || s.len() < first.len() + last.len() || !s.ends_with(last) {
        return None;
    }
    let mut caps = Vec::new();
    let mut pos = first.len();
    let end = s.len() - last.len();
    for (k, part) in parts.iter().enumerate().skip(1) {
        if k == parts.len() - 1 {
            if pos > end {
                return None;
            }
            caps.push(&s[pos..end]);
        } else {
            if part.is_empty() {
                return None;
            }
            let found = s[pos..end].find(part)?;
            caps.push(&s[pos..pos + found]);
            pos += found + part.len();
        }
    }
    Some(caps)
}

/// Which of the `n` placeholders a German template uses.
fn used_placeholders(de: &str, n: usize) -> Vec<bool> {
    let mut used = vec![false; n];
    let mut next = 0;
    let mut rest = de;
    while let Some(k) = rest.find('{') {
        let after = &rest[k + 1..];
        let Some(close) = after.find('}') else { break };
        let inside = &after[..close];
        let idx = if inside.is_empty() {
            next += 1;
            next - 1
        } else {
            inside.parse::<usize>().unwrap_or(usize::MAX)
        };
        if idx < n {
            used[idx] = true;
        }
        rest = &after[close + 1..];
    }
    used
}

/// Fill a German template: `{}` in order, or `{0}`, `{1}` … to change the order.
fn fill(de: &str, caps: &[String]) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut rest = de;
    while let Some(k) = rest.find('{') {
        out.push_str(&rest[..k]);
        let after = &rest[k + 1..];
        if let Some(close) = after.find('}') {
            let inside = &after[..close];
            let idx = if inside.is_empty() {
                let i = next;
                next += 1;
                Some(i)
            } else {
                inside.parse::<usize>().ok()
            };
            match idx.and_then(|i| caps.get(i)) {
                Some(c) => out.push_str(c),
                None => {
                    out.push('{');
                    out.push_str(inside);
                    out.push('}');
                }
            }
            rest = &after[close + 1..];
        } else {
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_texts_and_templates() {
        set_german(true);
        assert_eq!(tr("Race"), "Rennen");
        assert_eq!(tr("🏁 End race now"), "🏁 Rennen jetzt beenden");
        assert_eq!(tr("Leon finishes in position 2"), "Leon kommt auf Platz 2 ins Ziel");
        assert_eq!(tr("Mia"), "Mia", "names stay as they are");
        assert_eq!(trf("{} laps", &[&12]), "12 Runden");
        set_german(false);
        assert_eq!(tr("Race"), "Race");
    }

    #[test]
    fn every_template_has_its_placeholders() {
        let mut seen = std::collections::HashSet::new();
        for &(en, de) in crate::i18n_de::DE {
            assert!(seen.insert(en), "listed twice: {en:?}");
            let n_en = en.matches("{}").count();
            // placeholders are "{}" or "{0}", "{1}" …; words in braces like {driver} are plain text
            let n_de = de
                .match_indices('{')
                .filter(|(k, _)| de[k + 1..].split('}').next().is_some_and(|inside| inside.chars().all(|c| c.is_ascii_digit())))
                .count();
            // German may leave out a placeholder (e.g. the plural "s"), never add one.
            assert!(n_de <= n_en, "placeholders differ: {en:?} → {de:?}");
            if n_en > 0 {
                assert!(n_de > 0, "German text lost all placeholders: {en:?}");
            }
            assert!(!fill(de, &vec!["x".to_string(); n_en]).contains("{}"), "bad placeholder in {de:?}");
        }
    }
}
