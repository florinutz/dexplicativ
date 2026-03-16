use surrealdb::engine::local::Db;
use surrealdb::types::SurrealValue;
use surrealdb::Surreal;

#[derive(Debug, Clone, SurrealValue)]
pub struct WordResult {
    pub form: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, SurrealValue)]
pub struct DefinitionResult {
    pub text: String,
    pub lexicon: Option<String>,
    pub source_short: Option<String>,
    pub source_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LookupResult {
    pub word: WordResult,
    pub definitions: Vec<DefinitionResult>,
    pub entry_ids: Vec<surrealdb::types::RecordId>,
}

/// Look up a word by form, returning definitions via native graph traversal.
///
/// Graph path: word ←has_lexeme← entry →has_definition→ definition
pub async fn lookup(
    db: &Surreal<Db>,
    term: &str,
) -> Result<Vec<LookupResult>, Box<dyn std::error::Error>> {
    let ascii_term = crate::search::normalize::to_ascii(term);
    let fixed_term = crate::search::normalize::fix_cedilla(term);

    // 1. Exact match on `form` (indexed)
    let mut response = db
        .query("SELECT * FROM word WHERE form = $term LIMIT 20")
        .bind(("term", fixed_term.clone()))
        .await?;
    let mut words: Vec<WordResult> = response.take(0)?;

    // 2. ASCII-folded search (indexed)
    if words.is_empty() {
        let mut response = db
            .query("SELECT * FROM word WHERE form_ascii = $term LIMIT 20")
            .bind(("term", ascii_term.clone()))
            .await?;
        words = response.take(0)?;
    }

    if words.is_empty() {
        return lookup_by_lexicon(db, &fixed_term, &ascii_term).await;
    }

    let mut results = Vec::new();
    for word in words {
        let form = word.form.clone();

        // Native graph traversal: word ←has_lexeme← entry →has_definition→ definition
        // Step 1: Get entry IDs via graph edge
        let mut r = db
            .query("SELECT VALUE <-has_lexeme<-entry FROM word WHERE form = $form")
            .bind(("form", form.clone()))
            .await?;
        let entry_ids: Vec<Vec<surrealdb::types::RecordId>> = r.take(0).unwrap_or_default();
        let entry_ids: Vec<surrealdb::types::RecordId> = entry_ids.into_iter().flatten().collect();

        if entry_ids.is_empty() {
            results.push(LookupResult {
                word,
                definitions: vec![],
                entry_ids: vec![],
            });
            continue;
        }

        // Step 2: Get definitions via graph edge from entries
        // Fetch definitions with source info
        let mut r = db
            .query("SELECT VALUE ->has_definition->definition FROM $entries")
            .bind(("entries", entry_ids.clone()))
            .await?;
        let def_ids: Vec<Vec<surrealdb::types::RecordId>> = r.take(0).unwrap_or_default();
        let def_ids: Vec<surrealdb::types::RecordId> = def_ids.into_iter().flatten().collect();

        if def_ids.is_empty() {
            results.push(LookupResult {
                word,
                definitions: vec![],
                entry_ids,
            });
            continue;
        }

        // Step 3: Fetch definition details with source resolved
        let mut r = db
            .query(
                "SELECT text, lexicon, \
                 (SELECT VALUE shortname FROM ONLY type::record('source', $parent.source_id)) AS source_short, \
                 (SELECT VALUE name FROM ONLY type::record('source', $parent.source_id)) AS source_name \
                 FROM $defs"
            )
            .bind(("defs", def_ids))
            .await?;
        let definitions: Vec<DefinitionResult> = r.take(0).unwrap_or_default();

        results.push(LookupResult {
            word,
            definitions,
            entry_ids,
        });
    }

    Ok(results)
}

/// Get a value from the meta table.
pub async fn get_meta(
    db: &Surreal<Db>,
    key: &str,
) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let mut response = db
        .query("SELECT VALUE value FROM meta WHERE key = $key LIMIT 1")
        .bind(("key", key.to_string()))
        .await?;
    let values: Vec<String> = response.take(0).unwrap_or_default();
    Ok(values.into_iter().next())
}

/// Set a value in the meta table.
pub async fn set_meta(
    db: &Surreal<Db>,
    key: &str,
    value: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    db.query("UPSERT meta SET key = $key, value = $value WHERE key = $key")
        .bind(("key", key.to_string()))
        .bind(("value", value.to_string()))
        .await?
        .check()?;
    Ok(())
}

