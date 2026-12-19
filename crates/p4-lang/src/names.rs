//! Names the language knows: keyboard keys (HID usages), modifiers, media keys.

use p4_blob::mods;

pub fn modifier(name: &str) -> Option<u8> {
    Some(match name {
        "cmd" | "command" | "gui" | "win" | "meta" | "super" => mods::GUI,
        "ctrl" | "control" => mods::CTRL,
        "alt" | "opt" | "option" => mods::ALT,
        "shift" => mods::SHIFT,
        "rcmd" | "rgui" => mods::RGUI,
        "rctrl" => mods::RCTRL,
        "ralt" | "ropt" => mods::RALT,
        "rshift" => mods::RSHIFT,
        _ => return None,
    })
}

/// Named keys with their HID keyboard usage.
const KEYS: &[(&str, u8)] = &[
    ("enter", 0x28),
    ("return", 0x28),
    ("esc", 0x29),
    ("escape", 0x29),
    ("backspace", 0x2A),
    ("tab", 0x2B),
    ("space", 0x2C),
    ("minus", 0x2D),
    ("equal", 0x2E),
    ("lbracket", 0x2F),
    ("rbracket", 0x30),
    ("backslash", 0x31),
    ("semicolon", 0x33),
    ("quote", 0x34),
    ("grave", 0x35),
    ("comma", 0x36),
    ("period", 0x37),
    ("dot", 0x37),
    ("slash", 0x38),
    ("capslock", 0x39),
    ("printscreen", 0x46),
    ("scrolllock", 0x47),
    ("pause", 0x48),
    ("insert", 0x49),
    ("home", 0x4A),
    ("pageup", 0x4B),
    ("delete", 0x4C),
    ("end", 0x4D),
    ("pagedown", 0x4E),
    ("right", 0x4F),
    ("left", 0x50),
    ("down", 0x51),
    ("up", 0x52),
];

/// The named keys (with their aliases), for editors and docs.
pub fn named_keys() -> &'static [(&'static str, u8)] {
    KEYS
}

pub fn key(name: &str) -> Option<u8> {
    let b = name.as_bytes();
    if b.len() == 1 && b[0].is_ascii_lowercase() {
        return Some(0x04 + (b[0] - b'a'));
    }
    if b.len() == 1 && b[0].is_ascii_digit() {
        return Some(if b[0] == b'0' { 0x27 } else { 0x1E + (b[0] - b'1') });
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return match n {
            1..=12 => Some(0x3A + n - 1),
            13..=24 => Some(0x68 + n - 13),
            _ => None,
        };
    }
    KEYS.iter().find(|(k, _)| *k == name).map(|(_, u)| *u)
}

/// Consumer-page usages for `media NAME`.
pub const MEDIA: &[(&str, u16)] = &[
    ("play_pause", 0xCD),
    ("play", 0xCD),
    ("pause", 0xCD),
    ("next", 0xB5),
    ("prev", 0xB6),
    ("previous", 0xB6),
    ("stop", 0xB7),
    ("eject", 0xB8),
    ("fast_forward", 0xB3),
    ("rewind", 0xB4),
    ("mute", 0xE2),
    ("volume_up", 0xE9),
    ("volume_down", 0xEA),
    ("brightness_up", 0x6F),
    ("brightness_down", 0x70),
];

pub fn media(name: &str) -> Option<u16> {
    MEDIA.iter().find(|(k, _)| *k == name).map(|(_, u)| *u)
}

/// Every key and modifier name, for suggestions.
pub fn key_names() -> Vec<String> {
    let mut v: Vec<String> = KEYS.iter().map(|(k, _)| k.to_string()).collect();
    v.extend(["cmd", "ctrl", "alt", "opt", "shift", "rcmd", "rctrl", "ralt", "rshift"].map(String::from));
    v.extend((1..=24).map(|n| format!("f{n}")));
    v
}

/// Words people reach for instead of a shortcut.
pub fn shortcut_hint(word: &str) -> Option<&'static str> {
    Some(match word {
        "copy" => "cmd+c",
        "paste" => "cmd+v",
        "cut" => "cmd+x",
        "undo" => "cmd+z",
        "redo" => "cmd+shift+z",
        "save" => "cmd+s",
        "selectall" | "select_all" => "cmd+a",
        "find" => "cmd+f",
        "spotlight" => "cmd+space",
        "screenshot" => "cmd+shift+4",
        "lock" => "ctrl+cmd+q",
        _ => return None,
    })
}

