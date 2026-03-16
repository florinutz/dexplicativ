# dexplicativ — Status Report & Architecture Discussion

## Current State

### What works (Phase 1 MVP)
- `dex update` — downloads 355MB MySQL dump from dexonline.ro, streams/parses 10 tables, imports into embedded SurrealDB (RocksDB), builds indexes. Takes ~30 min.
- `dex <word>` — instant lookup (77-91ms release, ~800ms cold start). Colored terminal output with dexonline markup rendering.
- `dex <word> --json` — JSON output for programmatic use.
- Diacritics-transparent search: `dex mamaliga` finds `mămăligă`, `dex stiinta` finds `știință`.
- Auto plain text when piped (no ANSI codes).
- Stress markers (`'`) stripped from display output.
- 19 unit tests passing (markup parser, diacritics normalizer, SQL parser).

### Import statistics
- 113 sources
- 250,088 entries
- 316,685 lexemes (words)
- 1,183,539 definitions
- 449,426 meanings
- 225,353 trees
- 2,082,013 relations
- **SurrealDB on disk: 535MB** (from 355MB compressed / ~1.7GB uncompressed SQL dump)

### Data flow
```
dex update
  → Downloads dex-database.sql.gz (355MB) from dexonline.ro
  → Streams line-by-line, parses INSERT statements
  → Filters to 10 tables (out of 70+ in dump):
      Source, Definition, Lexeme, Entry, EntryDefinition,
      EntryLexeme, Tree, TreeEntry, Relation, Meaning
  → Batch INSERT INTO SurrealDB (5000 rows/batch, JSON format)
  → Builds indexes post-import
  → Stores in ~/.local/share/dex/surreal/ (RocksDB)

dex <word>
  → fix_cedilla(term) + to_ascii(term)
  → SELECT * FROM word WHERE form = $term (indexed, ~3ms)
  → fallback: WHERE form_ascii = $term (indexed, ~3ms)
  → fallback: lookup_by_lexicon on definition.lexicon
  → Graph traversal via edge tables:
      word ← has_lexeme ← entry → has_definition → definition
  → Render: terminal (colored) / plain (piped) / JSON (--json)
```

---

## What SurrealDB Brings Us

### Currently used
- **Embedded mode** (kv-rocksdb) — no daemon process, binary IS the database
- **Graph edges** — has_lexeme, has_definition, in_family for word→entry→definition traversal
- **Indexes** — form + form_ascii for instant exact-match and diacritics-transparent lookups
- **Schemaless flexibility** — easy to add new fields without migrations
- **Custom analyzer** — `dex_analyzer` with blank/class tokenizers + lowercase/ascii filters (defined but not yet used in queries)

### NOT using yet (but SurrealDB can do)
- **Full-text BM25 search** on definitions (removed indexes because they took too long to build during import)
- **Native graph traversal syntax** (`->edge->`) — we query edges manually via in/out string fields because we used INSERT instead of RELATE for import speed
- **Recursive graph queries** (v2.1+) — perfect for etymology chains, word families
- **Computed fields** — could derive inflection tables dynamically
- **Fuzzy matching** — edgengram analyzers for "did you mean?" functionality
- **Live queries / changefeeds** — real-time update notifications
- **SurrealDB v3.0** is out (we're on v2.6.3) — better indexing, native API definitions, file storage

---

## The Data Distribution Problem

### The problem
Asking users to wait 30 minutes while their laptop grinds through MySQL→SurrealDB conversion is a non-starter for adoption.

### What dexonline offers

| Channel | Details |
|---|---|
| **MySQL dump** | `dex-database.sql.gz` (355MB). Full dump, no versioning signals. Updated periodically, no schedule. |
| **Update5 API** | `update5.php?last=YYYY-MM-DD` — weekly differential XML exports. 8 categories. Current supported protocol. |
| **GitHub** | No releases, no CI artifacts. Just PHP source code. |

### Proposed solutions

**Option A: GitHub Releases + RocksDB tarball (simplest)**
- Monthly GitHub Action fetches MySQL dump, converts to SurrealDB, tarballs the RocksDB dir, publishes as release.
- Users download + extract in ~30s. Free, trusted.

**Option B: Cloudflare R2 + RocksDB tarball**
- Same ETL but hosted on R2 object storage. Zero egress fees. Better for high download volume or custom URLs.

**Option C: SurrealQL export on GitHub Releases**
- Ship a .surql.gz text export instead of raw RocksDB files. More portable (not tied to RocksDB version), but import still takes minutes.

**Option D: Snapshot + Update5 incremental (gold standard)**
- Initial download is a RocksDB snapshot, then weekly XML diffs via update5.php keep it current. Best UX but most complex.

### Where to run the ETL

| Runner | Notes |
|---|---|
| **GitHub Actions** | Free for public repos. Scheduled cron. Zero infra to maintain. |
| **Own server / VPS** | More control, requires manual setup. |
| **Cloudflare Workers** | 30-min conversion may exceed time limits. |

### Free hosting for open source

| Service | Free tier |
|---|---|
| **GitHub Releases** | 2GB per file, unlimited releases |
| **Cloudflare R2** | 10GB storage, 10M reads/mo free, zero egress |
| **Backblaze B2** | 10GB free (+ Cloudflare CDN = free bandwidth) |

---

## What SurrealDB Unlocks (Thinking Big)

| Capability | What it enables | SurrealDB feature |
|---|---|---|
| **Recursive etymology** | `dex --etymology casă` traces Latin → Romanian chains to any depth | Recursive graph traversal (v2.1+) |
| **Word family trees** | `dex --family merge` shows all words in the family | Bidirectional graph walks |
| **Fuzzy "did you mean"** | `dex csaa` → "Did you mean: casă?" | edgengram analyzer |
| **Full-text definition search** | `dex --reverse "instrument de calculat"` → calculator | BM25 search index |
| **Cross-dictionary compare** | `dex --compare casă` shows DEX vs NODEX vs DOOM | Graph query grouped by source |
| **Synonym/antonym graphs** | `dex --synonyms bun` returns full synonym network | Relation → meaning → tree traversal |
| **Personal vocabulary** | `dex save casă` + `dex quiz` for spaced repetition | SurrealDB tables for user data |
| **Computed inflection tables** | Formatted paradigm tables for any word | Computed fields + comfy-table |
| **Offline API mode** | `dex serve` for browser extensions, mobile apps, Raycast | SurrealDB v3.0 DEFINE API |
| **Multi-user TUI** | Auth scopes for personal data in shared installations | SurrealDB auth system |

---

## Open Decisions
1. Data distribution strategy (A/B/C/D above)
2. ETL runner (GitHub Actions vs other)
3. SurrealDB version upgrade (v2 → v3)
4. Which "thinking big" features to prioritize for Phase 2
5. Whether to fix native graph traversal (RELATE) vs keep current string-based edge queries
