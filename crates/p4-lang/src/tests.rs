use super::*;
use p4_blob::{layer_op, Binding, Op};

fn err(src: &str) -> Vec<Diag> {
    compile(src).expect_err("should not compile")
}

/// The one error expected, with its message and help.
fn one_err(src: &str) -> Diag {
    let d = err(src);
    assert_eq!(d.len(), 1, "expected one error, got {d:#?}");
    d.into_iter().next().unwrap()
}

fn layer_src(keys: &str) -> String {
    format!("layer main color #0050ff {{\n{keys}\n}}\nlayer other color #ff0000 {{ k1 a }}\n")
}

fn key(src_keys: &str, k: usize) -> Binding {
    compile(&layer_src(src_keys)).unwrap().layers[0].keys[k].clone().expect("bound")
}

// ---- the examples are the spec ------------------------------------------------------

/// The 275 bytes the board shipped with, read back from it before the language existed.
const SHIPPED_DEFAULT: &str = "5034010413017ef928a0000a0050ff0100000d2a00021e0050ff000072007c008600980000ff3c0100002a0a00021e00ff3c0000a500af00b9009800ffc80001002a210000021effc8000000c700d500e3009800b400ff01001e002a00021eb400ff0000f100ff000d01980004b600000500016c0070000004cd000001780070000004b500000182007000000c0000000afa0afa0a640d00028c0000009000000004ea000001a10070000004e2000001ab0070000004e9000001b500700000010806000208060001bf00c30000010819000208190001cd00d1000001081d0002081d0001db00df000001082c0002082c0001e900ed0000010a2100020a210001f700fb00000109140002091400010501090100";

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn examples_compile() {
    let midi = include_str!("../../../examples/midi.p4");
    for (name, src) in [("default.p4", DEFAULT_SOURCE), ("demo.p4", DEMO_SOURCE), ("midi.p4", midi)] {
        compile(src).unwrap_or_else(|d| panic!("{}", render(&d, name, src, false)));
    }
}

#[test]
fn default_p4_compiles_to_the_shipped_bytes() {
    assert_eq!(hex(&compile_blob(DEFAULT_SOURCE).unwrap()), SHIPPED_DEFAULT);
}

#[test]
fn generated_c_files_are_up_to_date() {
    for (path, text) in generated_c_files() {
        let on_disk = std::fs::read_to_string(firmware_dir().join(path)).unwrap_or_default();
        assert!(on_disk == text, "firmware/{path} is stale: run `cargo run -p p4-lang --bin gen-header`");
    }
}

// ---- actions --------------------------------------------------------------------------

#[test]
fn shortcuts_combine_modifiers() {
    assert_eq!(
        key("k1 ctrl+cmd+q", 0),
        Binding::Simple {
            press: vec![Op::KeyDown { mods: 0x09, usage: 0x14 }],
            release: vec![Op::KeyUp { mods: 0x09, usage: 0x14 }],
            repeat_ticks: 0
        }
    );
    let Binding::Simple { press, .. } = key("k1 cmd+shift+4", 0) else { panic!() };
    assert_eq!(press, vec![Op::KeyDown { mods: 0x0A, usage: 0x21 }]);
    let Binding::Simple { press, .. } = key("k1 f13", 0) else { panic!() };
    assert_eq!(press, vec![Op::KeyDown { mods: 0, usage: 0x68 }]);
}

#[test]
fn macros_tap_keys_and_split_long_waits() {
    let Binding::Simple { press, release, .. } =
        key("k1 { cmd+a  wait 2s  media mute  mouse click right  type \"ok\\n\" }", 0)
    else {
        panic!()
    };
    assert_eq!(
        press,
        vec![
            Op::KeyTap { mods: 0x08, usage: 0x04 },
            Op::Wait(250),
            Op::Wait(150),
            Op::MediaDown(0xE2),
            Op::MediaUp,
            Op::MouseDown(2),
            Op::MouseUp(2),
            Op::Type(b"ok\n".to_vec()),
        ]
    );
    assert!(release.is_empty());
    assert_eq!(key("k1 macro { a }", 0), key("k1 { a }", 0));
}

