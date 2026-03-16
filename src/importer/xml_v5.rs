use std::fmt;
use std::io::Read;
use std::ops::AddAssign;

use quick_xml::events::Event;
use quick_xml::Reader;
use surrealdb::engine::local::Db;
use surrealdb::Surreal;

use crate::search::normalize;

const MANIFEST_URL: &str = "https://dexonline.ro/update5.php";
const BATCH_SIZE: usize = 5000;

// --- Public types ---

#[derive(Debug, Default)]
pub struct SyncStats {
    pub sources_upserted: usize,
    pub definitions_upserted: usize,
    pub definitions_deleted: usize,
    pub entries_upserted: usize,
    pub entries_deleted: usize,
    pub lexemes_upserted: usize,
    pub lexemes_deleted: usize,
    pub edges_created: usize,
    pub edges_deleted: usize,
}

impl AddAssign for SyncStats {
    fn add_assign(&mut self, rhs: Self) {
        self.sources_upserted += rhs.sources_upserted;
        self.definitions_upserted += rhs.definitions_upserted;
        self.definitions_deleted += rhs.definitions_deleted;
        self.entries_upserted += rhs.entries_upserted;
        self.entries_deleted += rhs.entries_deleted;
        self.lexemes_upserted += rhs.lexemes_upserted;
        self.lexemes_deleted += rhs.lexemes_deleted;
        self.edges_created += rhs.edges_created;
        self.edges_deleted += rhs.edges_deleted;
    }
}

impl fmt::Display for SyncStats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Sync complete:")?;
        if self.sources_upserted > 0 {
            writeln!(f, "  {} sources upserted", self.sources_upserted)?;
        }
        if self.entries_upserted > 0 || self.entries_deleted > 0 {
            writeln!(
                f,
                "  {} entries upserted, {} deleted",
                self.entries_upserted, self.entries_deleted
            )?;
        }
        if self.lexemes_upserted > 0 || self.lexemes_deleted > 0 {
            writeln!(
                f,
                "  {} lexemes upserted, {} deleted",
                self.lexemes_upserted, self.lexemes_deleted
            )?;
        }
        if self.definitions_upserted > 0 || self.definitions_deleted > 0 {
            writeln!(
                f,
                "  {} definitions upserted, {} deleted",
                self.definitions_upserted, self.definitions_deleted
            )?;
        }
        if self.edges_created > 0 || self.edges_deleted > 0 {
            write!(
                f,
                "  {} edges created, {} deleted",
                self.edges_created, self.edges_deleted
            )?;
        }
        Ok(())
    }
}

// --- XML entity types ---

#[derive(Debug, PartialEq)]
pub(crate) enum XmlEntity {
    Source {
        id: String,
        shortname: String,
        name: String,
        author: String,
        year: String,
    },
    Definition {
        id: String,
        source_id: String,
        text: String,
        lexicon: String,
    },
    DeletedDefinition {
        id: String,
    },
    Entry {
        id: String,
        description: String,
    },
    DeletedEntry {
        id: String,
    },
    Lexeme {
        id: String,
        form: String,
        form_no_accent: String,
        form_ascii: String,
        description: String,
    },
    DeletedLexeme {
        id: String,
    },
    MapEntryDef {
        entry_id: String,
        definition_id: String,
    },
    UnmapEntryDef {
        entry_id: String,
        definition_id: String,
    },
    MapEntryLex {
        entry_id: String,
        lexeme_id: String,
    },
    UnmapEntryLex {
        entry_id: String,
        lexeme_id: String,
    },
}

// --- Manifest ---

#[derive(Debug, Default)]
pub(crate) struct Manifest {
    pub full_date: String,
    pub sources_url: Option<String>,
    pub definitions_url: Option<String>,
    pub entries_url: Option<String>,
    pub lexemes_url: Option<String>,
    pub entry_definitions_url: Option<String>,
    pub entry_lexemes_url: Option<String>,
    pub diff_urls: Vec<String>,
}

