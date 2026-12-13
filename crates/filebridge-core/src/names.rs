use super::*;
use unicode_normalization::UnicodeNormalization;

fn key(s: &str) -> String {
    s.nfc().collect::<String>().to_uppercase().to_lowercase()
}
fn truncate(s: &str, n: usize) -> String {
    let mut bytes = 0;
    s.chars()
        .take_while(|c| {
            bytes += c.len_utf8();
            bytes <= n
        })
        .collect()
}
fn with_suffix(s: &str, suffix: &str) -> String {
    let (base, ext) = match s.rfind('.') {
        Some(i) if i > 0 && s.len() - i <= 30 => s.split_at(i),
        _ => (s, ""),
    };
    format!(
        "{}{}{}",
        truncate(base, 240 - suffix.len() - ext.len()),
        suffix,
        ext
    )
}
pub fn clean(s: &str) -> String {
    let mut v = s
        .trim_end_matches([' ', '.'])
        .replace(|c: char| c.is_control() || "<>:\"/\\|?*".contains(c), "_");
    if v.is_empty() {
        v.push('_')
    }
    let base = v.split('.').next().unwrap().trim_end().to_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        base.strip_prefix(p)
            .is_some_and(|x| x.chars().count() == 1 && "123456789¹²³".contains(x))
    }) {
        v.insert(0, '_');
    }
    with_suffix(&v, "").trim_end_matches([' ', '.']).to_owned()
}
pub fn valid(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && path.split('/').count() <= 128
        && path.split('/').all(|s| !s.is_empty() && clean(s) == s)
}
pub fn suggest(entries: &mut [Entry]) {
    let mut used = HashSet::new();
    let mut dirs = HashMap::new();
    let mut suffixes = HashMap::new();
    let mut order: Vec<_> = (0..entries.len()).collect();
    order.sort_by_key(|i| {
        let e = &entries[*i];
        (
            e.original.matches('/').count(),
            clean(leaf(&e.original)) != leaf(&e.original),
            !e.dir,
        )
    });
    for i in order {
        let e = &mut entries[i];
        if e.blocked {
            continue;
        }
        let (parent, base) = split(&e.original);
        let prefix = dirs
            .get(parent)
            .map(|p: &String| format!("{p}/"))
            .unwrap_or_default();
        let name = clean(base);
        let mut candidate = format!("{prefix}{name}");
        let n = suffixes.entry(key(&candidate)).or_insert(1usize);
        while !used.insert(key(&candidate)) {
            candidate = format!("{}{}", prefix, with_suffix(&name, &format!(" ({n})")));
            *n += 1;
        }
        if e.dir {
            dirs.insert(e.original.clone(), candidate.clone());
        }
        if e.original != candidate {
            e.notes.push(
                if *n > 1 {
                    "Name conflict"
                } else {
                    "Rename for compatibility"
                }
                .into(),
            );
        }
        if candidate.encode_utf16().count() > 220 {
            e.notes
                .push("Long path · shorten a name or use a shallow destination".into());
        }
        e.name = candidate;
    }
}
pub fn split(s: &str) -> (&str, &str) {
    s.rsplit_once('/').unwrap_or(("", s))
}
pub fn leaf(s: &str) -> &str {
    split(s).1
}
pub fn validate(items: &[Entry], choices: &[Choice]) -> Result<()> {
    ensure!(
        items.len() == choices.len(),
        "Selection has changed. Scan again."
    );
    let mut used = HashSet::new();
    let mut folders = HashSet::new();
    folders.insert("");
    for (e, c) in items.iter().zip(choices) {
        if !c.keep {
            continue;
        }
        ensure!(
            !e.blocked && valid(&c.name),
            "Invalid selection or name: {}",
            c.name
        );
        ensure!(used.insert(key(&c.name)), "Conflicting names: {}", c.name);
        if e.dir {
            folders.insert(c.name.as_str());
        }
    }
    for c in choices.iter().filter(|c| c.keep) {
        ensure!(
            folders.contains(split(&c.name).0),
            "Missing parent folder for {}",
            c.name
        );
    }
    ensure!(!used.is_empty(), "Select something to save.");
    Ok(())
}
