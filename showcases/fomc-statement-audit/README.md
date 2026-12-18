# Showcase: Federal Reserve FOMC Statements vs. Verbatim Transcripts (`fomc-statement-audit`)

Built on the `lacuna-engine` Core Engine (`SmartBatcher` + `SavantClient` + `CitationFirewall`).

## Purpose
Packs five crisis/inflection years of **Federal Open Market Committee (FOMC)** records (`2007–2009` Global Financial Crisis + `2019–2020` Repo/COVID shock) into a single chronologically locked `3.4M+`-token window — pairing closed-door verbatim meeting & conference-call transcripts (`fomc_transcript`) against same-day and subsequent public post-meeting press statements (`fomc_statement`):
- **Internal-to-public framing drift** across cycles (e.g., subprime containment vs. systemic spillover, tri-party repo / Lehman / AIG liquidity stress, and emergency zero-bound pivots).
- **Causal omission & contradiction detection** enforcing strict forward-in-time causality (`outlet_date >= primary_date`) and 3-tier verbatim quote verification via `CitationFirewall`.

## Reproducing the Corpus & Running
```bash
# 1. Fetch public-domain FOMC transcripts & press statements from federalreserve.gov (no API key required)
python3 scripts/fetch_fomc_corpus.py --out data/fomc_2007_2020_3_5m.jsonl --sample-out showcases/fomc-statement-audit/sample_fomc.jsonl

# 2. Zero-cost token & cost preflight
cargo build --release
./target/release/lacuna-engine showcase --engine fomc-statement-audit --input data/fomc_2007_2020_3_5m.jsonl --dry-run-tokens

# 3. Execute live 3-pass audit on SubQ Savant 1.4
export SUBQ_API_KEY="your_key_here"
./target/release/lacuna-engine showcase --engine fomc-statement-audit --input data/fomc_2007_2020_3_5m.jsonl --max-tokens 3750000
```
Offline `--dry-run-tokens` works out of the box using the included `showcases/fomc-statement-audit/sample_fomc.jsonl`.
