# Lacuna (`lacuna-engine`)

[![CI](https://github.com/totihaki/lacuna-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/totihaki/lacuna-engine/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-2021-orange)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
![BuiltWithSavant](https://img.shields.io/badge/SubQ%20Savant%201.4-4M%20Context-e2b062)

**A Rust whole-corpus forensic audit engine for detecting structural omissions (*lacunae*), cross-document contradictions, and terminology drift across up to `4M` tokens in a single prefix-cached pass.**

> *Vector RAG retrieves what you already know to ask for. Holding an entire archive in one chronological window reveals what an account left out.*

![Lacuna 4M Forensic Viewer](docs/viewer_preview.png)

`lacuna-engine` packs up to **3.98M tokens** of primary documents (SEC EDGAR filings, encyclopedia editions, regulatory records, contemporaneous press, or multilingual lexicons) into a deterministic chronological prefix, runs **three prefix-cached analytical passes** (`Entities` → `Framing` → `Omissions & Contradictions`) on `subq-savant-1.4`, and gates every output through a **zero-trust 3-tier Rust `CitationFirewall`** (`Exact` / `NormalizedExact` / `Rejected`) before exporting bundles or committing to SurrealDB.

---

## How SubQ Savant Is Used

1. **4M Single-Pass Chronological Packing (`SmartBatcher`):** Packs 95–414 full documents (`2.75M–3.85M` tokens) into one locked chronological context window on `subq-savant-1.4` so contradictory claims separated by `>1M` tokens co-reside in a single attention pass without chunking or blind RAG.
2. **Prefix-Cached 3-Pass Synthesis (`99.99%+` Cache Hit):** Executes `Entities` (Pass 1) → `Framing Drift` (Pass 2) → `Structural Omissions` (Pass 3) over the identical locked prefix with uniform `reasoning_effort`, achieving **`99.990%–99.997%` prefix cache reuse** and cutting TTFT by **`3.3×–6.3×`**.
3. **Empirically Justified Long Context (`0/3` Sub-4M Wall):** On our 12-needle `3.85M` span ladder, a strong 550B `1M`-window comparator collapsed to `0/3` on `S3` (`0.5–1M`) and `S4` (`>1M`) spans under map-reduce, and blind vector RAG scored `0/12`, whereas `subq-savant-1.4` achieved **`12/12` (`100%`) across two consecutive trials with `0/4` (`0.0%`) false positives** on agreeing negative controls.

---

## Who It Is For

- **Financial, Legal & Regulatory Reviewers (`sec-disclosure-audit`):** Cross-check upbeat `8-K` press releases and `MD&A` narratives against multi-year `10-K`/`10-Q` Risk Factors and balance-sheet footnotes spanning `2.75M+` tokens.
- **Historians, Archivists & Digital Humanists (`edition-diff`):** Diff multi-century editions of reference works (`1771` vs `1911` *Britannica*, `1920` *Americana*, `2026` *Wikipedia*) alongside primary scientific/monetary treatises in one window to trace paradigm erasures.
- **Investigative Journalists & Press Analysts (`press-vs-primary`):** Contrast contemporaneous press articles against primary statutory/regulatory records and research preprints to surface omitted evidence.
- **Comparative Linguists & Lexicographers (`polyglot-etymology`):** Align structured cross-family datasets (*Concepticon*, *Glottolog*, *WALS*, *ASJP*, *CLTS*, *NorthEuraLex*, *OMW*, *Monier-Williams Sanskrit*, *Unicode Unihan*) with 19th-century comparative grammars.

---

## Quickstart (3 Commands)

All offline unit/integration tests (`12/12`), embedded SurrealDB `CitationFirewall` checks, `$0` token preflight, and the interactive bundle viewer run **without any API key or external database**.

```bash
# 1. Verify 3-tier CitationFirewall (Exact/NormalizedExact/Rejected) & mock SSE streaming offline
cargo test

# 2. Explore prebuilt 2.75M–3.74M forensic bundles in the browser (no key needed)
make demo        # opens http://127.0.0.1:8099
# Or without `make` (Windows / minimal environments):
python3 -m http.server 8099 --directory viewer

# 3. Build release binary & estimate packed tokens / projected USD cost ($0 API call)
cargo build --release
./target/release/lacuna-engine showcase --engine sec-disclosure-audit --dry-run-tokens
```

### Running on Your Own Corpus or Reproducing SVB EDGAR (`Requires Rust + SUBQ_API_KEY`)

1. Copy `.env.example` to `.env` and set `SUBQ_API_KEY=...` (SurrealDB is optional and enabled only when `--surreal-url` or `SURREAL_WS_URL` is passed).
2. Fetch public SVB Financial SEC EDGAR filings (no SEC key needed) or build a public-domain JSONL (`doc_id`, `source`, `published_at`, `doc_type`, `body` — see [DATA_SOURCES.md](DATA_SOURCES.md)):
   ```bash
   python3 scripts/fetch_sec_corpus.py --out data/sec_svb_3_6m.jsonl
   # or: python3 scripts/build_public_corpus.py --target-tokens 3600000 --out data/public_3_6m.jsonl
   ```
3. Run a `$0` preflight token/cost check, then execute and audit:
   ```bash
   cargo build --release
   ./target/release/lacuna-engine showcase --engine sec-disclosure-audit --input data/sec_svb_3_6m.jsonl --dry-run-tokens
   ./target/release/lacuna-engine showcase --engine sec-disclosure-audit --input data/sec_svb_3_6m.jsonl --max-tokens 3750000 --output-json viewer/custom_bundle.json
   python3 scripts/audit_bundle.py --bundle viewer/custom_bundle.json --corpus data/sec_svb_3_6m.jsonl --check
   ```

---

## Architecture: Core Engine & Built-In Showcases

As detailed in [ENGINES_BRIEFING.md](ENGINES_BRIEFING.md), the Rust core lives in `src/`, paired with four built-in `--showcase` engines (`./target/release/lacuna-engine showcase --list`):

```text
[Public JSONL / SEC EDGAR / SurrealDB]
          │
          ▼  SmartBatcher (src/batcher.rs · chronological lock up to 3.85M–3.98M tokens)
  Locked Deterministic Prefix
          │
          ├── Pass 1 (Cold)  : Entities & Mentions        (uniform reasoning_effort)
          ├── Pass 2 (Cached): Framing & Terminology Drift (99.994%–99.997% cache hit)
          └── Pass 3 (Cached): Structural Omissions        (99.990%–99.994% cache hit)
          │
          ▼  3-Tier Rust CitationFirewall (src/firewall.rs)
             1. Tier 1 (Exact): Trimmed verbatim substring match + ~180-char context capture
             2. Tier 2 (NormalizedExact): OCR hyphen rejoining + long-s (ſ→s) + quote/space norm
             3. Tier 3 (Rejected): Drops paraphrases & unknown DOC_IDs into rejected_audit_log
             4. Atomic UPSERT / INSERT RELATION ON DUPLICATE KEY UPDATE (SurrealDB 4.1)
          │
          ▼
[JSON DemoBundle + 4M Span Viewer]  +  [Optional SurrealDB 4.1 Graph (`QUANTIZER BINARY` + `BM25` + `+weight`)]
```

1. **`sec-disclosure-audit`** ([guide](showcases/sec-disclosure-audit/README.md)): Packs 107 public SEC EDGAR filings (`10-K`, `10-Q`, `8-K` + `EX-99.1`, `DEF 14A`) for **SVB Financial Group (`2018–March 2023`)** to contrast upbeat `8-K` releases against buried Risk Factors.
2. **`edition-diff`** ([guide](showcases/edition-diff/README.md)): Tracks terminology shifts and witness erasure across *Britannica* `1771`, `1911`, `1920` *Americana*, `2026` *Wikipedia*, and primary scientific/monetary works.
3. **`press-vs-primary`** ([guide](showcases/press-vs-primary/README.md), alias `propaganda-analysis`): Contrasts contemporaneous Dec 2026 press coverage against regulatory filings and research preprints.
4. **`polyglot-etymology`** ([guide](showcases/polyglot-etymology/README.md)): Jointly analyzes modern CLDF/Unihan typological tables alongside 19th-century comparative grammars.

---

## Empirical Evidence & Audit Transparency

### 1. Built-In Showcases on `subq-savant-1.4` (`2.75M–3.74M` Token Runs)

Recorded in `benchmarks/results.jsonl` and `viewer/*_bundle.json`:

| Showcase | Docs | Pass 1 Tokens | Cache Hit (P2 / P3) | TTFT Speedup | Latency (Total) | Est. 3-Pass Cost (`$/Finding`) | 3-Tier Firewall (`Cand → Exact + Norm / Rej`) |
|---|---:|---:|---:|---:|---:|---:|---|
| **`sec-disclosure-audit`** *(SVB)* | 107 | `2,747,215` | `99.994% / 99.990%` | `57.6s → 9.2s` (**`6.28×`**) | `548.6s` | `$0.330` (**`$0.0236`**) | `18 → 14 Exact + 0 Norm` (`4` blocked) |
| **`edition-diff`** *(`1771→2026`)* | 377 | `3,482,952` | `99.994% / 99.993%` | `112.1s → 28.3s` (**`3.96×`**) | `662.4s` | `$0.418` (**`$0.0464`**) | `15 → 2 Exact + 7 Norm` (`6` blocked) |
| **`press-vs-primary`** *(Dec 2026)* | 414 | `3,422,235` | `99.997% / 99.994%` | `185.4s → 30.5s` (**`6.07×`**) | `566.5s` | `$0.411` (**`$0.0274`**) | `16 → 15 Exact + 0 Norm` (`1` blocked) |
| **`polyglot-etymology`** | 95 | `3,736,918` | `99.994% / 99.993%` | `104.6s → 31.6s` (**`3.31×`**) | `531.9s` | `$0.448` (`$0.2242`) | `6 → 0 Exact + 2 Norm` (`4` blocked) |

### 2. Deterministic Quote & Span Audit (`scripts/audit_bundle.py --check`)

Every retained `omits_fact` claim in all four bundles passes `audit_bundle.py --check` (`100.0%` verified, `0` unverified):

| Bundle | Verified Retained | Median Span | Findings `> 128K` | Findings `> 1M` |
|---|---|---:|---:|---:|
| **`sec_disclosure_3_6m_bundle.json`** | **`14 / 14` (`100.0%`)** | `340,872` tok | **`81.8%`** | **`18.2%`** |
| **`edition_diff_3_7m_bundle.json`** | **`9 / 9` (`100.0%`)** | `356,404` tok | **`76.5%`** | **`41.2%`** |
| **`press_vs_primary_3_4m_bundle.json`** | **`15 / 15` (`100.0%`)** | `59,966` tok | **`29.2%`** | `0.0%` |
| **`polyglot_3_6m_bundle.json`** | **`2 / 2` (`100.0%`)** | `2,765,429` tok | **`50.0%`** | **`50.0%`** |

### 3. Context-Size Model Ladder, Negative Controls & Fair RAG Baseline (`scripts/span_ladder_eval.py`)

We tested 12 contradictory pairs across 4 span distances (**S1** `<100K`, **S2** `205K–470K`, **S3** `688K–939K`, **S4** `1.52M–3.66M` tokens) inside a `~3.86M`-token corpus, plus **4 agreeing negative-control pairs (`NC1–NC4`)** to measure False Positive Rate (`benchmarks/span_ladder_results.json`):

| Model / Architecture | Effective Window | C1 Native Window | C2 Map-Reduce (`3.86M`) | S1 | S2 | S3 | S4 | Neg-Control FPR |
|---|---|---:|---:|---:|---:|---:|---:|---|
| **Local Vector RAG Top-10** (`nomic-embed-text-v1.5`, **blind audit**) | `2,919` chunks | — | **`0 / 12` (`0.0%`)** | `0/3` | `0/3` | `0/3` | `0/3` | — |
| **Local Vector RAG Top-10** (**topic-hinted**, knowing what to ask) | `2,919` chunks | — | **`12 / 12` (`100%`)** | `3/3` | `3/3` | `3/3` | `3/3` | — |
| `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free` (`128K`) | `106,495` tok | `0 / 3` (`0.0%`) | `1 / 12` *(ceil `2/12`)* | `1/3` | `0/3` | `0/3` | `0/3` | — |
| `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free` (`256K`) | `211,810` tok | `0 / 3` (`0.0%`) | `0 / 12` *(ceil `3/12`)* | `0/3` | `0/3` | `0/3` | `0/3` | — |
| `nvidia/nemotron-3-ultra-550b-a55b:free` (`~500K`) | `479,864` tok | **`5 / 5` (`100.0%`)** | **`4 / 12`** *(ceil `4/12`)* | `3/3` | `1/3` | `0/3` | `0/3` | — |
| `nvidia/nemotron-3-ultra-550b-a55b:free` (`1M`, 2 trials) | `904,305` tok | `6/6` (T1), `0/6` (T2) | **`3 / 12`** *(ceil `4/12`)* | `2/3` | `1/3` | `0/3` | `0/3` | — |
| **`subq-savant-1.4` (Trial 1, 4M)** | **`3,846,468` tok** | **`12 / 12` (`100.0%`)** | — | **`3/3`** | **`3/3`** | **`3/3`** | **`3/3`** | — |
| **`subq-savant-1.4` (Trial 2 + Neg Controls)** | **`3,854,729` tok** | **`12 / 12` (`100.0%`)** | — | **`3/3`** | **`3/3`** | **`3/3`** | **`3/3`** | **`0 / 4` (`0.0%` FPR)** |

- **Takeaway:** `subq-savant-1.4` holds **`12/12` (`100%`) stability across two independent 3.85M trials** with **`0.0%` false positives** on agreeing control pairs (cost: **`$0.3855` per 1-pass sweep / `$0.0321` per verified contradiction**), whereas `nemotron-3-ultra` collapsed from `6/6` to `0/6` on Trial 2 near its `904K` ceiling and hit a hard **`0/3` wall on `S3` & `S4`** under map-reduce.

---

## Selected Verified Findings (Real `2.75M–3.74M` Pass Outputs)

Every finding below is deterministically grounded by `CitationFirewall` (`Exact` or `NormalizedExact`) and inspectable alongside rejected paraphrases in `make demo`:

### 1. SEC Disclosure Audit — SVB Financial (`sec-disclosure-audit` · `2.75M` tokens, `107` filings)
- **Pre-Collapse AFS Bond Reversal (`S0101` `SVB_8-K_2023-03-08` vs. `S0100` `SVB_10-K_2023-02-24`):** Twelve days after filing its `10-K` asserting *"we do not intend to sell any of our securities in an unrealized loss position prior to recovery of our amortized cost basis"*, SVB's March 8 `8-K` announced the emergency loss sale of its AFS portfolio (`Tier 1 Exact`, alongside Pass 2 capturing the exact framing reversal on `2023-03-08`).
- **Uninsured Deposit Concentration (`S0096` `SVB_10-Q_2022-11-07` vs. `S0100` `SVB_10-K_2023-02-24`):** Exact disclosure of `$151.5 billion` and `$166.0 billion` in U.S. deposits exceeding FDIC insurance limits (`Tier 1 Exact`).
- **Deposit Growth vs. Capital Ratios (`S0077` `SVB_10-Q_2021-08-06` vs. `S0085` `SVB_10-K_2022-03-01`):** *"The increase in on-balance sheet deposits also increases our assets and accordingly decreases our capital ratios for which assets (both total and risk-weighted) is the denominator."* (`Tier 1 Exact`).
- *Firewall Proof:* `4` paraphrased quotes (e.g. rewording `ACL` as `allowance for loan losses`) were caught and logged in `rejected_audit_log`; `14/14` (`100%`) retained claims verified exact.

### 2. 255-Year Encyclopedia Drift (`edition-diff` · `3.48M` tokens, `377` docs · `41.2%` spanning `>1M` tokens)
- **Aether & Corpuscle Erasure (`ED_0171` / `ED_0174` *2026 Wikipedia* vs. `ED_BK_0001` Whittaker / `ED_BK_0026` J.J. Thomson):** Surfaces Thomson's original *"corpuscle"* framing (*"I have proposed the name corpuscle for these units of negative electricity"*) and Whittaker's luminiferous aether thesis compressed into brief historical disambiguations (`Tier 2 NormalizedExact`).
- **Patent Caveat & Inflation Distinction (`ED_0203` vs. `ED_0252` *1920 Americana*; `ED_0181` vs. `ED_0219` *1922 Britannica*):** Captures the forgotten 19th-century patent *caveat* mechanism and the classical distinction between monetary inflation vs. scarcity-driven price rises (`Tier 1 Exact`).
- *Firewall Proof:* `6` unverified claims logged and dropped; `9/9` (`100%`) retained claims verified (`2` Exact, `7` NormalizedExact).

### 3. Contemporaneous Press vs. Primary Records (`press-vs-primary` · `3.42M` tokens, `414` docs)
- **AI Code-Injection Reporting vs. Verification Research (`D0232` *BBC Business* vs. `D0006` *arXiv*):** Reports a viral flaw while omitting the primary research finding: *"AI4Code models have made "vibe-coding" routine, yet the correctness of AI-generated code still rests on testing, not verification."* (`Tier 1 Exact`).
- **UK Visa Shortage Story vs. Concurrent US H-2B Rule (`D0261` vs. `D0096` *US Federal Register*):** Contrasts contemporaneous UK construction-visa coverage against simultaneous US expansion of `64,716` H-2B visas (`Tier 1 Exact`).
- *Firewall Proof:* `15/15` (`100%`) exact quotes retained; `1` paraphrased quote blocked.

### 4. Comparative Linguistics (`polyglot-etymology` · `3.74M` tokens, `95` docs · `2.77M` median span)
- **Typological Catalogs vs. 19th-Century Grammars (`P0003`/`P0005` *Concepticon / Glottolog / WALS / CLTS* vs. `P0014`/`P0026`):** Retains `2/2` `NormalizedExact` cross-family witnesses spanning `2.77M` median tokens while automatically blocking `4` cross-book/paraphrased citations in `rejected_audit_log`.

---

## When to Use Lacuna vs. Vector RAG (Limitations & Honesty)

- **Designed for unknown-unknown discovery, not fast lookup:** If you already know the exact entity or clause to check, topic-hinted vector RAG already achieves `12/12` (`100%`) at a fraction of the latency and cost. Lacuna targets **blind corpus audits** — where you do not know ahead of time which risk factor, statutory exception, or historical witness a summary omitted (`0/12` blind RAG vs. `12/12` Lacuna).
- **High-precision firewall trades recall for zero hallucinations:** `CitationFirewall` enforces strict deterministic matching (`Exact` / `NormalizedExact`, zero fuzzy n-gram guessing). On clean native HTML like SEC EDGAR (`sec-disclosure-audit`) and modern press (`press-vs-primary`), precision yields `14–15` exact quotes per run; on noisy 19th-century OCR (`polyglot-etymology`), strict gating intentionally retains only `2/6` candidates and surfaces the `4` dropped cross-book/paraphrased claims in `rejected_audit_log` rather than polluting the graph.

---

## SubQ Savant Engineering Notes

1. **Uniform `reasoning_effort` preserves prefix cache:** Keep `reasoning_effort` identical across Passes 1–3 (`low`); changing effort mid-workflow invalidates cached prefixes (`$0.10/M` cold vs `$0.01/M` cached).
2. **Conservative multilingual tokenization sizing:** Dense historical/multilingual prose tokenizes closer to **~`2.9–3.15` chars/token** than `4.0` chars/token; `--max-tokens` uses `3.15` chars/token so `3.8M` payloads don't overflow the 4M limit.
3. **SSE resilience & sanitization:** `src/savant.rs` enforces a `900s` timeout, `[10s, 25s, 35s]` 429/5xx backoff, `[DONE]` + trailing-buffer SSE flushing, and JSON escape sanitization.

---

## Built for the SubQ Contextmax Competition

Originally built as a standalone open-source module demonstrating genuine **2.75M–3.85M single-pass reliance** for `@subquadratic`'s Contextmax challenge (`#BuiltWithSavant`). See the [interactive viewer](viewer/index.html) (`make demo`), [ENGINES_BRIEFING.md](ENGINES_BRIEFING.md), and [DATA_SOURCES.md](DATA_SOURCES.md).

## License

[MIT](LICENSE)