#[test]
fn layer_actions_resolve_names() {
    let cfg =
        compile(&layer_src("k1 layer while other\nk2 layer to other\nk3 layer toggle main\nk4 layer prev")).unwrap();
    let k = &cfg.layers[0].keys;
    assert_eq!(
        k[0],
        Some(Binding::Simple {
            press: vec![Op::Layer { op: layer_op::PUSH, layer: 1 }],
            release: vec![Op::Layer { op: layer_op::POP, layer: 1 }],
            repeat_ticks: 0
        })
    );
    assert!(
        matches!(&k[1], Some(Binding::Simple { press, .. }) if press == &vec![Op::Layer { op: layer_op::TO, layer: 1 }])
    );
    assert!(
        matches!(&k[2], Some(Binding::Simple { press, .. }) if press == &vec![Op::Layer { op: layer_op::TOGGLE, layer: 0 }])
    );
    assert!(
        matches!(&k[3], Some(Binding::Simple { press, .. }) if press == &vec![Op::Layer { op: layer_op::PREV, layer: 0 }])
    );
}

#[test]
fn defaults_fill_in_what_is_left_out() {
    let cfg = compile("layer only { k2 media mute }").unwrap();
    assert_eq!((cfg.tapping_term_ticks, cfg.combo_term_ticks, cfg.brightness), (40, 10, 160));
    assert!(cfg.layers[0].keys[0].is_none());
    assert_eq!(cfg.layers[0].color, p4_blob::Rgb(255, 255, 255));
}

#[test]
fn brightness_accepts_percentages() {
    let cfg = compile("device { brightness 63% }\nlayer a { k1 a }").unwrap();
    assert_eq!(cfg.brightness, 160);
}

// ---- errors ---------------------------------------------------------------------------

#[test]
fn unknown_key_suggests_the_shortcut() {
    let d = one_err(&layer_src("k1 cmd+copy"));
    assert_eq!(d.message, "unknown key `copy`");
    assert_eq!(d.help.as_deref(), Some("did you mean `cmd+c`?"));
}

#[test]
fn typo_in_a_key_name_gets_a_suggestion() {
    let d = one_err(&layer_src("k1 cmd+shift+entr"));
    assert_eq!(d.help.as_deref(), Some("did you mean `cmd+shift+enter`?"));
}

#[test]
fn media_word_without_media_is_explained() {
    let d = one_err(&layer_src("k1 mute"));
    assert_eq!(d.help.as_deref(), Some("for a media key write `media mute`"));
}

#[test]
fn unknown_layer_suggests_a_close_name() {
    let d = one_err(&layer_src("k1 layer to othr"));
    assert_eq!(d.message, "no layer named `othr`");
    assert_eq!(d.help.as_deref(), Some("did you mean `other`?"));
}

#[test]
fn durations_must_fit_the_tick() {
    let d = one_err(&layer_src("k1 { wait 12ms }"));
    assert!(d.message.contains("multiple of 5 ms"), "{d:?}");
    let d = one_err("device { tapping_term 212ms }\nlayer a { k1 a }");
    assert_eq!(d.help.as_deref(), Some("the engine runs every 5 ms; try 210ms"));
    let d = one_err("device { tapping_term 200 }\nlayer a { k1 a }");
    assert_eq!(d.message, "missing unit");
}

#[test]
fn two_keys_in_one_shortcut_point_at_both() {
    let d = one_err(&layer_src("k1 cmd+c+v"));
    assert_eq!(d.message, "a shortcut presses one key plus modifiers");
    assert_eq!(d.notes.len(), 1);
}

#[test]
fn extra_tokens_after_an_action_suggest_a_macro() {
    let d = one_err(&layer_src("k1 cmd+c cmd+v"));
    assert!(d.message.starts_with("unexpected `cmd` after k1's action"), "{d:?}");
    assert_eq!(d.help.as_deref(), Some("put several actions in `{ ... }` to make a macro"));
}

#[test]
fn tap_needs_hold() {
    let d = one_err(&layer_src("k4 tap layer next"));
    assert!(d.message.contains("`hold`"), "{d:?}");
}

#[test]
fn unknown_effect_suggests() {
    let d = one_err("layer a idle breath(2s) { k1 a }");
    assert_eq!(d.help.as_deref(), Some("did you mean `breathe`?"));
}

#[test]
fn unknown_colour_suggests_palette_name() {
    let d = one_err("palette { ocean #0050ff }\nlayer a color ocaen { k1 a }");
    assert_eq!(d.help.as_deref(), Some("did you mean `ocean`?"));
}

#[test]
fn several_errors_are_reported_together() {
    let d = err(&layer_src("k1 cmd+copy\nk2 media mutee\nk3 layer to nowhere"));
    assert_eq!(d.len(), 3, "{d:#?}");
}

#[test]
fn parse_errors_recover_at_the_next_key() {
    let d = err(&layer_src("k1 media\nk2 cmd+copy"));
    assert_eq!(d.len(), 2, "{d:#?}");
}

