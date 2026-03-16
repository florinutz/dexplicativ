use crate::db::queries::LookupResult;
use crate::markup;
use crate::render::RelatedWords;
use owo_colors::OwoColorize;
use std::io::{self, Write};

pub fn render(
    out: &mut impl Write,
    results: &[LookupResult],
    related: &RelatedWords,
) -> io::Result<()> {
    if results.is_empty() {
        writeln!(out, "  No results found.")?;
        return Ok(());
    }

    for result in results {
        writeln!(out)?;
        // Word header — strip stress markers for clean display
        let form = super::strip_stress(&result.word.form);
        let desc = result.word.description.as_deref().unwrap_or("");
        let desc = super::strip_stress(desc);
        if desc.is_empty() {
            writeln!(out, "  {}", form.bold())?;
        } else {
            writeln!(out, "  {}  {}", form.bold(), desc.dimmed())?;
        }
        writeln!(out)?;

        // Definitions
        for (i, def) in result.definitions.iter().enumerate() {
            let text = render_markup(&super::strip_stress(&def.text));
            writeln!(out, "  {}. {}", (i + 1).dimmed(), text)?;

            if let Some(src) = &def.source_short {
                writeln!(out, "     {}", format!("— {src}").dimmed())?;
            } else if let Some(src) = &def.source_name {
                writeln!(out, "     {}", format!("— {src}").dimmed())?;
            }
            writeln!(out)?;
        }
    }

    render_related_section(out, "Synonyms", &related.synonyms)?;
    render_related_section(out, "Antonyms", &related.antonyms)?;
    render_related_section(out, "Word family", &related.family)?;

    Ok(())
}

fn render_related_section(out: &mut impl Write, label: &str, words: &[String]) -> io::Result<()> {
    if words.is_empty() {
        return Ok(());
    }
    let joined = words.join(", ");
    writeln!(out, "  {}: {}", label.bold(), joined)?;
    writeln!(out)?;
    Ok(())
}

fn render_markup(text: &str) -> String {
    let segments = markup::parse(text);
    let mut out = String::new();
    for seg in segments {
        match seg {
            markup::Segment::Plain(s) => out.push_str(&s),
            markup::Segment::Bold(s) => out.push_str(&s.bold().to_string()),
            markup::Segment::Italic(s) => out.push_str(&s.italic().to_string()),
            markup::Segment::Abbrev(s) => out.push_str(&s.cyan().to_string()),
        }
    }
    out
}