pub(crate) fn parse_manifest(xml: &str) -> Result<Manifest, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_str(xml);
    let mut manifest = Manifest::default();
    let mut buf = Vec::new();
    let mut current_tag = String::new();
    let mut in_full = false;
    let mut in_diffs = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Full" => {
                        in_full = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"date" {
                                manifest.full_date =
                                    String::from_utf8_lossy(&attr.value).to_string();
                            }
                        }
                    }
                    "Diffs" => {
                        in_diffs = true;
                    }
                    _ => {
                        current_tag = name;
                    }
                }
            }
            Ok(Event::Text(ref e)) => {
                let text = e.unescape()?.trim().to_string();
                if text.is_empty() {
                    continue;
                }
                if in_full {
                    match current_tag.as_str() {
                        "Sources" => manifest.sources_url = Some(text),
                        "Definitions" => manifest.definitions_url = Some(text),
                        "Entries" => manifest.entries_url = Some(text),
                        "Lexems" | "Lexemes" => manifest.lexemes_url = Some(text),
                        "EntryDefinitions" => manifest.entry_definitions_url = Some(text),
                        "EntryLexems" | "EntryLexemes" => manifest.entry_lexemes_url = Some(text),
                        _ => {}
                    }
                } else if in_diffs {
                    // Diff URLs are direct text inside <Diffs>
                    manifest.diff_urls.push(text);
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Full" => in_full = false,
                    "Diffs" => in_diffs = false,
                    _ => {}
                }
                current_tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error: {e}").into()),
            _ => {}
        }
        buf.clear();
    }

    if manifest.full_date.is_empty() {
        return Err("Manifest missing Full date attribute".into());
    }

    Ok(manifest)
}

// --- XML entity parsing ---

