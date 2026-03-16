use indicatif::{ProgressBar, ProgressStyle};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::Instant;
use surrealdb::engine::local::Db;
use surrealdb::Surreal;

use crate::search::normalize;

const BATCH_SIZE: usize = 5000;

/// Import a MySQL dump file into SurrealDB.
pub async fn import(
    db: &Surreal<Db>,
    dump_path: &Path,
) -> Result<ImportStats, Box<dyn std::error::Error>> {
    let file = std::fs::File::open(dump_path)?;
    let file_size = file.metadata()?.len();

    let reader: Box<dyn Read> = if dump_path.extension().is_some_and(|ext| ext == "gz") {
        Box::new(flate2::read::GzDecoder::new(file))
    } else {
        Box::new(file)
    };

    let pb = ProgressBar::new(file_size);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{bar:40.cyan/blue}] {bytes}/{total_bytes} {msg}")
            .unwrap()
            .progress_chars("=>-"),
    );

    let import_start = Instant::now();
    let mut stats = ImportStats::default();
    let mut line_buf = String::new();
    let mut reader = BufReader::with_capacity(1024 * 1024, reader);

    loop {
        line_buf.clear();
        let bytes_read = reader.read_line(&mut line_buf)?;
        if bytes_read == 0 {
            break;
        }
        pb.inc(bytes_read as u64);

        let line = line_buf.trim();
        if !line.starts_with("INSERT INTO") {
            continue;
        }

        let table = match extract_table_name(line) {
            Some(t) => t.to_string(),
            None => continue,
        };

        if !matches!(
            table.as_str(),
            "Source"
                | "Definition"
                | "Lexeme"
                | "Entry"
                | "EntryDefinition"
                | "EntryLexeme"
                | "Tree"
                | "TreeEntry"
                | "Relation"
                | "Meaning"
        ) {
            continue;
        }

        let rows = parse_insert_values(line);
        if rows.is_empty() {
            continue;
        }

        match table.as_str() {
            "Source" => {
                stats.sources += batch_insert_sources(db, &rows).await?;
                pb.set_message(format!("sources: {}", stats.sources));
            }
            "Definition" => {
                stats.definitions += batch_insert_definitions(db, &rows).await?;
                pb.set_message(format!("defs: {}", stats.definitions));
            }
            "Lexeme" => {
                stats.words += batch_insert_lexemes(db, &rows).await?;
                pb.set_message(format!("words: {}", stats.words));
            }
            "Entry" => {
                stats.entries += batch_insert_entries(db, &rows).await?;
                pb.set_message(format!("entries: {}", stats.entries));
            }
            "EntryDefinition" => {
                // Use RELATE for proper graph edges
                stats.entry_defs += batch_relate_entry_defs(db, &rows).await?;
                pb.set_message(format!("entry→def: {}", stats.entry_defs));
            }
            "EntryLexeme" => {
                stats.entry_lexemes += batch_relate_entry_lexemes(db, &rows).await?;
                pb.set_message(format!("entry→lex: {}", stats.entry_lexemes));
            }
            "Tree" => {
                stats.trees += batch_insert_trees(db, &rows).await?;
                pb.set_message(format!("trees: {}", stats.trees));
            }
            "TreeEntry" => {
                stats.tree_entries += batch_relate_tree_entries(db, &rows).await?;
                pb.set_message(format!("entry→tree: {}", stats.tree_entries));
            }
            "Relation" => {
                stats.relations += batch_insert_relations(db, &rows).await?;
                pb.set_message(format!("relations: {}", stats.relations));
            }
            "Meaning" => {
                stats.meanings += batch_insert_meanings(db, &rows).await?;
                pb.set_message(format!("meanings: {}", stats.meanings));
            }
            _ => {}
        }
    }

    stats.duration_secs = import_start.elapsed().as_secs_f64();
    pb.finish_with_message("Import complete");
    Ok(stats)
}

