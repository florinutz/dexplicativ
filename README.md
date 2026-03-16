# dexplicativ

[![CI](https://github.com/florinutz/dexplicativ/actions/workflows/ci.yml/badge.svg)](https://github.com/florinutz/dexplicativ/actions/workflows/ci.yml)

Lightning-fast offline Romanian dictionary CLI. Imports data from [dexonline.ro](https://dexonline.ro) and provides instant lookups with diacritics-transparent search.

## Features

- **Instant lookups** — 77-91ms on release builds
- **Diacritics-transparent search** — `dex mamaliga` finds `mămăligă`
- **Fully offline** — embedded SurrealDB with RocksDB backend, no network needed after import
- **Colored terminal output** — with automatic plain text fallback when piped
- **JSON output** — `--json` flag for programmatic use
- **316K+ words**, 1.1M+ definitions from dexonline.ro

## Installation

### From source

```bash
git clone https://github.com/florinutz/dexplicativ.git
cd dexplicativ
cargo install --path .
```

### Build locally

```bash
cargo build --release
# Binary at target/release/dex
```

## Quick start

```bash
# Download and import the dexonline.ro database (~30 min first time)
dex update

# Look up a word
dex casă

# Diacritics-transparent search
dex stiinta    # finds știință

# JSON output
dex casă --json

# Generate shell completions
dex completions bash > ~/.local/share/bash-completion/completions/dex
```

## Data source

All dictionary data comes from [dexonline.ro](https://dexonline.ro), a free Romanian dictionary project. The `dex update` command downloads their MySQL dump (355MB compressed) and imports 10 tables into a local embedded database.

## License

[MIT](LICENSE)
