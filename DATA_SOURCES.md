# Data Sources, Reproducibility & Licensing

`lacuna-engine` operates exclusively on **public-domain texts**, **open-access linguistic catalogs**, and **official public statutory/regulatory publications**.

## Included Sample Corpora (Reproducible Offline)
- `showcases/sec-disclosure-audit/sample_sec_svb.jsonl` — Excerpts of public SVB Financial Group SEC EDGAR filings (`10-K`, `10-Q`, `8-K`, 2021–2023).
- `showcases/fomc-statement-audit/sample_fomc.jsonl` — Public-domain FOMC meeting transcripts vs. post-meeting press statements (2008, 2020).
- `data/sample_corpus_50k.jsonl` — Compact historical chronology & maritime dispatch sample for quick local tests.
- `showcases/edition-diff/sample_edition_diff.jsonl` — Multi-century encyclopedia excerpts (`1771` First Edition *Britannica*, `1911` 11th Edition, early-20th-century encyclopedias, and modern synthetic anchors).
- `showcases/polyglot-etymology/sample_polyglot_corpus.jsonl` — Open-licensed comparative linguistics & dictionary excerpts.

## Primary Public Sources for 3.5M–4M Scale Runs
Running `python3 scripts/fetch_sec_corpus.py --out data/sec_svb_3_6m.jsonl`, `python3 scripts/fetch_fomc_corpus.py --out data/fomc_2007_2020_3_5m.jsonl`, or `python3 scripts/build_public_corpus.py --target-tokens 3800000` (or providing your own JSONL where each line contains `doc_id`, `source`, `published_at`, `doc_type`, and `body`) reconstructs a multi-million-token dossier from:

| Source Collection | Era / Scope | License / Legal Basis | Upstream Origin |
|---|---|---|---|
| **SEC EDGAR Corporate Filings** (`10-K`, `10-Q`, `8-K` + `EX-99.1`, e.g., SVB Financial Group `CIK 0000719739`) | 2018–2023 | US Public Government Records (17 CFR / EDGAR open access) | `data.sec.gov` & `sec.gov/Archives/edgar` |
| **Federal Reserve FOMC Transcripts & Press Statements** (`FOMC*meeting.pdf`, `FOMC*confcall.pdf`, `monetary*.htm`) | 2007–2009, 2019–2020 | US Federal Government Public Domain (17 U.S.C. § 105) | `federalreserve.gov/monetarypolicy/` |
| *Niles' Weekly Register*, *Annual Register*, *London Gazette*, *Gentleman's Magazine* (via Internet Archive) | 1750s–1860s | US/UK Public Domain (pre-1929) | `archive.org` full-text items |
| Pre-1928 Public-Domain Books (Monetary, Constitutional, Philology, Natural Philosophy treatises) | 1518–1927 | Public Domain (pre-1929) | `archive.org` / Project Gutenberg |
| *Encyclopædia Britannica* (1st Ed. 1771, 11th Ed. 1911) | 1771, 1911 | Public Domain | Digitized public-domain scans |
| **CLDF / Open-Linguistics Assets** (*Concepticon*, *Glottolog*, *WALS*, *ASJP*, *CLTS*, *NorthEuraLex*, *OMW*, *Monier-Williams Sanskrit*, *Unicode Unihan*) | Multi-family | CC-BY-4.0 / CC0 / Unicode License | `cldf-clts`, `concepticon.clld.org`, `glottolog.org`, `unicode.org` |
| **Delpher** (*Royal Library of the Netherlands* historical Dutch newspapers, `1618–1920s`) | Historical press | Public-domain source texts; metadata/API usage subject to KB Delpher terms | `delpher.nl` *(non-redistributed raw cache; fetch directly under KB terms if expanding archives)* |

## Adding Your Own Domain JSONL
Create any UTF-8 JSONL file where each line matches:

```json
{"doc_id":"D0001","source":"MyArchive/doc1","published_at":"1911-01-01T00:00:00Z","doc_type":"primary_source","body":"Full document text..."}
```

Then run a **$0 cost** preflight token & cost check before touching any paid API:

```bash
./target/release/lacuna-engine corpus-run --input my_corpus.jsonl --max-tokens 3850000 --dry-run-tokens
```