#[derive(Default, Debug)]
pub struct ImportStats {
    pub sources: usize,
    pub words: usize,
    pub entries: usize,
    pub definitions: usize,
    pub trees: usize,
    pub meanings: usize,
    pub relations: usize,
    pub entry_defs: usize,
    pub entry_lexemes: usize,
    pub tree_entries: usize,
    pub duration_secs: f64,
}

impl std::fmt::Display for ImportStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mins = (self.duration_secs / 60.0) as u64;
        let secs = (self.duration_secs % 60.0) as u64;
        writeln!(f, "Import complete ({mins}m {secs}s):")?;
        writeln!(f, "  {} sources", self.sources)?;
        writeln!(f, "  {} entries", self.entries)?;
        writeln!(f, "  {} lexemes (words)", self.words)?;
        writeln!(f, "  {} definitions", self.definitions)?;
        writeln!(f, "  {} meanings", self.meanings)?;
        writeln!(f, "  {} trees", self.trees)?;
        writeln!(f, "  {} entry→definition edges", self.entry_defs)?;
        writeln!(f, "  {} entry→lexeme edges", self.entry_lexemes)?;
        writeln!(f, "  {} entry→tree edges", self.tree_entries)?;
        write!(f, "  {} relations", self.relations)
    }
}

fn extract_table_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("INSERT INTO ")?;
    let rest = rest.trim_start_matches('`');
    let end = rest.find(['`', ' ', '('])?;
    Some(&rest[..end])
}

/// Escape a string value for JSON.
fn json_escape(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{}\"", s))
}

/// Execute a batch query.
async fn exec_batch(db: &Surreal<Db>, query: &str) -> Result<(), Box<dyn std::error::Error>> {
    db.query(query).await?.check()?;
    Ok(())
}

/// Batch insert using INSERT INTO with JSON objects (for entity tables).
async fn batch_insert(
    db: &Surreal<Db>,
    table: &str,
    rows: &[Vec<String>],
    to_json_obj: impl Fn(&[String]) -> Option<String>,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut count = 0;
    for chunk in rows.chunks(BATCH_SIZE) {
        let objects: Vec<String> = chunk.iter().filter_map(|row| to_json_obj(row)).collect();
        if objects.is_empty() {
            continue;
        }
        let json_array = format!("[{}]", objects.join(","));
        let query = format!("INSERT INTO {table} {json_array};");
        exec_batch(db, &query).await?;
        count += objects.len();
    }
    Ok(count)
}

/// Batch execute SurrealQL statements (for RELATE on edge tables).
async fn batch_surql(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
    to_stmt: impl Fn(&[String]) -> Option<String>,
) -> Result<usize, Box<dyn std::error::Error>> {
    let mut count = 0;
    for chunk in rows.chunks(BATCH_SIZE) {
        let stmts: Vec<String> = chunk.iter().filter_map(|row| to_stmt(row)).collect();
        if stmts.is_empty() {
            continue;
        }
        let query = stmts.join("\n");
        exec_batch(db, &query).await?;
        count += stmts.len();
    }
    Ok(count)
}

// --- Entity table importers (INSERT INTO with JSON) ---

// Source: id, shortName, urlName, name, author, publisher, year, ...
async fn batch_insert_sources(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_insert(db, "source", rows, |row| {
        if row.len() < 7 {
            return None;
        }
        let id = &row[0];
        let shortname = json_escape(&row[1]);
        let name = json_escape(&row[3]);
        let author = if row[4].is_empty() {
            "null".into()
        } else {
            json_escape(&row[4])
        };
        let year = if row[6].is_empty() {
            "null".into()
        } else {
            json_escape(&row[6])
        };
        Some(format!(
            r#"{{"id":{id},"shortname":{shortname},"name":{name},"author":{author},"year":{year}}}"#
        ))
    })
    .await
}

