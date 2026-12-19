//! `push4 sim`: a config running on the real engine (p4-sim), in the terminal.
//!
//! Scripted:     push4 sim layout.p4 --script "tap 4; hold 1 300ms; tap 1+3"
//! Interactive:  push4 sim layout.p4      (keys 1-4; see the help line)

use anyhow::{bail, Context, Result};
use p4_sim::{Event, Leds, Report, Sim};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::time::{Duration, Instant};

// ---- describing what the host receives ------------------------------------------------

/// US-layout character for a keyboard usage, unshifted and shifted.
fn ascii(usage: u8, shift: bool) -> Option<char> {
    const ROW: &[(u8, char, char)] = &[
        (0x1E, '1', '!'),
        (0x1F, '2', '@'),
        (0x20, '3', '#'),
        (0x21, '4', '$'),
        (0x22, '5', '%'),
        (0x23, '6', '^'),
        (0x24, '7', '&'),
        (0x25, '8', '*'),
        (0x26, '9', '('),
        (0x27, '0', ')'),
        (0x28, '\n', '\n'),
        (0x2B, '\t', '\t'),
        (0x2C, ' ', ' '),
        (0x2D, '-', '_'),
        (0x2E, '=', '+'),
        (0x2F, '[', '{'),
        (0x30, ']', '}'),
        (0x31, '\\', '|'),
        (0x33, ';', ':'),
        (0x34, '\'', '"'),
        (0x35, '`', '~'),
        (0x36, ',', '<'),
        (0x37, '.', '>'),
        (0x38, '/', '?'),
    ];
    if (0x04..=0x1D).contains(&usage) {
        let c = (b'a' + usage - 0x04) as char;
        return Some(if shift { c.to_ascii_uppercase() } else { c });
    }
    ROW.iter().find(|(u, ..)| *u == usage).map(|&(_, n, s)| if shift { s } else { n })
}

/// Turns reports into readable lines, merging typed characters into one `typed "..."`.
#[derive(Default)]
pub struct Log {
    pub lines: Vec<(u64, String)>,
    typing: Option<(u64, String)>,
    mouse_buttons: u8,
}

impl Log {
    pub fn push(&mut self, e: &Event) {
        match &e.report {
            Report::Keyboard { mods, keys } => {
                let shift_only = mods & !0x22 == 0;
                let key = keys[0];
                if key != 0 && keys[1] == 0 && shift_only {
                    if let Some(c) = ascii(key, mods & 0x22 != 0) {
                        let t = self.typing.get_or_insert((e.ms, String::new()));
                        t.1.push(c);
                        return;
                    }
                }
                if key == 0 && *mods == 0 {
                    if self.typing.is_none() {
                        self.line(e.ms, "keys up".into());
                    }
                    return;
                }
                let names: Vec<String> =
                    keys.iter().filter(|k| **k != 0).map(|k| p4_lang::shortcut_name(*mods, *k)).collect();
                let s = if names.is_empty() { p4_lang::shortcut_name(*mods, 0) } else { names.join(" + ") };
                self.line(e.ms, format!("key {s}"));
            }
            Report::Consumer(0) => self.line(e.ms, "media up".into()),
            Report::Consumer(u) => {
                let n = p4_lang::media_name(*u).map_or(format!("{u:#06x}"), str::to_string);
                self.line(e.ms, format!("media {n}"));
            }
            Report::Mouse { buttons, dx, dy, wheel } => {
                let mut parts = Vec::new();
                if *buttons != self.mouse_buttons {
                    let names: Vec<&str> = [(1, "left"), (2, "right"), (4, "middle")]
                        .iter()
                        .filter(|(b, _)| buttons & b != 0)
                        .map(|(_, n)| *n)
                        .collect();
                    parts.push(if names.is_empty() {
                        "buttons up".to_string()
                    } else {
                        format!("click {}", names.join("+"))
                    });
                    self.mouse_buttons = *buttons;
                }
                if *dx != 0 || *dy != 0 {
                    parts.push(format!("move {dx},{dy}"));
                }
                if *wheel != 0 {
                    parts.push(format!("scroll {wheel}"));
                }
                if !parts.is_empty() {
                    self.line(e.ms, format!("mouse {}", parts.join(", ")));
                }
            }
            Report::Midi { status, data1, data2 } => {
                self.line(e.ms, format!("midi {}", p4_lang::midi_text(*status, *data1, *data2)))
            }
            Report::Bootloader => self.line(e.ms, "reboots into the bootloader".into()),
        }
    }