/// Check if the database has any words imported.
pub async fn is_populated(db: &Surreal<Db>) -> Result<bool, Box<dyn std::error::Error>> {
    let mut response = db.query("SELECT count() FROM word LIMIT 1").await?;
    let counts: Vec<surrealdb::types::Object> = response.take(0).unwrap_or_default();
    Ok(!counts.is_empty())
}

/// Look up related words (synonyms or antonyms) for the given entry IDs.
///
/// Path: entry →in_family→ tree ←meaning← meaning ←relation (type=relation_type)→ meaning →tree→ tree ←in_family← entry →has_lexeme→ word
pub async fn lookup_related(
    db: &Surreal<Db>,
    entry_ids: &[surrealdb::types::RecordId],
    relation_type: &str,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    if entry_ids.is_empty() {
        return Ok(vec![]);
    }

    let query = r#"
        LET $trees = SELECT VALUE ->in_family->tree FROM $entries;
        LET $tree_ids = array::flatten($trees);
        LET $meanings = SELECT VALUE id FROM meaning WHERE tree_id IN $tree_ids;
        LET $related_meaning_ids = SELECT VALUE meaning_id_b FROM relation
            WHERE meaning_id_a IN $meanings AND type = $rel_type;
        LET $related_trees = SELECT VALUE tree_id FROM meaning WHERE id IN $related_meaning_ids;
        LET $related_entries = SELECT VALUE <-in_family<-entry FROM tree WHERE id IN $related_trees;
        LET $related_entry_ids = array::flatten($related_entries);
        SELECT VALUE ->has_lexeme->word.form FROM $related_entry_ids;
    "#;

    let mut response = db
        .query(query)
        .bind(("entries", entry_ids.to_vec()))
        .bind(("rel_type", relation_type.to_string()))
        .await?;

    let forms: Vec<Vec<Vec<String>>> = response.take(7).unwrap_or_default();
    let forms: Vec<String> = forms
        .into_iter()
        .flatten()
        .flatten()
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();

    Ok(forms)
}

/// Look up words in the same family as the given entry IDs.
///
/// Path: entry →in_family→ tree ←in_family← entry →has_lexeme→ word
pub async fn lookup_family(
    db: &Surreal<Db>,
    entry_ids: &[surrealdb::types::RecordId],
    exclude_word: &str,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    if entry_ids.is_empty() {
        return Ok(vec![]);
    }

    let query = r#"
        LET $trees = SELECT VALUE ->in_family->tree FROM $entries;
        LET $tree_ids = array::flatten($trees);
        LET $family_entries = SELECT VALUE <-in_family<-entry FROM tree WHERE id IN $tree_ids;
        LET $family_entry_ids = array::flatten($family_entries);
        SELECT VALUE ->has_lexeme->word.form FROM $family_entry_ids;
    "#;

    let mut response = db
        .query(query)
        .bind(("entries", entry_ids.to_vec()))
        .await?;

    let forms: Vec<Vec<Vec<String>>> = response.take(4).unwrap_or_default();
    let exclude_ascii = crate::search::normalize::to_ascii(exclude_word);
    let forms: Vec<String> = forms
        .into_iter()
        .flatten()
        .flatten()
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .filter(|f| crate::search::normalize::to_ascii(f) != exclude_ascii)
        .collect();

    Ok(forms)
}

/// Fallback: look up definitions directly by their lexicon field.
async fn lookup_by_lexicon(
    db: &Surreal<Db>,
    term: &str,
    ascii_term: &str,
) -> Result<Vec<LookupResult>, Box<dyn std::error::Error>> {
    let query = r#"
        SELECT text, lexicon,
            (SELECT VALUE shortname FROM ONLY type::record('source', $parent.source_id)) AS source_short,
            (SELECT VALUE name FROM ONLY type::record('source', $parent.source_id)) AS source_name
        FROM definition
        WHERE lexicon = $term
        LIMIT 20
    "#;

    let mut response = db.query(query).bind(("term", term.to_string())).await?;
    let mut definitions: Vec<DefinitionResult> = response.take(0).unwrap_or_default();

    if definitions.is_empty() && term != ascii_term {
        let mut response = db
            .query(query)
            .bind(("term", ascii_term.to_string()))
            .await?;
        definitions = response.take(0).unwrap_or_default();
    }

    if definitions.is_empty() {
        return Ok(vec![]);
    }

    let word = WordResult {
        form: term.to_string(),
        description: None,
    };

    Ok(vec![LookupResult {
        word,
        definitions,
        entry_ids: vec![],
    }])
}
