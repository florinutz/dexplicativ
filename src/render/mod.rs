pub mod json;
pub mod plain;
pub mod terminal;

use crate::db::queries::LookupResult;
use std::io::{self, IsTerminal};

/// Strip dexonline stress markers (') from display text.
pub fn strip_stress(s: &str) -> String {
    s.replace('\'', "")
}

/// Related words to display alongside lookup results.
#[derive(Default)]
pub struct RelatedWords {
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
    pub family: Vec<String>,
}

/// Output format, auto-detected or forced.
pub enum Format {
    Terminal,
    Plain,
    Json,
}

impl Format {
    /// Detect output format: --json flag, or auto-detect tty.
    pub fn detect(json_flag: bool) -> Self {
        if json_flag {
            Format::Json
        } else if io::stdout().is_terminal() {
            Format::Terminal
        } else {
            Format::Plain
        }
    }
}

/// Render lookup results to stdout.
pub fn render(results: &[LookupResult], related: &RelatedWords, format: &Format) -> io::Result<()> {
    let mut out = io::stdout().lock();
    match format {
        Format::Terminal => terminal::render(&mut out, results, related),
        Format::Plain => plain::render(&mut out, results, related),
        Format::Json => json::render(&mut out, results, related),
    }
}
