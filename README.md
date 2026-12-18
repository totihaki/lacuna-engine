# Lacuna (`lacuna-engine`)

[![CI](https://github.com/totihaki/lacuna-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/totihaki/lacuna-engine/actions/workflows/ci.yml)
[![Live Viewer](https://img.shields.io/badge/Live%20Demo-GitHub%20Pages-6bb087)](https://totihaki.github.io/lacuna-engine/)
![Rust](https://img.shields.io/badge/Rust-2024-orange)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
![BuiltWithSavant](https://img.shields.io/badge/SubQ%20Savant%201.4-4M%20Context-e2b062)

**A Rust whole-corpus forensic audit engine for detecting structural omissions (*lacunae*), cross-document contradictions, and terminology drift across up to `4M` tokens in a single prefix-cached pass.**

> *Vector RAG retrieves what you already know to ask for. Holding an entire archive in one chronological window reveals what an account left out.*

![Lacuna 4M Forensic Viewer](docs/viewer_preview.png)

`lacuna-engine` packs up to **3.85M+ tokens** of primary documents (SEC EDGAR filings, Federal Reserve FOMC transcripts & statements, multi-century encyclopedias, or multilingual linguistic catalogs) into a deterministic chronological prefix, runs **three prefix-cached analytical passes** (`Entities` → `Framing` → `Omissions & Contradictions`) on `subq-savant-1.4`, and gates every output through a **zero-trust 4-check Rust `CitationFirewall`** (`DOC_ID` + `Causal Chronology` + `Exact` / `NormalizedExact` quote verification) before exporting bundles or committing to SurrealDB 4.1.

---

## How SubQ Savant Is Used

1. **4M Single-Pass Chronological Packing (`SmartBatcher`):** Packs 95–377 full documents (`2.16M–3.85M` tokens) into one locked chronological context window on `subq-savant-1.4` so contradictory claims separated by `128K–3.5M` tokens co-reside in a single attention pass without chunking or blind RAG.
2. **Prefix-Cached 3-Pass Synthesis (`99.98%–99.995%` Cache Hit):** Executes `Entities` (Pass 1) → `Framing Drift` (Pass 2) → `Structural Omissions` (Pass 3) over the identical locked prefix with uniform `reasoning_effort`, achieving **`99.982%–99.995%` prefix cache reuse** and cutting TTFT by **`3.3×–6.2×`**.
3. **Empirically Justified Long Context (`0/3` Sub-4M Wall):** On our 12-needle `3.85M` span ladder, a strong 550B `1M`-window comparator collapsed to `0/3` on `S3` (`0.5–1M`) and `S4` (`>1M`) spans under map-reduce, and blind vector RAG scored `0/12`, whereas `subq-savant-1.4` achieved **`12/12` (`100%`) across two consecutive trials with `0/4` (`0.0%`) false positives** on agreeing negative controls.

---

## Who It Is For

- **Financial & Corporate Disclosure Reviewers (`sec-disclosure-audit`):** Cross-check upbeat `8-K` press releases and `MD&A` narratives against earlier multi-year `10-K`/`10-Q` Risk Factors and balance-sheet footnotes spanning `2.75M` tokens.
- **Macro & Policy Analysts (`fomc-statement-audit`):** Contrast public Federal Reserve **FOMC press statements** against closed-door **verbatim FOMC meeting & conference-call transcripts** across `2007–2009` and `2019–2020` (`2.16M` tokens).
- **Historians, Archivists & Digital Humanists (`edition-diff`):** Diff multi-century editions of reference works (`1771` vs `1911` *Britannica*, `1920` *Americana*, `2026` *Wikipedia*) alongside primary scientific/monetary treatises (`3.48M` tokens) to trace paradigm erasures.
- **Comparative Linguists & Lexicographers (`polyglot-etymology`):** Align structured cross-family datasets (*Concepticon*, *Glottolog*, *WALS*, *ASJP*, *CLTS*, *NorthEuraLex*, *OMW*, *Monier-Williams Sanskrit*, *Unicode Unihan*) with 19th-century comparative grammars (`3.74M` tokens).

---

## Quickstart (0-Install Live Demo or 3 Local Commands)

- **Instant Browser Demo (0 install):** Explore the prebuilt multi-million-token bundles live on [**GitHub Pages**](https://totihaki.github.io/lacuna-engine/).
- **Local Offline Evaluation (no API key or external DB required):**

```bash
# 1. Verify 4-check CitationFirewall (DOC_ID + Chronology + Exact/NormalizedExact) & mock SSE streaming
cargo test

# 2. Explore prebuilt 2.16M–3.74M forensic bundles in your browser & run offline bundle audit
make demo        # opens http://127.0.0.1:8099 (or: python3 -m http.server 8099 --directory viewer)
make audit       # verifies 100% quote grounding & 0 chronology violations across flagship bundles

# 3. Build release binary & run $0 token/cost preflight
cargo build --release
./target/release/lacuna-engine showcase --engine sec-disclosure-audit --dry-run-tokens
```

### Optional Docker Quickstart (CI-Verified)

```bash
# Launch the interactive 4M bundle viewer on http://127.0.0.1:8099 (no API key needed)
docker compose up viewer

# Or run a $0 dry-run preflight inside the container (see docker-compose.yml for `--profile full` with SurrealDB 4.1)
docker build -t lacuna-engine:local . && docker run --rm lacuna-engine:local showcase --engine fomc-statement-audit --dry-run-tokens
```

### Running on Your Own Corpus or Reproducing Public Archives (`Requires Rust + SUBQ_API_KEY`)

1. Copy `.env.example` to `.env` and set `SUBQ_API_KEY=...` (SurrealDB is optional and enabled when `--surreal-url` or `SURREAL_WS_URL` is passed).
2. Fetch public SVB SEC EDGAR filings or Federal Reserve FOMC transcripts/statements (no upstream API keys needed), or bring any UTF-8 JSONL (`doc_id`, `source`, `published_at`, `doc_type`, `body` — see [DATA_SOURCES.md](DATA_SOURCES.md)):
   ```bash
   python3 scripts/fetch_sec_corpus.py --out data/sec_svb_3_6m.jsonl
   python3 scripts/fetch_fomc_corpus.py --out data/fomc_2007_2020_3_5m.jsonl
   ```
3. Run a `$0` preflight check, execute, and audit deterministically:
   ```bash
   cargo build --release
   ./target/release/lacuna-engine showcase --engine fomc-statement-audit --input data/fomc_2007_2020_3_5m.jsonl --dry-run-tokens
   ./target/release/lacuna-engine showcase --engine fomc-statement-audit --input data/fomc_2007_2020_3_5m.jsonl --max-tokens 3750000 --output-json viewer/custom_bundle.json
   python3 scripts/audit_bundle.py --bundle viewer/custom_bundle.json --corpus data/fomc_2007_2020_3_5m.jsonl --check --enforce-chronology
   ```

---

## Architecture: Core Engine & Built-In Showcases

As detailed in [ENGINES_BRIEFING.md](ENGINES_BRIEFING.md), the Rust core lives in `src/`, paired with selectable `--showcase` engines (`./target/release/lacuna-engine showcase --list`):

```text
[Public JSONL / SEC EDGAR / Fed FOMC / SurrealDB 4.1]
          │
          ▼  SmartBatcher (src/batcher.rs · chronological lock up to 3.85M+ tokens)
  Locked Deterministic Prefix
          │
          ├── Pass 1 (Cold)  : Entities & Mentions        (uniform reasoning_effort)
          ├── Pass 2 (Cached): Framing & Terminology Drift (99.994%–99.995% cache hit)
          └── Pass 3 (Cached): Structural Omissions        (99.982%–99.993% cache hit)
          │
          ▼  4-Check Rust CitationFirewall (src/firewall.rs)
             1. Manifest Gate: Verifies both DOC_IDs exist & differ in BatchManifest
             2. Causal Chronology Gate: Rejects anachronisms where outlet_date < primary_date
             3. Tier 1 / Tier 2 Quote Check: Exact substring OR deterministic norm (OCR hyphen, ſ→s, quotes)
             4. Tier 3 Rejection Log: Captures all dropped paraphrases & temporal violations in rejected_audit_log
          │
          ▼
[JSON DemoBundle + 4M Span Viewer]  +  [Optional SurrealDB 4.1 Graph (`QUANTIZER BINARY` + `BM25` + `+weight`)]
```

> **Production Provenance:** Beyond the 4 open-source competition showcases below, `lacuna-engine`'s core Rust library (`SmartBatcher` + `SavantClient` + `CitationFirewall`) has been battle-tested in production across **250+ multi-million-token synthesis sweeps** spanning 18 specialized research lenses.

---

## Empirical Evidence & Audit Transparency

### 1. Flagship Showcases on `subq-savant-1.4` (`2.16M–3.74M` Token Runs)

Recorded in `viewer/*_bundle.json` and independently verified by `scripts/audit_bundle.py --self-check --check`:

| Showcase | Docs | Pass 1 Tokens | Cache Hit (P2 / P3) | TTFT Speedup | Latency (Total) | Est. 3-Pass Cost (`$/Finding`) | 4-Check Firewall (`Cand → Exact + Norm / Rej`) |
|---|---:|---:|---:|---:|---:|---:|---|
| **`sec-disclosure-audit`** *(SVB EDGAR)* | 107 | `2,747,215` | `99.994% / 99.983%` | `54.2s → 9.8s` (**`5.54×`**) | `377.4s` | `$0.330` (**`$0.0275`**) | `14 → 12 Exact + 0 Norm` (`2` blocked, `0` chrono) |
| **`fomc-statement-audit`** *(Fed `2007–2020`)* | 105 | `2,161,790` | `99.995% / 99.982%` | `49.9s → 8.0s` (**`6.22×`**) | `428.8s` | `$0.259` (**`$0.0324`**) | `20 → 8 Exact + 0 Norm` (`12` blocked, `0` chrono) |
| **`edition-diff`** *(`1771→2026`)* | 377 | `3,482,952` | `99.994% / 99.993%` | `112.1s → 28.3s` (**`3.96×`**) | `662.4s` | `$0.418` (**`$0.0464`**) | `15 → 2 Exact + 7 Norm` (`6` blocked, `0` chrono) |
| **`polyglot-etymology`** *(CLDF + 19th-c.)* | 95 | `3,736,918` | `99.994% / 99.992%` | `114.2s → 34.9s` (**`3.27×`**) | `551.5s` | `$0.448` (`$0.0641`) | `12 → 0 Exact + 7 Norm` (`5` blocked) |

### 2. Deterministic Quote, Chronology & Span Audit (`make audit`)

Every retained `omits_fact` claim across all four flagship bundles (`36 / 36`) passes deterministic quote verification and causal chronology invariants (`0` unverified, `0` temporal violations):

| Bundle | Verified Retained | Chronology Violations | Median Span | Findings `> 128K` | Findings `> 1M` |
|---|---|---:|---:|---:|---:|
| **`sec_disclosure_3_6m_bundle.json`** | **`12 / 12` (`100.0%`)** | **`0`** | `185,269` tok | **`95.0%`** | `5.0%` |
| **`fomc_statement_3_4m_bundle.json`** | **`8 / 8` (`100.0%`)** | **`0`** | `104,413` tok | `31.2%` | `0.0%` |
| **`edition_diff_3_7m_bundle.json`** | **`9 / 9` (`100.0%`)** | **`0`** | `356,404` tok | **`70.6%`** | **`41.2%`** |
| **`polyglot_3_6m_bundle.json`** | **`7 / 7` (`100.0%`)** | **`0`** | `3,461,113` tok | **`100.0%`** | **`100.0%`** |

### 3. Context-Size Model Ladder, Negative Controls & Fair RAG Baseline (`scripts/span_ladder_eval.py`)

![3.85M Span Ladder Benchmark](docs/span_ladder_chart.png)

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

## Selected Verified Findings (Real `2.16M–3.74M` Pass Outputs)

Every finding below is deterministically grounded by `CitationFirewall` (`Exact` or `NormalizedExact`, `0` chronology violations) and inspectable alongside rejected paraphrases in `make demo` or the [Live Viewer](https://totihaki.github.io/lacuna-engine/):

### 1. SEC Disclosure Audit — SVB Financial (`sec-disclosure-audit` · `2.75M` tokens, `107` filings)
- **Uninsured Deposit Concentration (`S0100` `SVB_10-K_2023-02-24` → `S0101` `SVB_8-K_2023-03-08`, `185K` tok apart):** *"As of December 31, 2022, and December 31, 2021, the amount of estimated uninsured deposits in U.S. offices that exceed the FDIC insurance limit were $151.5 billion and $166.0 billion, respectively."* (`Tier 1 Exact`, omitted in the March 8 emergency capital raise release).
- **Pre-Collapse AFS Bond Reversal (`S0100` `2023-02-24` → `S0101` `2023-03-08`):** Twelve days after asserting *"As of December 31, 2022, we do not intend to sell any of our securities in an unrealized loss position prior to recovery of our amortized cost basis"*, SVB's March 8 `8-K` announced the emergency loss sale (`Tier 1 Exact`).
- **Duration & Noninterest Deposit Shift (`S0100` → `S0101`):** Surfaces fixed-income duration stretching from `4.0` to `5.7 years` and noninterest-bearing demand deposits dropping `20 percentage points` to `47%` (`Tier 1 Exact`).
- *Firewall Proof:* `12/12` (`100%`) Exact quotes verified (`0` chronology violations); `2` paraphrased quotes blocked and logged in `rejected_audit_log`.

### 2. Federal Reserve FOMC Transcripts vs. Statements (`fomc-statement-audit` · `2.16M` tokens, `105` docs)
- **Sept 2019 Repo Reserve Drain (`F0076` `2019-09-18` Transcript → `F0077` Same-Day Statement):** Closed-door transcript details *"Money markets were highly volatile yesterday. This continued into this morning. Since last Thursday, corporate tax inflows to the TGA and midmonth Treasury settlement resulted in reserves declining $110 billion."* (`Tier 1 Exact`).
- **Jan 2008 Recession Warning (`F0022` `2008-01-09` ConfCall → `F0024` `2008-01-22` Statement):** Internal assessment *"I do think the risks are at least 50 percent at this point that we will see an NBER recession this year."* omitted from public emergency framing (`Tier 1 Exact`).
- **Oct 2008 Credit Freeze & Mar 2, 2020 COVID Call (`F0041` → `F0044`; `F0086` → `F0089`):** Captures *"Virtually all the markets—particularly the credit markets—are not functioning or are in extreme stress"* (`2008-10-07`) and *"There’s a good chance that this expansion, in my view, can continue and not end as a result of the virus"* (`2020-03-02`, 13 days before the emergency zero-bound cut) (`Tier 1 Exact`).
- *Firewall Proof:* `8/8` (`100%`) Exact quotes verified (`0` chronology violations); `12` memory/paraphrase quotes blocked in `rejected_audit_log`.

### 3. 255-Year Encyclopedia Drift (`edition-diff` · `3.48M` tokens, `377` docs · `41.2%` spanning `>1M` tokens)
- **Aether & Corpuscle Erasure (`ED_BK_0001` Whittaker / `ED_BK_0026` J.J. Thomson → `ED_0171` / `ED_0174` *2026 Wikipedia*, `2.80M` & `2.29M` tok apart):** Surfaces Thomson's original *"corpuscle"* framing (*"I have proposed the name corpuscle for these units of negative electricity"*) and Whittaker's luminiferous aether thesis compressed into brief historical disambiguations (`Tier 2 NormalizedExact`).
- **Patent Caveat & Inflation Distinction (`ED_0252` *1920 Americana* → `ED_0203`; `ED_0219` *1922 Britannica* → `ED_0181`):** Captures the forgotten 19th-century patent *caveat* mechanism and the classical distinction between monetary inflation vs. scarcity-driven price rises (`Tier 1 Exact`).
- *Firewall Proof:* `6` unverified claims logged and dropped; `9/9` (`100%`) retained claims verified (`2` Exact, `7` NormalizedExact, `0` chronology violations).

### 4. Comparative Linguistics (`polyglot-etymology` · `3.74M` tokens, `95` docs · `100%` spanning `>1M` tokens)
- **Cross-Family Typological Catalogs vs. 19th-Century Treatises (`P0014`/`P0022`/`P0024`/`P0043` → `P0001`/`P0005` *Glottolog / NorthEuraLex*, `3.46M` median tok span):** Contrasts 19th-century *"Turanian / Ugro-Altaic"*, *"universal monogenesis"*, and *"Dravidian intermediate"* claims verbatim against modern *Glottolog* and *NorthEuraLex* family inventories (`7/7` `NormalizedExact`, `5` paraphrases blocked in `rejected_audit_log`).

---

## When to Use Lacuna vs. Vector RAG (Limitations & Honesty)

- **Designed for unknown-unknown discovery, not fast lookup:** If you already know the exact entity or clause to check, topic-hinted vector RAG already achieves `12/12` (`100%`) at a fraction of the latency and cost. Lacuna targets **blind corpus audits** — where you do not know ahead of time which risk factor, internal FOMC dissent, or historical witness an account omitted (`0/12` blind RAG vs. `12/12` Lacuna).
- **High-precision firewall trades recall for zero hallucinations:** `CitationFirewall` enforces strict deterministic matching (`Exact` / `NormalizedExact` + causal chronology, zero fuzzy n-gram guessing). On clean native HTML like SEC EDGAR (`12/14`), precision retains `86%` of candidates; on dense transcript PDFs (`fomc-statement-audit`: `8/20`) or noisy 19th-century OCR (`polyglot-etymology`: `7/12`), strict gating intentionally drops paraphrased candidates into `rejected_audit_log` rather than polluting the graph.

---

## SubQ Savant Engineering Notes

1. **Uniform `reasoning_effort` preserves prefix cache:** Keep `reasoning_effort` identical across Passes 1–3 (`low`); changing effort mid-workflow invalidates cached prefixes (`$0.10/M` cold vs `$0.01/M` cached).
2. **Conservative multilingual tokenization sizing:** Dense historical/multilingual prose tokenizes closer to **~`2.9–3.15` chars/token** than `4.0` chars/token; `--max-tokens` uses `3.15` chars/token so `3.8M` payloads don't overflow the 4M limit.
3. **SSE resilience & sanitization:** `src/savant.rs` enforces a `900s` timeout, `[10s, 25s, 35s]` 429/5xx backoff, `[DONE]` + trailing-buffer SSE flushing, and JSON escape sanitization.

---

## Built for the SubQ Contextmax Competition

Originally built as a standalone open-source module demonstrating genuine **2.16M–3.85M single-pass reliance** for `@subquadratic`'s Contextmax challenge (`#BuiltWithSavant`). Explore the [**Live GitHub Pages Viewer**](https://totihaki.github.io/lacuna-engine/) (`make demo` locally), [ENGINES_BRIEFING.md](ENGINES_BRIEFING.md), and [DATA_SOURCES.md](DATA_SOURCES.md).

## License

[MIT](LICENSE)