#[test]
fn unterminated_string() {
    let d = one_err(&layer_src("k1 type \"hello"));
    assert_eq!(d.message, "unterminated string");
}

#[test]
fn too_large_config_is_a_clear_error() {
    let long = "x".repeat(250);
    let keys: String = (1..=4).map(|k| format!("k{k} type \"{long}{k}\"\n")).collect();
    let src = format!("layer a {{ {keys} }}\nlayer b {{ {} }}", keys.replace("x", "y"));
    let d = one_err(&src);
    assert!(d.message.starts_with("config is ") && d.message.contains("at most 508"), "{d:?}");
}

#[test]
fn render_underlines_the_error() {
    let src = layer_src("k1 cmd+copy");
    let out = render(&compile(&src).unwrap_err(), "layout.p4", &src, false);
    assert!(out.contains("unknown key `copy`"), "{out}");
    assert!(out.contains("layout.p4:2:8"), "{out}");
    assert!(out.contains("did you mean `cmd+c`?"), "{out}");
}

#[test]
fn readme_examples_compile() {
    let readme = std::fs::read_to_string(firmware_dir().join("../README.md")).unwrap();
    let blocks: Vec<&str> = readme.split("```p4\n").skip(1).map(|b| b.split("```").next().unwrap()).collect();
    assert!(!blocks.is_empty(), "no ```p4 blocks in README.md");
    for b in blocks {
        compile(b).unwrap_or_else(|d| panic!("README example doesn't compile:\n{}", render(&d, "README.md", b, false)));
    }
}

#[test]
fn names_round_trip_for_display() {
    assert_eq!(shortcut_name(0x09, 0x14), "ctrl+cmd+q");
    assert_eq!(shortcut_name(0x0A, 0x21), "shift+cmd+4");
    assert_eq!(shortcut_name(0x02, 0), "shift");
    assert_eq!(shortcut_name(0, 0x68), "f13");
    assert_eq!(shortcut_name(0, 0x28), "enter");
    assert_eq!(media_name(0xCD), Some("play_pause"));
    for name in names::key_names() {
        if let Some(u) = names::key(&name) {
            assert_eq!(names::key(&key_name(u).unwrap()), Some(u), "{name}");
        }
    }
    assert_eq!(layer_names(DEFAULT_SOURCE), ["media", "volume", "edit", "system"]);
}

/// Words the parser, the lowering pass and the name tables accept: match arms
/// (`"word" =>`, `"word" |`), `at_word("word")`, `== "word"`, and table entries
/// (`("word", 0x..)`). Read from the source, so a new word can't be forgotten.
/// `shortcut_hint` is left out: its words (`copy`, `undo`, ...) are mistakes it
/// suggests a fix for, and the editor shouldn't make them look valid.
fn language_words() -> std::collections::BTreeSet<String> {
    let names = include_str!("names.rs");
    let hint = names.find("pub fn shortcut_hint").expect("shortcut_hint moved");
    let hint_end = hint + names[hint..].find("\n}\n").expect("end of shortcut_hint");
    let names = format!("{}{}", &names[..hint], &names[hint_end..]);
    let mut words = std::collections::BTreeSet::new();
    for src in [include_str!("parser.rs"), include_str!("lower.rs"), names.as_str()] {
        for (i, _) in src.match_indices('"') {
            let rest = &src[i + 1..];
            let len = rest.bytes().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_').count();
            if len == 0 || rest.as_bytes().get(len) != Some(&b'"') {
                continue;
            }
            let (before, after) = (src[..i].trim_end(), rest[len + 1..].trim_start());
            if after.starts_with("=>")
                || after.starts_with('|')
                || before.ends_with("at_word(")
                || before.ends_with("==")
                || (before.ends_with('(') && after.starts_with(", 0x"))
            {
                words.insert(rest[..len].to_string());
            }
        }
    }
    words
}

