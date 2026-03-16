use crate::cli::Cli;
use crate::db;
use crate::render;

pub async fn run(word: &str, cli: &Cli) -> Result<(), Box<dyn std::error::Error>> {
    let db = db::connect().await?;

    // First-run detection
    if !db::queries::is_populated(&db).await? {
        println!("Database is empty. Run `dex update` to import dictionary data.");
        return Ok(());
    }

    let mut results = db::queries::lookup(&db, word).await?;

    // Filter by source if requested
    if let Some(ref source_filter) = cli.source {
        let filter_lower = source_filter.to_lowercase();
        for result in &mut results {
            result.definitions.retain(|def| {
                def.source_short
                    .as_ref()
                    .map(|s| s.to_lowercase().contains(&filter_lower))
                    .unwrap_or(false)
                    || def
                        .source_name
                        .as_ref()
                        .map(|s| s.to_lowercase().contains(&filter_lower))
                        .unwrap_or(false)
            });
        }
        results.retain(|r| !r.definitions.is_empty());
    }

    // Collect all entry IDs for related lookups
    let all_entry_ids: Vec<surrealdb::types::RecordId> =
        results.iter().flat_map(|r| r.entry_ids.clone()).collect();

    let mut related = render::RelatedWords::default();

    if cli.synonyms {
        related.synonyms = db::queries::lookup_related(&db, &all_entry_ids, "synonym").await?;
        related.synonyms.sort();
    }

    if cli.antonyms {
        related.antonyms = db::queries::lookup_related(&db, &all_entry_ids, "antonym").await?;
        related.antonyms.sort();
    }

    if cli.family {
        related.family = db::queries::lookup_family(&db, &all_entry_ids, word).await?;
        related.family.sort();
    }

    let format = render::Format::detect(cli.json);
    render::render(&results, &related, &format)?;

    Ok(())
}