    pub fn note(&mut self, ms: u64, s: String) {
        self.line(ms, s);
    }

    fn line(&mut self, ms: u64, s: String) {
        self.flush();
        // collapse repeats (mouse moves while held) into "×N"
        if let Some((_, last)) = self.lines.last_mut() {
            let base = last.split(" ×").next().unwrap_or(last).to_string();
            if base == s && (s.starts_with("mouse move") || s.starts_with("mouse scroll")) {
                let n: u32 =
                    last.rsplit(" ×").next().and_then(|n| n.parse().ok()).filter(|_| last.contains(" ×")).unwrap_or(1);
                *last = format!("{s} ×{}", n + 1);
                return;
            }
        }
        self.lines.push((ms, s));
    }

    /// Every line, including text still being typed, without ending the typing run.
    pub fn view(&self) -> Vec<(u64, String)> {
        let mut v = self.lines.clone();
        if let Some((ms, t)) = &self.typing {
            v.push((*ms, format!("typed {t:?}")));
        }
        v
    }

    pub fn flush(&mut self) {
        if let Some((ms, t)) = self.typing.take() {
            self.lines.push((ms, format!("typed {t:?}")));
        }
    }
}

// ---- LEDs ------------------------------------------------------------------------------

/// The engine's values are what the LEDs get; LEDs look much brighter than the same
/// numbers on a screen, so brighten with a gamma curve to show what you'd see.
fn shown(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| ((v as f32 / 255.0).powf(1.0 / 2.2) * 255.0).round() as u8)
}

