use crate::db::queries::LookupResult;
use crate::render::RelatedWords;
use serde::Serialize;
use std::io::{self, Write};

#[derive(Serialize)]
struct JsonWord {
    word: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    definitions: Vec<JsonDefinition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    synonyms: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    antonyms: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    family: Vec<String>,
}

#[derive(Serialize)]
struct JsonDefinition {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}

pub fn render(
    out: &mut impl Write,
    results: &[LookupResult],
    related: &RelatedWords,
) -> io::Result<()> {
    let json_results: Vec<JsonWord> = results
        .iter()
        .map(|r| JsonWord {
            word: super::strip_stress(&r.word.form),
            description: r.word.description.as_ref().map(|d| super::strip_stress(d)),
            definitions: r
                .definitions
                .iter()
                .map(|d| JsonDefinition {
                    text: super::strip_stress(&d.text),
                    source: d.source_short.clone().or_else(|| d.source_name.clone()),
                })
                .collect(),
            synonyms: related.synonyms.clone(),
            antonyms: related.antonyms.clone(),
            family: related.family.clone(),
        })
        .collect();

    if json_results.len() == 1 {
        serde_json::to_writer_pretty(&mut *out, &json_results[0]).map_err(io::Error::other)?;
    } else {
        serde_json::to_writer_pretty(&mut *out, &json_results).map_err(io::Error::other)?;
    }
    writeln!(out)?;

    Ok(())
}
