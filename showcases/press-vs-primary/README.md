# Showcase: Press-vs-Primary Structural Omission Analysis

Built on the `lacuna-engine` Core Engine (`SmartBatcher` + `SavantClient` + `CitationFirewall`).

## Purpose
Proves why 4M-token full-dossier reasoning beats fixed top-k vector RAG: instead of retrieving single similar chunks, the engine holds complete competing primary regulatory records, statutory filings, and contemporaneous press articles side-by-side to flag what secondary accounts **omitted** and how coordinated phrases propagate across time.

## Run via Unified Showcase CLI
```bash
export SUBQ_API_KEY="your_key_here"
cargo run --release -- showcase --engine press-vs-primary
```
*(Legacy alias `--engine propaganda-analysis` is also supported.)*

Or view the pre-computed bundles (`viewer/live_dec2026_bundle.json` and `viewer/propaganda_3_8m_bundle.json`) in `viewer/index.html`.
