use crate::db::queries::LookupResult;
use crate::markup;
use crate::render::RelatedWords;
use std::io::{self, Write};

pub fn render(
    out: &mut impl Write,
    results: &[LookupResult],
    related: &RelatedWords,
) -> io::Result<()> {
    if results.is_empty() {
        writeln!(out, "No results found.")?;
        return Ok(());
    }

    for result in results {
        let form = super::strip_stress(&result.word.form);
        let desc = super::strip_stress(result.word.description.as_deref().unwrap_or(""));
        if desc.is_empty() {
            writeln!(out, "{}", form)?;
        } else {
            writeln!(out, "{}  {}", form, desc)?;
        }
        writeln!(out)?;

        for (i, def) in result.definitions.iter().enumerate() {
            let text = strip_markup(&super::strip_stress(&def.text));
            writeln!(out, "  {}. {}", i + 1, text)?;

            if let Some(src) = &def.source_short {
                writeln!(out, "     -- {src}")?;
            } else if let Some(src) = &def.source_name {
                writeln!(out, "     -- {src}")?;
            }
        }
        writeln!(out)?;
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
    writeln!(out, "{}: {}", label, words.join(", "))?;
    writeln!(out)?;
    Ok(())
}

fn strip_markup(text: &str) -> String {
    let segments = markup::parse(text);
    segments
        .into_iter()
        .map(|seg| match seg {
            markup::Segment::Plain(s)
            | markup::Segment::Bold(s)
            | markup::Segment::Italic(s)
            | markup::Segment::Abbrev(s) => s,
        })
        .collect()
}
