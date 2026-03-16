use std::time::Instant;
use surrealdb::engine::local::Db;
use surrealdb::Surreal;

/// Apply table definitions (no indexes) for fast import.
pub async fn apply_tables(db: &Surreal<Db>) -> Result<(), Box<dyn std::error::Error>> {
    db.query(SCHEMA_TABLES).await?.check()?;
    Ok(())
}

/// Apply indexes one at a time, reporting size growth for each.
/// Returns a vec of (name, size_delta_bytes, duration_secs).
pub async fn apply_indexes(
    db: &Surreal<Db>,
    db_path: &std::path::Path,
) -> Result<Vec<IndexReport>, Box<dyn std::error::Error>> {
    let mut reports = Vec::new();

    let indexes = [
        ("idx_word_form", "DEFINE INDEX IF NOT EXISTS idx_word_form ON word FIELDS form"),
        ("idx_word_form_ascii", "DEFINE INDEX IF NOT EXISTS idx_word_form_ascii ON word FIELDS form_ascii"),
        ("idx_word_search (BM25)", "DEFINE INDEX IF NOT EXISTS idx_word_search ON word FIELDS form FULLTEXT ANALYZER dexplicativ_analyzer BM25"),
        ("idx_def_lexicon", "DEFINE INDEX IF NOT EXISTS idx_def_lexicon ON definition FIELDS lexicon"),
        ("idx_def_search (BM25)", "DEFINE INDEX IF NOT EXISTS idx_def_search ON definition FIELDS text FULLTEXT ANALYZER dexplicativ_analyzer BM25"),
        ("idx_meta_key", "DEFINE INDEX IF NOT EXISTS idx_meta_key ON meta FIELDS key UNIQUE"),
    ];

    for (name, query) in &indexes {
        let size_before = dir_size(db_path);
        let start = Instant::now();
        db.query(*query).await?.check()?;
        let elapsed = start.elapsed().as_secs_f64();
        let size_after = dir_size(db_path);
        let delta = size_after.saturating_sub(size_before);

        reports.push(IndexReport {
            name: name.to_string(),
            delta_bytes: delta,
            total_bytes: size_after,
            seconds: elapsed,
        });

        eprintln!(
            "  {:<30} {:>+6}MB ({:>6}MB) {:.1}s",
            name,
            delta / (1024 * 1024),
            size_after / (1024 * 1024),
            elapsed,
        );
    }

    Ok(reports)
}

pub struct IndexReport {
    pub name: String,
    pub delta_bytes: u64,
    pub total_bytes: u64,
    pub seconds: f64,
}

/// Get total size of a directory in bytes.
pub fn dir_size(path: &std::path::Path) -> u64 {
    walkdir(path)
}

fn walkdir(path: &std::path::Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let ft = entry.file_type().unwrap();
            if ft.is_file() {
                total += entry.metadata().map(|m| m.len()).unwrap_or(0);
            } else if ft.is_dir() {
                total += walkdir(&entry.path());
            }
        }
    }
    total
}

const SCHEMA_TABLES: &str = r#"
DEFINE ANALYZER IF NOT EXISTS dexplicativ_analyzer TOKENIZERS blank, class FILTERS lowercase, ascii;

-- Core entity tables
DEFINE TABLE IF NOT EXISTS word SCHEMALESS;
DEFINE TABLE IF NOT EXISTS entry SCHEMALESS;
DEFINE TABLE IF NOT EXISTS definition SCHEMALESS;
DEFINE TABLE IF NOT EXISTS source SCHEMALESS;
DEFINE TABLE IF NOT EXISTS tree SCHEMALESS;
DEFINE TABLE IF NOT EXISTS meaning SCHEMALESS;
DEFINE TABLE IF NOT EXISTS relation SCHEMALESS;
DEFINE TABLE IF NOT EXISTS meta SCHEMALESS;

-- Edge tables as proper RELATION types (enables native graph traversal)
DEFINE TABLE IF NOT EXISTS has_definition TYPE RELATION FROM entry TO definition;
DEFINE TABLE IF NOT EXISTS has_lexeme TYPE RELATION FROM entry TO word;
DEFINE TABLE IF NOT EXISTS in_family TYPE RELATION FROM entry TO tree;
"#;
