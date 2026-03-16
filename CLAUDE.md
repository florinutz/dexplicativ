# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

`dexplicativ` is a fast offline Romanian dictionary CLI (binary: `dex`). It imports data from the dexonline.ro MySQL dump into an embedded SurrealDB database and provides instant lookups with diacritics-transparent search.

## Build & Test

```bash
cargo build                        # Debug build
cargo build --release              # Release build (LTO, stripped)
cargo test                         # All tests
cargo test -- --nocapture          # Tests with output
cargo test markup::tests           # Run tests in a specific module
cargo test parse_simple_values     # Run a single test by name
```

## Architecture

Lib+bin crate, async runtime (tokio). Library: `dexplicativ` (`src/lib.rs`). Binary: `dex` (`src/main.rs` → `cli::dispatch()`).

### Data Flow

1. **Import** (`dex update`): MySQL dump → streaming line parser → batch SurrealQL INSERT/RELATE → embedded RocksDB
2. **Lookup** (`dex <word>`): normalize input → exact match on `form` → fallback to `form_ascii` → fallback to `definition.lexicon` → render output

### Modules

- **cli/** — Clap derive structs (`Cli`, `Commands`) and subcommand handlers. Default command (no subcommand) is word lookup.
- **db/** — SurrealDB embedded connection (kv-rocksdb), schema definitions, query functions. Namespace/db both named `"dexplicativ"`.
- **importer/mysql_dump.rs** — Streaming parser for MySQL `INSERT INTO` statements. Only imports 10 specific tables. Batch size: 5000 rows.
- **importer/xml_v5.rs** — Placeholder for incremental XML v5 feed updates.
- **render/** — Three output modes: `terminal` (colored with owo-colors), `plain`, `json`. Auto-detected via TTY check.
- **search/normalize.rs** — Diacritics handling: `fix_cedilla()` normalizes ş→ș/ţ→ț, `to_ascii()` folds all Romanian diacritics to ASCII and strips stress markers.
- **markup.rs** — Parses dexonline internal representation: `@bold@`, `$italic$`, `#abbrev#`.

### Graph Data Model

SurrealDB stores entities (word, entry, definition, source, tree, meaning, relation) and edges as RELATION tables:
- `entry →has_definition→ definition`
- `entry →has_lexeme→ word`
- `entry →in_family→ tree`

Lookup traverses: `word ←has_lexeme← entry →has_definition→ definition`, then resolves `source` by ID.

## Key Design Decisions

- SurrealDB embedded mode (kv-rocksdb) — no external DB process needed
- Schema applied in two phases: tables first (fast import), indexes after (BM25 fulltext + standard)
- SurrealDB `dexplicativ_analyzer` with `ascii` filter enables diacritics-transparent full-text search
- Auto-detect TTY for output format (color vs plain vs JSON)
- Data stored in XDG data dir (`~/.local/share/dex/`)
- MySQL NULL mapped to empty string during import

## Romanian Diacritics

Normalize cedilla forms (ş/ţ U+015F/U+0163) to comma-below (ș/ț U+0219/U+021B). ASCII folding: ș→s, ț→t, ă→a, â→a, î→i. Stress markers (`'`) are stripped.

## Data Source

Primary: dexonline.ro MySQL dump (372MB gzipped, 70+ tables — only 10 imported).
Incremental: XML v5 feed for updates (not yet implemented).
