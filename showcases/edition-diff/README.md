# Showcase Engine 2: 255-Year Encyclopedia Edition-Diff Audit (`1771 → 2026`)

Built on the `mimir-savant-bridge` Core Engine (`SmartBatcher` + `SavantClient` + `CitationFirewall`).

## Purpose
Compares multi-century reference strata across **1771** (*Encyclopædia Britannica* 1st Ed.), **1842** (7th Ed.), **1911** (11th Ed.), **1920** (*Encyclopedia Americana*), **1921** (*Collier's*), **1922** (*Britannica* 12th Ed.), and **2026** (*Wikipedia*) in a single `328K`-token pass (`147` strata documents, `99.9%` prefix cache hits, `0` CitationFirewall rejections).

## Run via Unified Showcase CLI
```bash
export SUBQ_API_KEY="your_key_here"
cargo run --release -- showcase --engine edition-diff --input path/to/edition_strata.jsonl
```
View pre-computed results in Tab 3 (`255-Year Edition Diff (1771→2026)`) of `viewer/index.html`.