// Definition: id, userId, sourceId, lexicon, internalRep, status, ...
async fn batch_insert_definitions(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_insert(db, "definition", rows, |row| {
        if row.len() < 6 {
            return None;
        }
        if row[5] == "2" {
            return None;
        } // skip deleted
        let id = &row[0];
        let source_id = &row[2];
        let lexicon = json_escape(&row[3]);
        let text = json_escape(&row[4]);
        // Store source as string "source:N" — we'll resolve via record link in queries
        Some(format!(
            r#"{{"id":{id},"text":{text},"lexicon":{lexicon},"source_id":{source_id}}}"#
        ))
    })
    .await
}

// Lexeme: id, form, formNoAccent, formUtf8General, reverse, number, description, ...
async fn batch_insert_lexemes(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_insert(db, "word", rows, |row| {
        if row.len() < 7 { return None; }
        let id = &row[0];
        let form = normalize::fix_cedilla(&row[1]);
        let form_no_accent = normalize::fix_cedilla(&row[2]);
        let form_ascii = normalize::to_ascii(&form); // strips stress markers + diacritics
        let form_esc = json_escape(&form);
        let form_no_accent_esc = json_escape(&form_no_accent);
        let form_ascii_esc = json_escape(&form_ascii);
        let desc = json_escape(&row[6]);
        Some(format!(
            r#"{{"id":{id},"form":{form_esc},"form_no_accent":{form_no_accent_esc},"form_ascii":{form_ascii_esc},"description":{desc}}}"#
        ))
    }).await
}