/// editors/vim/syntax/p4.vim highlights every word of the language.
#[test]
fn vim_syntax_knows_every_word() {
    let vim = include_str!("../../../editors/vim/syntax/p4.vim");
    let mut listed = std::collections::HashSet::new();
    for line in vim.lines().map(str::trim_start) {
        if let Some(rest) = line.strip_prefix("syntax keyword ") {
            // `syntax keyword GROUP word word ... [option=value]`
            listed.extend(rest.split_whitespace().skip(1).take_while(|w| !w.contains('=')));
        } else if line.starts_with("syntax match ") {
            // words matched by pattern, written `\<word\>`
            for part in line.split("\\<").skip(1) {
                if let Some(word) = part.split("\\>").next() {
                    listed.insert(word);
                }
            }
        }
    }
    let words = language_words();
    for sample in ["device", "tapping_term", "rainbow", "dim", "keydown", "k4", "cmd", "pagedown", "volume_up"] {
        assert!(words.contains(sample), "language_words() missed `{sample}`: the extraction broke");
    }
    let missing: Vec<_> = words.iter().filter(|w| !listed.contains(w.as_str())).collect();
    assert!(missing.is_empty(), "editors/vim/syntax/p4.vim doesn't highlight: {missing:?}");
}

/// The VS Code TextMate grammar highlights every word of the language.
#[test]
fn vscode_grammar_knows_every_word() {
    let grammar = include_str!("../../../editors/vscode/syntaxes/p4.tmLanguage.json");
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let contains = |word: &str| {
        grammar.match_indices(word).any(|(i, _)| {
            let before = grammar[..i].chars().next_back();
            let after = grammar[i + word.len()..].chars().next();
            !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
        })
    };
    let words = language_words();
    let missing: Vec<_> = words.iter().filter(|w| !contains(w)).collect();
    assert!(missing.is_empty(), "editors/vscode/syntaxes/p4.tmLanguage.json doesn't highlight: {missing:?}");
}

fn html_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// Complete configs on the website are real configs: compile every marked block.
#[test]
fn website_p4_examples_compile() {
    let mut found = 0;
    for (page, html) in [
        ("docs/index.html", include_str!("../../../docs/index.html")),
        ("docs/how-it-works.html", include_str!("../../../docs/how-it-works.html")),
    ] {
        for (marker, _) in html.match_indices("data-p4-example=") {
            let open_end = marker + html[marker..].find('>').expect("pre open tag ends");
            let rest = &html[open_end + 1..];
            let code = if rest.starts_with("<code>") {
                let start = rest.find("<code>").unwrap() + "<code>".len();
                let end = rest.find("</code>").expect("closing code tag");
                &rest[start..end]
            } else {
                let end = rest.find("</pre>").expect("closing pre tag");
                &rest[..end]
            };
            let source = html_unescape(code);
            crate::compile(&source).unwrap_or_else(|diags| {
                let rendered = crate::render(&diags, page, &source, false);
                panic!("{page}: a marked .p4 example does not compile:\n{rendered}");
            });
            found += 1;
        }
    }
    assert!(found >= 3, "expected the website's complete .p4 examples, found {found}");
}

/// Relative links, anchors and assets in the static site exist.
#[test]
fn website_links_and_anchors_resolve() {
    let pages = [
        ("docs/index.html", include_str!("../../../docs/index.html")),
        ("docs/how-it-works.html", include_str!("../../../docs/how-it-works.html")),
    ];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut checked = 0;
    for (page, html) in pages {
        let dir = root.join(page).parent().unwrap().to_path_buf();
        let mut cursor = html;
        while let Some(at) = cursor.find("href=\"").or_else(|| cursor.find("src=\"")) {
            let attr = &cursor[at..];
            let value_start = attr.find('"').unwrap() + 1;
            let value_end = value_start + attr[value_start..].find('"').unwrap();
            let value = &attr[value_start..value_end];
            // Advance past the end of whichever attribute came first.
            let href_at = cursor.find("href=\"");
            let src_at = cursor.find("src=\"");
            let advance = match (href_at, src_at) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => unreachable!(),
            };
            cursor = &cursor[advance + value_end + 1..];
            if value.starts_with("http://")
                || value.starts_with("https://")
                || value.starts_with("mailto:")
                || value.starts_with("data:")
                || value.starts_with('#')
            {
                if let Some(frag) = value.strip_prefix('#') {
                    assert!(html.contains(&format!("id=\"{frag}\"")), "{page}: broken same-page anchor #{frag}");
                }
                continue;
            }
            let (path, frag) = value.split_once('#').map_or((value, ""), |(p, f)| (p, f));
            let target = if path.is_empty() { dir.join(page) } else { dir.join(path) };
            assert!(target.exists(), "{page}: link target {value} does not exist");
            if !frag.is_empty() && target.extension().is_some_and(|e| e == "html") {
                let target_html = std::fs::read_to_string(&target).unwrap();
                assert!(target_html.contains(&format!("id=\"{frag}\"")), "{page}: {value} points at missing id={frag}");
            }
            checked += 1;
        }
    }
    assert!(checked > 20, "link check found only {checked} local links; did the scanner break?");
}