/// Edit distance where swapping two neighbouring letters counts as one edit.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = (a[i - 1] != b[j - 1]) as usize;
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// The closest candidate, if it's close enough to be a likely typo.
pub fn suggest<'a, I: IntoIterator<Item = &'a str>>(word: &str, candidates: I) -> Option<String> {
    let limit = (word.len() / 3).max(1);
    candidates
        .into_iter()
        .map(|c| (distance(word, c), c))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c.to_string())
}

/// The name `.p4` uses for a HID keyboard usage (the first, if several).
pub fn key_name(usage: u8) -> Option<String> {
    match usage {
        0x04..=0x1D => Some(((b'a' + usage - 0x04) as char).to_string()),
        0x1E..=0x26 => Some(((b'1' + usage - 0x1E) as char).to_string()),
        0x27 => Some("0".into()),
        0x3A..=0x45 => Some(format!("f{}", usage - 0x3A + 1)),
        0x68..=0x73 => Some(format!("f{}", usage - 0x68 + 13)),
        _ => KEYS.iter().find(|(_, u)| *u == usage).map(|(k, _)| k.to_string()),
    }
}

/// A modifier byte and key as `.p4` writes them, e.g. `ctrl+cmd+q`.
pub fn shortcut_name(mods: u8, usage: u8) -> String {
    const ORDER: [(u8, &str); 8] = [
        (mods::CTRL, "ctrl"),
        (mods::ALT, "alt"),
        (mods::SHIFT, "shift"),
        (mods::GUI, "cmd"),
        (mods::RCTRL, "rctrl"),
        (mods::RALT, "ralt"),
        (mods::RSHIFT, "rshift"),
        (mods::RGUI, "rcmd"),
    ];
    let mut parts: Vec<String> = ORDER.iter().filter(|(b, _)| mods & b != 0).map(|(_, n)| n.to_string()).collect();
    if usage != 0 {
        parts.push(key_name(usage).unwrap_or_else(|| format!("{usage:#04x}")));
    }
    parts.join("+")
}

/// The `.p4` name of a consumer usage, e.g. `play_pause`.
pub fn media_name(usage: u16) -> Option<&'static str> {
    MEDIA.iter().find(|(_, u)| *u == usage).map(|(k, _)| *k)
}

/// A MIDI note name: a letter `c`-`b`, then `s` for sharp or `b` for flat, then the
/// octave, with `c4` = 60 (middle C): `c4`, `fs3`, `bb2`, `g9`. `#` can't be used, it
/// starts a colour or a comment.
pub fn midi_note(name: &str) -> Option<u8> {
    let b = name.as_bytes();
    let pitch = match b.first()? {
        b'c' => 0,
        b'd' => 2,
        b'e' => 4,
        b'f' => 5,
        b'g' => 7,
        b'a' => 9,
        b'b' => 11,
        _ => return None,
    };
    let (shift, rest) = match b.get(1) {
        Some(b's') => (1, &name[2..]),
        Some(b'b') => (-1, &name[2..]),
        _ => (0, &name[1..]),
    };
    if rest.is_empty() || rest.len() > 1 || !rest.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = (rest.parse::<i32>().ok()? + 1) * 12 + pitch + shift;
    u8::try_from(n).ok().filter(|&n| n <= 127)
}

/// MIDI note number to a name `midi_note` reads back: sharps, not flats.
pub fn midi_note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["c", "cs", "d", "ds", "e", "f", "fs", "g", "gs", "a", "as", "b"];
    match (n / 12).checked_sub(1) {
        Some(octave) => format!("{}{octave}", NAMES[n as usize % 12]),
        None => n.to_string(), // octave -1 has no name to write
    }
}

/// A MIDI channel message in `.p4` words, for the simulator: `note c4 on 100 ch 1`.
pub fn midi_text(status: u8, data1: u8, data2: u8) -> String {
    let ch = (status & 0x0F) + 1;
    match status & 0xF0 {
        0x90 if data2 > 0 => format!("note {} on, velocity {data2}, channel {ch}", midi_note_name(data1)),
        0x80 | 0x90 => format!("note {} off, channel {ch}", midi_note_name(data1)),
        0xB0 => format!("cc {data1} = {data2}, channel {ch}"),
        0xC0 => format!("program {data1}, channel {ch}"),
        _ => format!("{status:#04x} {data1} {data2}"),
    }
}
