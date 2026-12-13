# Showcase Engine 1: Propaganda & Structural Omission Analysis

Built on the `mimir-savant-bridge` Core Engine (`SmartBatcher` + `SavantClient` + `CitationFirewall`).

## Purpose
Proves why 4M-token full-dossier reasoning beats fixed top-k vector RAG: instead of retrieving single similar chunks, the engine holds complete competing primary gazettes, diplomatic cables, and statutory decrees side-by-side to flag what secondary accounts **omitted** and how coordinated phrases propagate across time.

## Run via Unified Showcase CLI
```bash
export SUBQ_API_KEY="your_key_here"
cargo run --release -- showcase --engine propaganda-analysis
```
Or view the pre-computed bundles (`viewer/live_dec2026_bundle.json` and `viewer/demo_bundle.json`) in Tabs 1–2 of `viewer/index.html`.