/// Every word of the language has completion/hover documentation in `docs.rs`.
#[test]
fn every_language_word_has_editor_docs() {
    let words = language_words();
    for sample in ["device", "tapping_term", "rainbow", "dim", "keydown", "k4", "cmd", "pagedown", "volume_up"] {
        assert!(words.contains(sample), "language_words() missed `{sample}`: the extraction broke");
    }
    let missing: Vec<_> = words.iter().filter(|w| crate::docs::any_doc(w).is_none()).collect();
    assert!(missing.is_empty(), "crates/p4-lang/src/docs.rs has no documentation for: {missing:?}");
}

// ---- MIDI ------------------------------------------------------------------------------

fn midi(status: u8, data1: u8, data2: u8) -> Op {
    Op::Midi { status, data1, data2 }
}

#[test]
fn midi_notes_play_while_held_and_tap_in_macros() {
    let src = "  k1 midi note c4\n  k2 midi note 61 velocity 90 channel 2\n  k3 { midi note bb2  midi note fs9 }\n  k4 midi note g9 repeat 50ms";
    let held = |k| match key(src, k) {
        Binding::Simple { press, release, repeat_ticks } => (press, release, repeat_ticks),
        b => panic!("{b:?}"),
    };
    assert_eq!(held(0), (vec![midi(0x90, 60, 100)], vec![midi(0x80, 60, 0)], 0));
    assert_eq!(held(1), (vec![midi(0x91, 61, 90)], vec![midi(0x81, 61, 0)], 0));
    assert_eq!(
        held(2).0,
        [midi(0x90, 46, 100), midi(0x80, 46, 0), midi(0x90, 126, 100), midi(0x80, 126, 0)],
        "a note in a macro is tapped"
    );
    assert_eq!(held(3), (vec![midi(0x90, 127, 100), midi(0x80, 127, 0)], vec![], 10), "a repeated note is tapped");
}

#[test]
fn midi_control_and_program_changes_send_once() {
    let src =
        "  k1 midi cc 64 127\n  k2 midi program 5 channel 16\n  k3 tap midi cc 64 127 | hold midi cc 64 0 channel 3";
    assert_eq!(key(src, 0), Binding::Simple { press: vec![midi(0xB0, 64, 127)], release: vec![], repeat_ticks: 0 });
    assert_eq!(key(src, 1), Binding::Simple { press: vec![midi(0xCF, 5, 0)], release: vec![], repeat_ticks: 0 });
    let Binding::TapHold { tap_press, hold_press, .. } = key(src, 2) else { panic!() };
    assert_eq!((tap_press, hold_press), (vec![midi(0xB0, 64, 127)], vec![midi(0xB2, 64, 0)]));
}

#[test]
fn midi_note_names() {
    use crate::names::{midi_note, midi_note_name};
    for (name, n) in
        [("c4", 60), ("cs4", 61), ("db4", 61), ("a4", 69), ("bb3", 58), ("b3", 59), ("c0", 12), ("g9", 127)]
    {
        assert_eq!(midi_note(name), Some(n), "{name}");
    }
    for bad in ["h4", "c", "c10", "gs9", "a9", "cx4", "c#4", "4"] {
        assert_eq!(midi_note(bad), None, "{bad}");
    }
    for n in 12..=127 {
        assert_eq!(midi_note(&midi_note_name(n)), Some(n));
    }
    assert_eq!(midi_note_name(5), "5");
}

#[test]
fn midi_errors_point_at_the_value() {
    let src = layer_src("  k1 midi note c4 velocity 0");
    let d = one_err(&src);
    assert_eq!((d.message.as_str(), &src[d.span.clone()]), ("a velocity is 1 to 127", "0"));
    let src = layer_src("  k1 midi cc 64 128");
    let d = one_err(&src);
    assert_eq!((d.message.as_str(), &src[d.span.clone()]), ("a controller value is 0 to 127", "128"));
    let src = layer_src("  k1 midi program 1 channel 17");
    assert_eq!(&src[one_err(&src).span], "17");
    let src = layer_src("  k1 midi program 1 velocity 3");
    assert_eq!(one_err(&src).message, "only notes have a velocity");
    let d = one_err(&layer_src("  k1 midi note h4"));
    assert_eq!(d.message, "unknown note `h4`");
    assert!(d.help.unwrap().contains("`c4` (middle C, 60)"));
    let d = one_err(&layer_src("  k1 midi chord c4"));
    assert_eq!(d.message, "unknown MIDI message `chord`");
}