pub(crate) fn parse_xml_entities(xml: &str) -> Result<Vec<XmlEntity>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut entities = Vec::new();

    // State for current element being parsed
    let mut current_element: Option<ElementState> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Source" | "Definition" | "Entry" | "Lexem" | "Map" | "Unmap" => {
                        let mut attrs = std::collections::HashMap::new();
                        for attr in e.attributes().flatten() {
                            let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                            let val = String::from_utf8_lossy(&attr.value).to_string();
                            attrs.insert(key, val);
                        }
                        current_element = Some(ElementState {
                            tag: name,
                            attrs,
                            children: std::collections::HashMap::new(),
                            current_child: None,
                            has_deleted: false,
                        });
                    }
                    "Deleted" => {
                        if let Some(ref mut el) = current_element {
                            el.has_deleted = true;
                        }
                    }
                    _ => {
                        // Child element of current entity
                        if let Some(ref mut el) = current_element {
                            el.children.insert(name.clone(), String::new());
                            el.current_child = Some(name);
                        }
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Deleted" => {
                        if let Some(ref mut el) = current_element {
                            el.has_deleted = true;
                        }
                    }
                    "Map" | "Unmap" => {
                        let mut attrs = std::collections::HashMap::new();
                        for attr in e.attributes().flatten() {
                            let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
                            let val = String::from_utf8_lossy(&attr.value).to_string();
                            attrs.insert(key, val);
                        }
                        if let Some(entity) = build_map_entity(&name, &attrs) {
                            entities.push(entity);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) => {
                if let Some(ref mut el) = current_element {
                    if let Some(ref child_key) = el.current_child {
                        let text = e.unescape().unwrap_or_default().to_string();
                        if let Some(val) = el.children.get_mut(child_key) {
                            *val = text;
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Source" | "Definition" | "Entry" | "Lexem" => {
                        if let Some(el) = current_element.take() {
                            if let Some(entity) = build_entity(el) {
                                entities.push(entity);
                            }
                        }
                    }
                    "Map" | "Unmap" => {
                        if let Some(el) = current_element.take() {
                            if let Some(entity) = build_map_entity(&el.tag, &el.attrs) {
                                entities.push(entity);
                            }
                        }
                    }
                    _ => {
                        // End of a child element — clear current_child
                        if let Some(ref mut el) = current_element {
                            el.current_child = None;
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error: {e}").into()),
            _ => {}
        }
        buf.clear();
    }

    Ok(entities)
}

struct ElementState {
    tag: String,
    attrs: std::collections::HashMap<String, String>,
    children: std::collections::HashMap<String, String>,
    current_child: Option<String>,
    has_deleted: bool,
}

fn build_entity(el: ElementState) -> Option<XmlEntity> {
    let id = el.attrs.get("id")?.clone();

    match el.tag.as_str() {
        "Source" => Some(XmlEntity::Source {
            id,
            shortname: el.children.get("ShortName").cloned().unwrap_or_default(),
            name: el.children.get("Name").cloned().unwrap_or_default(),
            author: el.children.get("Author").cloned().unwrap_or_default(),
            year: el.children.get("Year").cloned().unwrap_or_default(),
        }),
        "Definition" => {
            if el.has_deleted {
                Some(XmlEntity::DeletedDefinition { id })
            } else {
                Some(XmlEntity::Definition {
                    id,
                    source_id: el.attrs.get("sourceId").cloned().unwrap_or_default(),
                    text: el.children.get("InternalRep").cloned().unwrap_or_default(),
                    lexicon: el.children.get("Lexicon").cloned().unwrap_or_default(),
                })
            }
        }
        "Entry" => {
            if el.has_deleted {
                Some(XmlEntity::DeletedEntry { id })
            } else {
                Some(XmlEntity::Entry {
                    id,
                    description: el.children.get("Description").cloned().unwrap_or_default(),
                })
            }
        }
        "Lexem" => {
            if el.has_deleted {
                Some(XmlEntity::DeletedLexeme { id })
            } else {
                let raw_form = el.children.get("Form").cloned().unwrap_or_default();
                let form = normalize::fix_cedilla(&raw_form);
                let form_no_accent_raw =
                    el.children.get("FormNoAccent").cloned().unwrap_or_default();
                let form_no_accent = normalize::fix_cedilla(&form_no_accent_raw);
                let form_ascii = normalize::to_ascii(&form);
                Some(XmlEntity::Lexeme {
                    id,
                    form,
                    form_no_accent,
                    form_ascii,
                    description: el.children.get("Description").cloned().unwrap_or_default(),
                })
            }
        }
        _ => None,
    }
}

fn build_map_entity(
    tag: &str,
    attrs: &std::collections::HashMap<String, String>,
) -> Option<XmlEntity> {
    let entry_id = attrs.get("entryId")?.clone();

    if let Some(def_id) = attrs.get("definitionId") {
        match tag {
            "Map" => Some(XmlEntity::MapEntryDef {
                entry_id,
                definition_id: def_id.clone(),
            }),
            "Unmap" => Some(XmlEntity::UnmapEntryDef {
                entry_id,
                definition_id: def_id.clone(),
            }),
            _ => None,
        }
    } else if let Some(lex_id) = attrs.get("lexemeId") {
        match tag {
            "Map" => Some(XmlEntity::MapEntryLex {
                entry_id,
                lexeme_id: lex_id.clone(),
            }),
            "Unmap" => Some(XmlEntity::UnmapEntryLex {
                entry_id,
                lexeme_id: lex_id.clone(),
            }),
            _ => None,
        }
    } else {
        None
    }
}

// --- DB application ---

fn json_escape(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{}\"", s))
}

async fn exec_batch(db: &Surreal<Db>, query: &str) -> Result<(), Box<dyn std::error::Error>> {
    db.query(query).await?.check()?;
    Ok(())
}

pub(crate) async fn apply_entities(
    db: &Surreal<Db>,
    entities: Vec<XmlEntity>,
) -> Result<SyncStats, Box<dyn std::error::Error>> {
    let mut stats = SyncStats::default();
    let mut stmts: Vec<String> = Vec::new();

    for entity in &entities {
        let stmt = match entity {
            XmlEntity::Source {
                id,
                shortname,
                name,
                author,
                year,
            } => {
                stats.sources_upserted += 1;
                let shortname = json_escape(shortname);
                let name = json_escape(name);
                let author = if author.is_empty() {
                    "NONE".into()
                } else {
                    json_escape(author)
                };
                let year = if year.is_empty() {
                    "NONE".into()
                } else {
                    json_escape(year)
                };
                format!(
                    "UPSERT source:{id} SET shortname = {shortname}, name = {name}, author = {author}, year = {year};"
                )
            }
            XmlEntity::Definition {
                id,
                source_id,
                text,
                lexicon,
            } => {
                stats.definitions_upserted += 1;
                let text = json_escape(text);
                let lexicon = json_escape(lexicon);
                format!(
                    "UPSERT definition:{id} SET text = {text}, lexicon = {lexicon}, source_id = {source_id};"
                )
            }
            XmlEntity::DeletedDefinition { id } => {
                stats.definitions_deleted += 1;
                format!(
                    "DELETE definition:{id}; DELETE has_definition WHERE out = definition:{id};"
                )
            }
            XmlEntity::Entry { id, description } => {
                stats.entries_upserted += 1;
                let desc = json_escape(description);
                format!("UPSERT entry:{id} SET description = {desc};")
            }
            XmlEntity::DeletedEntry { id } => {
                stats.entries_deleted += 1;
                format!(
                    "DELETE entry:{id}; DELETE has_definition WHERE in = entry:{id}; DELETE has_lexeme WHERE in = entry:{id}; DELETE in_family WHERE in = entry:{id};"
                )
            }
            XmlEntity::Lexeme {
                id,
                form,
                form_no_accent,
                form_ascii,
                description,
            } => {
                stats.lexemes_upserted += 1;
                let form = json_escape(form);
                let form_no_accent = json_escape(form_no_accent);
                let form_ascii = json_escape(form_ascii);
                let desc = json_escape(description);
                format!(
                    "UPSERT word:{id} SET form = {form}, form_no_accent = {form_no_accent}, form_ascii = {form_ascii}, description = {desc};"
                )
            }
            XmlEntity::DeletedLexeme { id } => {
                stats.lexemes_deleted += 1;
                format!("DELETE word:{id}; DELETE has_lexeme WHERE out = word:{id};")
            }
            XmlEntity::MapEntryDef {
                entry_id,
                definition_id,
            } => {
                stats.edges_created += 1;
                format!("RELATE entry:{entry_id}->has_definition->definition:{definition_id};")
            }
            XmlEntity::UnmapEntryDef {
                entry_id,
                definition_id,
            } => {
                stats.edges_deleted += 1;
                format!(
                    "DELETE has_definition WHERE in = entry:{entry_id} AND out = definition:{definition_id};"
                )
            }
            XmlEntity::MapEntryLex {
                entry_id,
                lexeme_id,
            } => {
                stats.edges_created += 1;
                format!("RELATE entry:{entry_id}->has_lexeme->word:{lexeme_id};")
            }
            XmlEntity::UnmapEntryLex {
                entry_id,
                lexeme_id,
            } => {
                stats.edges_deleted += 1;
                format!("DELETE has_lexeme WHERE in = entry:{entry_id} AND out = word:{lexeme_id};")
            }
        };
        stmts.push(stmt);

        if stmts.len() >= BATCH_SIZE {
            let batch = stmts.join("\n");
            exec_batch(db, &batch).await?;
            stmts.clear();
        }
    }

    if !stmts.is_empty() {
        let batch = stmts.join("\n");
        exec_batch(db, &batch).await?;
    }

    Ok(stats)
}

// --- Network helpers ---

async fn fetch_url(url: &str) -> Result<String, Box<dyn std::error::Error>> {
    let response = reqwest::get(url).await?.error_for_status()?;
    Ok(response.text().await?)
}

async fn fetch_xml_gz(url: &str) -> Result<String, Box<dyn std::error::Error>> {
    let response = reqwest::get(url).await?.error_for_status()?;
    let bytes = response.bytes().await?;
    let mut decoder = flate2::read::GzDecoder::new(&bytes[..]);
    let mut xml = String::new();
    decoder.read_to_string(&mut xml)?;
    Ok(xml)
}

// --- Top-level orchestrator ---

pub async fn sync(
    db: &Surreal<Db>,
    last_sync: Option<&str>,
) -> Result<(String, SyncStats), Box<dyn std::error::Error>> {
    // Fetch manifest
    let last_param = last_sync.unwrap_or("0");
    let manifest_url = format!("{MANIFEST_URL}?last={last_param}");
    eprintln!("Fetching manifest: {manifest_url}");
    let manifest_xml = fetch_url(&manifest_url).await?;
    let manifest = parse_manifest(&manifest_xml)?;

    let mut total_stats = SyncStats::default();

    // Decide: use diffs if available, otherwise full snapshot
    let urls: Vec<String> = if !manifest.diff_urls.is_empty() {
        eprintln!("Found {} diff file(s)", manifest.diff_urls.len());
        manifest.diff_urls.clone()
    } else {
        eprintln!("Using full XML snapshot (date: {})", manifest.full_date);
        // Collect full snapshot URLs in dependency order
        let mut urls = Vec::new();
        if let Some(u) = &manifest.sources_url {
            urls.push(u.clone());
        }
        if let Some(u) = &manifest.definitions_url {
            urls.push(u.clone());
        }
        if let Some(u) = &manifest.entries_url {
            urls.push(u.clone());
        }
        if let Some(u) = &manifest.lexemes_url {
            urls.push(u.clone());
        }
        if let Some(u) = &manifest.entry_definitions_url {
            urls.push(u.clone());
        }
        if let Some(u) = &manifest.entry_lexemes_url {
            urls.push(u.clone());
        }
        urls
    };

    for url in &urls {
        eprintln!("  Fetching {url}");
        let xml = fetch_xml_gz(url).await?;
        let entities = parse_xml_entities(&xml)?;
        eprintln!("    Parsed {} entities", entities.len());
        let stats = apply_entities(db, entities).await?;
        total_stats += stats;
    }

    Ok((manifest.full_date, total_stats))
}

// --- Tests ---

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_manifest_full() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Files>
  <Full date="2026-03-14">
    <Sources>https://dexonline.ro/xmldump/v5/2026-03-14-sources.xml.gz</Sources>
    <Definitions>https://dexonline.ro/xmldump/v5/2026-03-14-definitions.xml.gz</Definitions>
    <Entries>https://dexonline.ro/xmldump/v5/2026-03-14-entries.xml.gz</Entries>
    <Lexems>https://dexonline.ro/xmldump/v5/2026-03-14-lexems.xml.gz</Lexems>
    <EntryDefinitions>https://dexonline.ro/xmldump/v5/2026-03-14-entrydefinitions.xml.gz</EntryDefinitions>
    <EntryLexems>https://dexonline.ro/xmldump/v5/2026-03-14-entrylexems.xml.gz</EntryLexems>
  </Full>
  <Diffs/>
</Files>"#;

        let m = parse_manifest(xml).unwrap();
        assert_eq!(m.full_date, "2026-03-14");
        assert_eq!(
            m.sources_url.unwrap(),
            "https://dexonline.ro/xmldump/v5/2026-03-14-sources.xml.gz"
        );
        assert_eq!(
            m.definitions_url.unwrap(),
            "https://dexonline.ro/xmldump/v5/2026-03-14-definitions.xml.gz"
        );
        assert_eq!(
            m.entries_url.unwrap(),
            "https://dexonline.ro/xmldump/v5/2026-03-14-entries.xml.gz"
        );
        assert_eq!(
            m.lexemes_url.unwrap(),
            "https://dexonline.ro/xmldump/v5/2026-03-14-lexems.xml.gz"
        );
        assert_eq!(
            m.entry_definitions_url.unwrap(),
            "https://dexonline.ro/xmldump/v5/2026-03-14-entrydefinitions.xml.gz"
        );
        assert_eq!(
            m.entry_lexemes_url.unwrap(),
            "https://dexonline.ro/xmldump/v5/2026-03-14-entrylexems.xml.gz"
        );
        assert!(m.diff_urls.is_empty());
    }

    #[test]
    fn parse_manifest_with_diffs() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Files>
  <Full date="2026-03-14">
    <Sources>https://dexonline.ro/xmldump/v5/2026-03-14-sources.xml.gz</Sources>
  </Full>
  <Diffs>
    <Diff>https://dexonline.ro/xmldump/v5/diff-2026-03-13.xml.gz</Diff>
    <Diff>https://dexonline.ro/xmldump/v5/diff-2026-03-14.xml.gz</Diff>
  </Diffs>
