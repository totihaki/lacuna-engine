# Showcase: SEC Disclosure & Risk-Factor Drift Audit (`sec-disclosure-audit`)

Built on the `lacuna-engine` Core Engine (`SmartBatcher` + `SavantClient` + `CitationFirewall`).

## Purpose
Packs years of native-text **SEC EDGAR filings** (`10-K`, `10-Q`, `8-K` + `EX-99.1` press releases, `DEF 14A`) for a single issuer (default: **SVB Financial Group**, `CIK 0000719739`, 2018–March 2023) into one chronologically locked `3.6M`-token window to surface:
- **Disclosure terminology drift** across consecutive annual `10-K` and quarterly `10-Q` filings (held-to-maturity securities duration risk, uninsured deposit concentration, interest-rate sensitivity).
- **Material omissions & contradictions** contrasting upbeat `8-K` press releases and `MD&A` narratives against buried `10-K`/`10-Q` Risk Factors and balance-sheet footnotes, with every `primary_quote` deterministically verified character-for-character by `CitationFirewall`.

## Reproducing the Corpus & Running
```bash
# 1. Fetch public SEC EDGAR filings for SVB Financial (no API key required)
python3 scripts/fetch_sec_corpus.py --out data/sec_svb_3_6m.jsonl

# 2. Zero-cost token & cost preflight
cargo build --release
./target/release/lacuna-engine showcase --engine sec-disclosure-audit --input data/sec_svb_3_6m.jsonl --dry-run-tokens

# 3. Execute live 3-pass audit on SubQ Savant 1.4
export SUBQ_API_KEY="your_key_here"
./target/release/lacuna-engine showcase --engine sec-disclosure-audit --input data/sec_svb_3_6m.jsonl --max-tokens 3750000
```
Offline `--dry-run-tokens` works out of the box using the included `showcases/sec-disclosure-audit/sample_sec_svb.jsonl`.