fn led_row(leds: &Leds, color: bool, width: usize) -> String {
    leds.iter()
        .map(|c| {
            if color {
                let [r, g, b] = shown(*c);
                format!("\x1b[38;2;{r};{g};{b}m{}\x1b[0m", "█".repeat(width))
            } else {
                format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---- scripts ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub enum Step {
    Tap(u8),
    Hold(u8, u64),
    Press(u8),
    Release(u8),
    Wait(u64),
}

const TAP_MS: u64 = 50;
const GAP_MS: u64 = 100;

fn keys_mask(s: &str) -> Result<u8> {
    s.split('+').try_fold(0u8, |m, k| {
        let n: u8 = k
            .trim()
            .trim_start_matches('k')
            .parse()
            .ok()
            .filter(|n| (1..=4).contains(n))
            .with_context(|| format!("`{k}` isn't a key (1-4 or k1-k4)"))?;
        Ok(m | 1 << (n - 1))
    })
}

fn duration_ms(s: &str) -> Result<u64> {
    let bad = || format!("`{s}` isn't a duration like 300ms or 2s");
    if let Some(n) = s.strip_suffix("ms") {
        return n.parse().ok().with_context(bad);
    }
    if let Some(n) = s.strip_suffix('s') {
        return n.parse::<f64>().ok().map(|v| (v * 1000.0).round() as u64).with_context(bad);
    }
    bail!(bad())
}

/// `tap 4; hold 1 300ms; press 2; wait 1s; release 2; tap 1+3`
pub fn parse_script(src: &str) -> Result<Vec<Step>> {
    src.split([';', '\n', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|s| {
            let w: Vec<&str> = s.split_whitespace().collect();
            Ok(match w.as_slice() {
                ["tap", k] => Step::Tap(keys_mask(k)?),
                ["hold", k, d] => Step::Hold(keys_mask(k)?, duration_ms(d)?),
                ["press", k] => Step::Press(keys_mask(k)?),
                ["release", k] => Step::Release(keys_mask(k)?),
                ["wait", d] => Step::Wait(duration_ms(d)?),
                _ => bail!(
                    "can't read `{s}`: use tap K, hold K DURATION, press K, release K, wait DURATION (K = 1-4, or 1+3)"
                ),
            })
        })
        .collect()
}

fn layer_label(names: &[String], i: u8) -> String {
    names.get(i as usize).map_or(format!("{i}"), |n| format!("{i} ({n})"))
}

/// Run steps and return the timeline as text.
pub fn run_script(blob: &[u8], names: &[String], steps: &[Step], color: bool) -> Result<String> {
    let mut sim = Sim::new(blob).map_err(anyhow::Error::msg)?;
    let mut log = Log::default();
    let mut layer = sim.layer();
    let mut advance = |sim: &mut Sim, log: &mut Log, ms: u64| {
        for _ in 0..ms.div_ceil(p4_sim::TICK_MS as u64) {
            for e in sim.tick() {
                log.push(&e);
            }
            if sim.layer() != layer {
                layer = sim.layer();
                log.note(sim.ms(), format!("layer → {}", layer_label(names, layer)));
            }
        }
    };
    advance(&mut sim, &mut log, 20);
    let mut out =
        format!("{:>8}  layer {}   {}\n", "start", layer_label(names, sim.layer()), led_row(&sim.leds(), color, 2));
    for step in steps {
        log.flush();
        let from = log.lines.len();
        let t0 = sim.ms();
        match *step {
            Step::Tap(k) => {
                sim.set_keys(sim.keys() | k);
                advance(&mut sim, &mut log, TAP_MS);
                sim.set_keys(sim.keys() & !k);
                advance(&mut sim, &mut log, GAP_MS);
            }
            Step::Hold(k, d) => {
                sim.set_keys(sim.keys() | k);
                advance(&mut sim, &mut log, d);
                sim.set_keys(sim.keys() & !k);
                advance(&mut sim, &mut log, GAP_MS);
            }
            Step::Press(k) => {
                sim.set_keys(sim.keys() | k);
                advance(&mut sim, &mut log, 5);
            }
            Step::Release(k) => {
                sim.set_keys(sim.keys() & !k);
                advance(&mut sim, &mut log, 5);
            }
            Step::Wait(d) => advance(&mut sim, &mut log, d),
        }
        log.flush();
        out += &format!("{:>6}ms  {}\n", t0, step_name(step));
        for (ms, l) in &log.lines[from..] {
            out += &format!("{:>8}  {l}  (+{}ms)\n", "", ms - t0);
        }
        out += &format!("{:>8}  {}\n", "", led_row(&sim.leds(), color, 2));
    }
    Ok(out)
}

fn step_name(s: &Step) -> String {
    let keys = |m: u8| (0..4).filter(|i| m & 1 << i != 0).map(|i| format!("k{}", i + 1)).collect::<Vec<_>>().join("+");
    match *s {
        Step::Tap(k) => format!("tap {}", keys(k)),
        Step::Hold(k, d) => format!("hold {} {d}ms", keys(k)),
        Step::Press(k) => format!("press {}", keys(k)),
        Step::Release(k) => format!("release {}", keys(k)),
        Step::Wait(d) => format!("wait {d}ms"),
    }
}

// ---- interactive ----------------------------------------------------------------------

pub fn interactive(path: &Path, load: &dyn Fn(&Path) -> Result<Vec<u8>>) -> Result<()> {
    use crossterm::event::{self, Event as TermEvent, KeyCode, KeyEventKind, KeyModifiers};
    use crossterm::{cursor, execute, terminal};

    if !std::io::stdout().is_terminal() {
        bail!("the interactive simulator needs a terminal; use --script for a timeline");
    }
    let src_names = |p: &Path| std::fs::read_to_string(p).map(|s| p4_lang::layer_names(&s)).unwrap_or_default();
    let mut blob = load(path)?;
    let mut names = src_names(path);
    let mut sim = Sim::new(&blob).map_err(anyhow::Error::msg)?;

    // Real press/release events need the kitty keyboard protocol (kitty, WezTerm,
    // Ghostty, foot...). Elsewhere a key press is a short tap and shift+key toggles a hold.
    let releases = terminal::supports_keyboard_enhancement().unwrap_or(false);
    let mut out = std::io::stdout();
    terminal::enable_raw_mode()?;
    execute!(out, terminal::EnterAlternateScreen, cursor::Hide)?;
    if releases {
        execute!(
            out,
            event::PushKeyboardEnhancementFlags(
                event::KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                    | event::KeyboardEnhancementFlags::REPORT_EVENT_TYPES
            )
        )?;
    }

    let result = (|| -> Result<()> {
        let mut log = Log::default();
        let mut status = String::new();
        let mut layer = sim.layer();
        let mut held: u8 = 0; // keys held down (real holds or toggled)
        let mut taps: [Option<u64>; 4] = [None; 4]; // tap releases at this sim time
        let start = Instant::now();
        let mut sim_offset = 0u64; // sim ms at `start`, reset on reload
        let mut last_draw = Instant::now() - Duration::from_secs(1);
        loop {
            // input
            while event::poll(Duration::from_millis(0))? {
                if let TermEvent::Key(k) = event::read()? {
                    let digit = match k.code {
                        KeyCode::Char(c @ '1'..='4') => Some((c as u8 - b'1', false)),
                        KeyCode::Char(c) => "!@#$".find(c).map(|i| (i as u8, true)),
                        _ => None,
                    };
                    match (digit, k.kind) {
                        (Some((i, _)), KeyEventKind::Press) if releases => held |= 1 << i,
                        (Some((i, _)), KeyEventKind::Release) if releases => held &= !(1 << i),
                        (Some((i, true)), KeyEventKind::Press) => held ^= 1 << i,
                        (Some((i, false)), KeyEventKind::Press) => taps[i as usize] = Some(sim.ms() + TAP_MS),
                        (None, KeyEventKind::Press) => match k.code {
                            KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
                            KeyCode::Char('r') => match load(path) {
                                Ok(b) => {
                                    blob = b;
                                    names = src_names(path);
                                    drop(sim);
                                    sim = Sim::new(&blob).map_err(anyhow::Error::msg)?;
                                    sim_offset = start.elapsed().as_millis() as u64;
                                    (held, taps, layer, log) = (0, [None; 4], sim.layer(), Log::default());
                                    status = "reloaded".into();
                                }
                                Err(e) => status = format!("{e:#} (see the terminal after quitting for details)"),
                            },
                            KeyCode::Char('c') => log = Log::default(),
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
            // time
            let target = start.elapsed().as_millis() as u64 - sim_offset;
            while sim.ms() < target {
                let tapping = taps.iter().enumerate().fold(0u8, |m, (i, t)| match t {
                    Some(until) if sim.ms() < *until => m | 1 << i,
                    _ => m,
                });
                for t in taps.iter_mut() {
                    if matches!(t, Some(until) if sim.ms() >= *until) {
                        *t = None;
                    }
                }
                sim.set_keys(held | tapping);
                for e in sim.tick() {
                    log.push(&e);
                }
                if sim.layer() != layer {
                    layer = sim.layer();
                    log.note(sim.ms(), format!("layer → {}", layer_label(&names, layer)));
                }
            }
            // draw at ~30 fps (LED effects animate even when nothing else happens)
            if last_draw.elapsed() >= Duration::from_millis(33) {
                draw(&mut out, path, &names, &sim, &log, &status, releases)?;
                last_draw = Instant::now();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    })();

    if releases {
        let _ = execute!(out, event::PopKeyboardEnhancementFlags);
    }
    let _ = execute!(out, cursor::Show, terminal::LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
    result
}

fn draw(
    out: &mut impl Write,
    path: &Path,
    names: &[String],
    sim: &Sim,
    log: &Log,
    status: &str,
    releases: bool,
) -> Result<()> {
    use crossterm::{cursor, queue, terminal};
    let (_, rows) = terminal::size().unwrap_or((80, 24));
    queue!(out, cursor::MoveTo(0, 0), terminal::Clear(terminal::ClearType::All))?;
    let mut lines = vec![
        format!("Push-4 simulator  {}   {:.1}s", path.display(), sim.ms() as f64 / 1000.0),
        format!("layer {}", layer_label(names, sim.layer())),
        String::new(),
    ];
    let row = led_row(&sim.leds(), true, 6);
    lines.push(format!("  {row}"));
    lines.push(format!("  {row}"));
    let held: String = (0..4)
        .map(|i| if sim.keys() & 1 << i != 0 { format!("  [{}]  ", i + 1) } else { format!("   {}   ", i + 1) })
        .collect();
    lines.push(format!("  {held}"));
    lines.push(String::new());
    lines.push("the computer receives:".into());
    let room = (rows as usize).saturating_sub(lines.len() + 3).max(1);
    for (ms, l) in log.view().iter().rev().take(room).rev() {
        lines.push(format!("  {:>7.2}s  {l}", *ms as f64 / 1000.0));
    }
    while lines.len() + 2 < rows as usize {
        lines.push(String::new());
    }
    lines.push(status.to_string());
    lines.push(if releases {
        "hold 1-4 like the real keys · r reload the file · c clear · q quit".into()
    } else {
        "1-4 tap · shift+1-4 hold/release (your terminal can't report key releases) · r reload · c clear · q quit"
            .into()
    });
    for (i, l) in lines.iter().enumerate() {
        queue!(out, cursor::MoveTo(0, i as u16), crossterm::style::Print(l))?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_parse() {
        assert_eq!(
            parse_script("tap 4; hold k1+k3 300ms\npress 2, wait 1.5s; release 2 # done").unwrap_err().to_string(),
            "can't read `release 2 # done`: use tap K, hold K DURATION, press K, release K, wait DURATION (K = 1-4, or 1+3)"
        );
        assert_eq!(
            parse_script("tap 4; hold k1+k3 300ms\npress 2, wait 1.5s; release 2").unwrap(),
            [Step::Tap(8), Step::Hold(5, 300), Step::Press(2), Step::Wait(1500), Step::Release(2)]
        );
        assert!(parse_script("tap 5").unwrap_err().to_string().contains("isn't a key"));
    }

    fn timeline(src: &str, script: &str) -> String {
        let blob = p4_lang::compile_blob(src).unwrap();
        run_script(&blob, &p4_lang::layer_names(src), &parse_script(script).unwrap(), false).unwrap()
    }

    #[test]
    fn default_layout_timeline() {
        let t = timeline(p4_lang::DEFAULT_SOURCE, "tap 2; tap 4; tap 4; tap 1");
        assert!(t.contains("media play_pause"), "{t}");
        assert!(t.contains("layer → 2 (edit)"), "{t}");
        assert!(t.contains("key cmd+c"), "{t}");
    }

    #[test]
    fn demo_types_merge_and_combo_fires() {
        let t = timeline(p4_lang::DEMO_SOURCE, "tap 4; hold 2 1s; tap 1+3");
        assert!(t.contains("typed \"hello world\""), "{t}");
        assert!(t.contains("media mute"), "{t}");
    }

    #[test]
    fn viewing_the_log_mid_typing_keeps_one_line() {
        let blob = p4_lang::compile_blob(p4_lang::DEMO_SOURCE).unwrap();
        let mut sim = Sim::new(&blob).unwrap();
        let mut log = Log::default();
        sim.set_keys(8);
        sim.run(50);
        sim.set_keys(0);
        sim.run(100); // -> typing layer
        sim.set_keys(1);
        sim.run(50);
        sim.set_keys(0);
        for _ in 0..40 {
            for e in sim.tick() {
                log.push(&e);
            }
            let _ = log.view(); // what each frame does
        }
        let typed: Vec<String> = log.view().into_iter().map(|(_, l)| l).filter(|l| l.starts_with("typed")).collect();
        assert_eq!(typed, ["typed \"push4 \""]);
    }

    #[test]
    fn mouse_repeats_collapse() {
        let t = timeline(p4_lang::DEMO_SOURCE, "tap 4; tap 4; tap 4; hold 3 200ms");
        assert!(t.contains("mouse move 0,-6 ×"), "{t}");
    }
}