</Files>"#;

        let m = parse_manifest(xml).unwrap();
        assert_eq!(m.full_date, "2026-03-14");
        assert_eq!(m.diff_urls.len(), 2);
        assert_eq!(
            m.diff_urls[0],
            "https://dexonline.ro/xmldump/v5/diff-2026-03-13.xml.gz"
        );
    }

    #[test]
    fn parse_source() {
        let xml = r#"<Sources>
  <Source id="42">
    <ShortName>DEX</ShortName>
    <Name>Dicționar explicativ</Name>
    <Author>Academia Română</Author>
    <Year>2009</Year>
  </Source>
</Sources>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(
            entities[0],
            XmlEntity::Source {
                id: "42".into(),
                shortname: "DEX".into(),
                name: "Dicționar explicativ".into(),
                author: "Academia Română".into(),
                year: "2009".into(),
            }
        );
    }

    #[test]
    fn parse_definition_normal() {
        let xml = r#"<Definitions>
  <Definition id="100" sourceId="42">
    <Lexicon>carte</Lexicon>
    <InternalRep>@carte@ = lucrare tipărită</InternalRep>
  </Definition>
</Definitions>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(
            entities[0],
            XmlEntity::Definition {
                id: "100".into(),
                source_id: "42".into(),
                text: "@carte@ = lucrare tipărită".into(),
                lexicon: "carte".into(),
            }
        );
    }

    #[test]
    fn parse_definition_deleted() {
        let xml = r#"<Definitions>
  <Definition id="200" sourceId="1">
    <Deleted/>
  </Definition>
</Definitions>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(
            entities[0],
            XmlEntity::DeletedDefinition { id: "200".into() }
        );
    }

    #[test]
    fn parse_entry_normal_and_deleted() {
        let xml = r#"<Entries>
  <Entry id="10">
    <Description>entry desc</Description>
  </Entry>
  <Entry id="20">
    <Deleted/>
  </Entry>
</Entries>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 2);
        assert_eq!(
            entities[0],
            XmlEntity::Entry {
                id: "10".into(),
                description: "entry desc".into(),
            }
        );
        assert_eq!(entities[1], XmlEntity::DeletedEntry { id: "20".into() });
    }

    #[test]
    fn parse_lexeme_with_normalization() {
        let xml = r#"<Lexems>
  <Lexem id="5">
    <Form>ştiinţă</Form>
    <FormNoAccent>ştiinţă</FormNoAccent>
    <Description>lex desc</Description>
  </Lexem>
</Lexems>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(
            entities[0],
            XmlEntity::Lexeme {
                id: "5".into(),
                form: "știință".into(),           // cedilla → comma-below
                form_no_accent: "știință".into(), // cedilla → comma-below
                form_ascii: "stiinta".into(),     // full ASCII fold
                description: "lex desc".into(),
            }
        );
    }

    #[test]
    fn parse_lexeme_deleted() {
        let xml = r#"<Lexems>
  <Lexem id="99">
    <Deleted/>
  </Lexem>
</Lexems>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0], XmlEntity::DeletedLexeme { id: "99".into() });
    }

    #[test]
    fn parse_map_entry_def() {
        let xml = r#"<Maps>
  <Map entryId="10" definitionId="100"/>
  <Unmap entryId="20" definitionId="200"/>
</Maps>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 2);
        assert_eq!(
            entities[0],
            XmlEntity::MapEntryDef {
                entry_id: "10".into(),
                definition_id: "100".into(),
            }
        );
        assert_eq!(
            entities[1],
            XmlEntity::UnmapEntryDef {
                entry_id: "20".into(),
                definition_id: "200".into(),
            }
        );
    }

    #[test]
    fn parse_map_entry_lex() {
        let xml = r#"<Maps>
  <Map entryId="10" lexemeId="5"/>
  <Unmap entryId="20" lexemeId="99"/>
</Maps>"#;

        let entities = parse_xml_entities(xml).unwrap();
        assert_eq!(entities.len(), 2);
        assert_eq!(
            entities[0],
            XmlEntity::MapEntryLex {
                entry_id: "10".into(),
                lexeme_id: "5".into(),
            }
        );
        assert_eq!(
            entities[1],
            XmlEntity::UnmapEntryLex {
                entry_id: "20".into(),
                lexeme_id: "99".into(),
            }
        );
    }
}
