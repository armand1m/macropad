//! The `.p4` language: one readable file describing the Push-4's layers, colours,
//! LED effects and key actions, compiled to the `p4_blob::Config` the firmware runs.
//!
//! ```text
//! layer media color #0050ff idle breathe(3s) press ripple(300ms, white) {
//!   k1 media prev
//!   k2 media play_pause
//!   k3 media next
//!   k4 tap layer next | hold { wait 3s  bootloader }
//! }
//! combo k1+k3 -> media mute
//! ```
//!
//! See `examples/*.p4` for the whole language.

mod lexer;
mod lower;
mod names;
mod parser;

pub mod docs;
pub mod editor;
pub use names::{key_name, media_name, midi_note_name, midi_text, shortcut_name};
pub use p4_blob::Config;

pub type Span = std::ops::Range<usize>;

/// A compile error pointing at the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diag {
    pub span: Span,
    pub message: String,
    pub label: String,
    pub help: Option<String>,
    /// Extra labelled spans, e.g. where something was first defined.
    pub notes: Vec<(Span, String)>,
}

impl Diag {
    pub fn new(span: Span, message: impl Into<String>, label: impl Into<String>) -> Self {
        Diag { span, message: message.into(), label: label.into(), help: None, notes: Vec::new() }
    }

    pub fn help(mut self, h: impl Into<String>) -> Self {
        self.help = Some(h.into());
        self
    }

    pub fn with_note(mut self, span: Span, label: impl Into<String>) -> Self {
        self.notes.push((span, label.into()));
        self
    }
}

/// Parse and check a `.p4` source. On failure, every error found is returned.
pub fn compile(src: &str) -> Result<Config, Vec<Diag>> {
    let toks = lexer::lex(src).map_err(|d| vec![d])?;
    let (file, mut diags) = parser::parse(&toks, src.len());
    let (cfg, more) = lower::lower(&file);
    diags.extend(more);
    let cfg = match cfg {
        Some(c) if diags.is_empty() => c,
        _ => return Err(diags),
    };
    // the chip's own limits (size, counts) are checked by the encoder
    cfg.encode().map_err(|e| {
        vec![Diag::new(0..0, e.to_string(), "for the whole config").help(match e {
            p4_blob::BlobError::TooLarge { .. } => {
                "long `type` texts and macros take the most room; identical actions are stored once".to_string()
            }
            _ => "see the limits in the README".to_string(),
        })]
    })?;
    Ok(cfg)
}

/// Compile straight to the bytes the firmware loads.
pub fn compile_blob(src: &str) -> Result<Vec<u8>, Vec<Diag>> {
    let cfg = compile(src)?;
    Ok(cfg.encode().expect("checked in compile"))
}

/// Render errors the way compilers do, with the offending source underlined.
pub fn render(diags: &[Diag], file_name: &str, src: &str, color: bool) -> String {
    use ariadne::{Config as AConfig, Label, Report, ReportKind, Source};
    let mut out = Vec::new();
    for d in diags {
        let span = d.span.start.min(src.len())..d.span.end.min(src.len());
        let mut r = Report::build(ReportKind::Error, (file_name, span.clone()))
            .with_config(AConfig::default().with_color(color))
            .with_message(&d.message)
            .with_label(Label::new((file_name, span)).with_message(&d.label));
        for (s, l) in &d.notes {
            r = r.with_label(Label::new((file_name, s.clone())).with_message(l));
        }
        if let Some(h) = &d.help {
            r = r.with_help(h);
        }
        r.finish().write((file_name, Source::from(src)), &mut out).expect("write to a Vec");
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Layer names in order, for display. Best effort: works on files with errors too.
pub fn layer_names(src: &str) -> Vec<String> {
    match lexer::lex(src) {
        Ok(toks) => parser::parse(&toks, src.len()).0.layers.into_iter().map(|l| l.name.v).collect(),
        Err(_) => Vec::new(),
    }
}

/// `examples/default.p4`: the built-in config the firmware falls back to.
pub const DEFAULT_SOURCE: &str = include_str!("../../../examples/default.p4");
/// `examples/demo.p4`: what `push4 demo` uploads.
pub const DEMO_SOURCE: &str = include_str!("../../../examples/demo.p4");

pub fn default_config() -> Config {
    compile(DEFAULT_SOURCE).expect("examples/default.p4 compiles")
}

pub fn demo_config() -> Config {
    compile(DEMO_SOURCE).expect("examples/demo.p4 compiles")
}

/// The repository's `firmware/` directory (for `gen-header` and the freshness test).
pub fn firmware_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../firmware")
}

/// Every C file generated for the firmware: (path under firmware/, contents).
/// The format header comes from p4-blob; the configs are compiled from examples/.
pub fn generated_c_files() -> Vec<(&'static str, String)> {
    vec![
        ("src/blob_format.h", p4_blob::c_header()),
        ("src/default_blob.c", p4_blob::c_default_blob(&default_config()).expect("default config encodes")),
        (
            "test/demo_blob.c",
            p4_blob::c_blob(
                "demo_blob",
                "The `push4 demo` config (examples/demo.p4), for the engine tests.",
                &demo_config(),
            )
            .expect("demo config encodes"),
        ),
    ]
}

#[cfg(test)]
mod tests;
