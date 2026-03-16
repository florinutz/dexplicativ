# CLAUDE.md

## Project Overview

`dexplicativ` is a fast offline Romanian dictionary CLI (binary: `dex`). It imports data from the dexonline.ro MySQL dump into an embedded SurrealDB database and provides instant lookups with diacritics-transparent search.

## Build & Test

```bash
cargo build              # Debug build
cargo build --release    # Release build (LTO, stripped)
cargo test               # All tests
cargo test -- --nocapture  # Tests with output
```

## Architecture

Lib+bin crate with modules:

- **cli/** — Clap derive structs and subcommand handlers
- **db/** — SurrealDB embedded connection, schema, queries
- **importer/** — MySQL dump streaming parser, XML v5 incremental updates
- **render/** — Output formatting: colored terminal, plain text, JSON
- **search/** — Diacritics normalization (Romanian ș/ț/ă/â/î ↔ ASCII)
- **markup.rs** — dexonline markup parser (@bold@, $italic$, #abbrev#)

## Key Design Decisions

- SurrealDB embedded mode (kv-rocksdb) — no external DB process needed
- Graph edges for relationships (synonyms, antonyms, etymology, word families)
- SurrealDB `ascii` analyzer for diacritics-transparent full-text search
- Auto-detect TTY for output format (color vs plain vs JSON)
- Data stored in XDG data dir (`~/.local/share/dex/`)

## Romanian Diacritics

Normalize cedilla forms (ş/ţ) to comma-below (ș/ț). ASCII folding: ș→s, ț→t, ă→a, â→a, î→i.

## Data Source

Primary: dexonline.ro MySQL dump (372MB gzipped, 70+ tables).
Incremental: XML v5 feed for updates.