// Entry: id, description, ...
async fn batch_insert_entries(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_insert(db, "entry", rows, |row| {
        if row.len() < 2 {
            return None;
        }
        let id = &row[0];
        let desc = json_escape(&row[1]);
        Some(format!(r#"{{"id":{id},"description":{desc}}}"#))
    })
    .await
}

// Tree: id, description, ...
async fn batch_insert_trees(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_insert(db, "tree", rows, |row| {
        if row.len() < 2 {
            return None;
        }
        let id = &row[0];
        let desc = json_escape(&row[1]);
        Some(format!(r#"{{"id":{id},"description":{desc}}}"#))
    })
    .await
}

// Relation: id, meaningId, treeId, type, ...
async fn batch_insert_relations(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_insert(db, "relation", rows, |row| {
        if row.len() < 4 {
            return None;
        }
        let id = &row[0];
        let meaning_id = &row[1];
        let tree_id = &row[2];
        let rel_type = match row[3].as_str() {
            "1" => "synonym",
            "2" => "antonym",
            "3" => "diminutive",
            "4" => "augmentative",
            _ => return None,
        };
        Some(format!(
            r#"{{"id":{id},"meaning_id":{meaning_id},"tree_id":{tree_id},"type":"{rel_type}"}}"#
        ))
    })
    .await
}

// Meaning: id, treeId, ...
async fn batch_insert_meanings(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_insert(db, "meaning", rows, |row| {
        if row.len() < 2 {
            return None;
        }
        let id = &row[0];
        let tree_id = &row[1];
        Some(format!(r#"{{"id":{id},"tree_id":{tree_id}}}"#))
    })
    .await
}

// --- Edge table importers (RELATE for proper graph edges) ---

// EntryDefinition: id, entryId, definitionId, ...
async fn batch_relate_entry_defs(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_surql(db, rows, |row| {
        if row.len() < 3 {
            return None;
        }
        let entry_id = &row[1];
        let def_id = &row[2];
        Some(format!(
            "RELATE entry:{entry_id}->has_definition->definition:{def_id};"
        ))
    })
    .await
}

// EntryLexeme: id, entryId, lexemeId, entryRank, lexemeRank, main, ...
async fn batch_relate_entry_lexemes(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_surql(db, rows, |row| {
        if row.len() < 6 {
            return None;
        }
        let entry_id = &row[1];
        let lexeme_id = &row[2];
        let main = &row[5];
        Some(format!(
            "RELATE entry:{entry_id}->has_lexeme->word:{lexeme_id} SET main = {main};"
        ))
    })
    .await
}

// TreeEntry: id, treeId, entryId, ...
async fn batch_relate_tree_entries(
    db: &Surreal<Db>,
    rows: &[Vec<String>],
) -> Result<usize, Box<dyn std::error::Error>> {
    batch_surql(db, rows, |row| {
        if row.len() < 3 {
            return None;
        }
        let tree_id = &row[1];
        let entry_id = &row[2];
        Some(format!(
            "RELATE entry:{entry_id}->in_family->tree:{tree_id};"
        ))
    })
    .await
}

/// Parse SQL values from an INSERT statement.
fn parse_insert_values(line: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();

    let values_start = match line.find("VALUES (").or_else(|| line.find("values (")) {
        Some(pos) => pos + 7,
        None => return rows,
    };

    let bytes = &line.as_bytes()[values_start..];
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'(' {
            let mut fields = Vec::new();
            i += 1;

            while i < len && bytes[i] != b')' {
                while i < len && bytes[i] == b' ' {
                    i += 1;
                }
                if i >= len || bytes[i] == b')' {
                    break;
                }

                if bytes[i] == b'\'' {
                    i += 1;
                    let mut val = Vec::with_capacity(64);
                    while i < len {
                        if bytes[i] == b'\\' && i + 1 < len {
                            match bytes[i + 1] {
                                b'\'' => val.push(b'\''),
                                b'\\' => val.push(b'\\'),
                                b'n' => val.push(b'\n'),
                                b'r' => val.push(b'\r'),
                                b't' => val.push(b'\t'),
                                b'0' => val.push(b'\0'),
                                other => {
                                    val.push(b'\\');
                                    val.push(other);
                                }
                            }
                            i += 2;
                        } else if bytes[i] == b'\'' {
                            i += 1;
                            break;
                        } else {
                            val.push(bytes[i]);
                            i += 1;
                        }
                    }
                    fields.push(String::from_utf8_lossy(&val).into_owned());
                } else if i + 3 < len && &bytes[i..i + 4] == b"NULL" {
                    fields.push(String::new());
                    i += 4;
                } else {
                    let start = i;
                    while i < len && bytes[i] != b',' && bytes[i] != b')' {
                        i += 1;
                    }
                    let val = std::str::from_utf8(&bytes[start..i]).unwrap_or("").trim();
                    fields.push(val.to_string());
                }

                if i < len && bytes[i] == b',' {
                    i += 1;
                }
            }

            if i < len && bytes[i] == b')' {
                i += 1;
            }
            rows.push(fields);
        }

        i += 1;
    }

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_table_name_backtick() {
        let line = "INSERT INTO `sources` VALUES (1,'DEX','Dicționar');";
        assert_eq!(extract_table_name(line), Some("sources"));
    }

    #[test]
    fn extract_table_name_no_backtick() {
        let line = "INSERT INTO sources VALUES (1,'DEX','Dicționar');";
        assert_eq!(extract_table_name(line), Some("sources"));
    }

    #[test]
    fn parse_simple_values() {
        let line = "INSERT INTO `t` VALUES (1,'hello','world'),(2,'foo','bar');";
        let rows = parse_insert_values(line);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], vec!["1", "hello", "world"]);
        assert_eq!(rows[1], vec!["2", "foo", "bar"]);
    }

    #[test]
    fn parse_escaped_quotes() {
        let line = r"INSERT INTO `t` VALUES (1,'it\'s','fine');";
        let rows = parse_insert_values(line);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0], vec!["1", "it's", "fine"]);
    }

    #[test]
    fn parse_null_values() {
        let line = "INSERT INTO `t` VALUES (1,NULL,'text');";
        let rows = parse_insert_values(line);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0], vec!["1", "", "text"]);
    }

    #[test]
    fn json_escape_basic() {
        assert_eq!(json_escape("hello"), "\"hello\"");
        assert_eq!(json_escape("it's"), "\"it's\"");
        assert_eq!(json_escape("a\"b"), "\"a\\\"b\"");
    }
}
