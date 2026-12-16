# Lacuna (`lacuna-engine`)

**A Rust whole-corpus forensic audit engine for detecting structural omissions (*lacunae*), cross-document contradictions, and terminology drift across up to `4M` tokens in a single prefix-cached pass.**

> *Vector RAG retrieves what you already know to ask for. Holding an entire archive in one chronological window reveals what an account left out.*

`lacuna-engine` packs up to **3.98M tokens** of primary documents (statutory decrees, historical gazettes, regulatory filings, encyclopedia editions, or multilingual lexicons) into a deterministic chronological prefix, runs **three prefix-cached analytical passes** (`Entities` → `Framing` → `Omissions & Contradictions`) on `subq-savant-1.4`, and passes every output through a **zero-trust Rust `CitationFirewall`** (`DOC_ID` manifest enforcement + verbatim `primary_quote` verification) before optionally committing to SurrealDB.

---

## Who It Is For

- **Investigative Journalists & Press Analysts:** Contrast official press summaries against full legislative annexes, diplomatic cables, and shipping/banking ledgers to surface omitted facts and coordinated phrasing.
- **Historians, Archivists & Digital Humanists:** Diff multi-century editions of reference works (e.g., `1771` vs `1911` *Britannica*) alongside primary treatises in a single attention window to trace paradigm erasures.
- **Legal, Regulatory & Compliance Reviewers:** Cross-check public prospectuses and statutory charters against internal circulars and enforcement exemptions spanning hundreds of pages.
- **Comparative Linguists & Lexicographers:** Align structured cross-family datasets (*Concepticon*, *Glottolog*, *WALS*, *ASJP*, *CLTS*, *NorthEuraLex*, *OMW*, *Monier-Williams Sanskrit*, *Unicode Unihan*) with classical comparative grammars.

---

## Quickstart (3 Commands)

All offline unit tests, embedded SurrealDB Citation Firewall checks, and the interactive bundle viewer run **without any API key or external database**.

```bash
# 1. Verify Citation Firewall (DOC_ID + quote grounding) and mock SSE client offline
cargo test

# 2. Explore prebuilt 3.48M-3.98M forensic bundles in the browser (no key needed)
make demo        # opens http://127.0.0.1:8099

# 3. Build release binary & estimate packed tokens / projected USD cost (zero API calls)
cargo build --release
./target/release/lacuna-engine showcase --engine edition-diff --dry-run-tokens
```

### Running on Your Own Corpus (Requires Only Rust + `SUBQ_API_KEY`)

1. Copy `.env.example` to `.env` and set `SUBQ_API_KEY=...` (SurrealDB is optional and enabled only when `--surreal-url` or `SURREAL_WS_URL` is passed).
2. Download a public-domain multi-megabyte corpus or provide your own UTF-8 JSONL (`doc_id`, `source`, `published_at`, `doc_type`, `body` — see [DATA_SOURCES.md](DATA_SOURCES.md)):
   ```bash
   python3 scripts/build_public_corpus.py --target-tokens 3600000 --out data/public_3_6m.jsonl
   ```
3. Run a `$0` preflight token/cost check, then execute:
   ```bash
   cargo build --release
   ./target/release/lacuna-engine corpus-run --input data/public_3_6m.jsonl --dry-run-tokens
   ./target/release/lacuna-engine corpus-run --input data/public_3_6m.jsonl --output-json viewer/custom_bundle.json
   ```

---

## Architecture: Core Engine, Showcases & Domain Applications

As detailed in [ENGINES_BRIEFING.md](ENGINES_BRIEFING.md), the technical core lives in `src/`, paired with three built-in Rust `--showcase` specializations and four additional domain applications:

```text
[Public JSONL / SurrealDB]
          │
          ▼  SmartBatcher (src/batcher.rs · up to 3.85M–3.98M tokens, chronological sort)
  Locked Deterministic Prefix
          │
          ├── Pass 1 (Cold)  : Entities & Mentions        (uniform reasoning_effort)
          ├── Pass 2 (Cached): Framing & Lexicon Drift    (~99.996% prefix cache hit)
          └── Pass 3 (Cached): Structural Omissions       (~99.996% prefix cache hit)
          │
          ▼  CitationFirewall (src/firewall.rs)
             1. Drops unknown/mangled DOC_IDs against BatchManifest
             2. Drops omissions whose primary_quote fails verify_quote_in_body()
             3. Atomic UPSERT / INSERT RELATION ON DUPLICATE KEY UPDATE
          │
          ▼
[JSON DemoBundle / HTML Viewer]  +  [Optional SurrealDB Knowledge Graph]
```

### Three Built-In Rust Showcases (`cargo run -- showcase --list`)
1. **`propaganda-analysis`** ([guide](showcases/propaganda-analysis/README.md)): Cross-checks periodicals, diplomatic cables, and banking/charter treatises for omitted primary evidence.
2. **`edition-diff`** ([guide](showcases/edition-diff/README.md)): Tracks terminology shifts and witness erasure across *Britannica* `1771`, `1911`, modern strata, and primary scientific/monetary works.
3. **`polyglot-etymology`** ([guide](showcases/polyglot-etymology/README.md)): Jointly analyzes modern CLDF/Unihan typological tables alongside 19th-century comparative grammars.

### Further Domain Applications (Same 3-Pass Schema, Executed in Batch Scripts)
`poam-ontology` (legal/monetary concept alignment), `cross-lingual-kg` (multi-archive entity resolution), `multilingual-narrative` (Vedic/Eddic/Celtic deluge motifs), and `multilingual-legal` (sovereign immunity and central-bank charter audits).

---

## Empirical Evidence & Audit Transparency

### 1. SubQ Savant 1.4 (`3.48M–4.08M` Token Runs)

Recorded in `benchmarks/results.jsonl`, `benchmarks/needle_results_4m.json`, and `viewer/*_bundle.json`:

| Suite / Showcase | Docs | Prompt Tokens (Pass 1) | Cache Hit (Passes 2–3) | TTFT Reduction | Latency (Total) | Firewall & Grounding |
|---|---:|---:|---:|---:|---:|---|
| **8-Needle Contradiction Recall** | 161 | **`4,078,882`** | — *(1 pass)* | `105.5s` | `149.2s` | **`8 / 8` (`100.0%`)** exact pairs |
| **12-Needle Span-Ladder (`S1–S4`)** | 161 | **`3,846,468`** | — *(1 pass)* | `94.5s` | `114.8s` | **`12 / 12` (`100.0%`)** exact pairs |
| **`propaganda-analysis`** | 414 | **`3,422,235`** | **`99.995%`** (`3,422,080`) | `124.0s → 35.7s` (`3.47×`) | `466.1s` | `0` IDs dropped; `3` unverified quotes filtered; **`4/4` (`100%`)** kept quotes verified |
| **`edition-diff` (`1771→2026`)** | 377 | **`3,482,952`** | **`99.998%`** (`3,482,880`) | `26.9s → 23.0s` *(warm)* | `348.0s` | `0` rejections; **`9/9` (`100%`)** verbatim quotes exact |
| **`polyglot-etymology`** | 95 | **`3,736,918`** | **`99.994%`** (`3,736,704`) | `118.7s → 28.6s` (`4.15×`) | `646.0s` | `0` IDs dropped; `4` paraphrased quotes filtered; **`3/3` (`100%`)** kept quotes exact |

### 2. Deterministic Quote & Span Audit (`scripts/audit_bundle.py`)

We audited every `omits_fact` claim in the three `3.42M–3.74M` bundles against its raw corpus text and measured the token distance separating cited document pairs:

| Bundle | Verbatim Quote Verification | Median Pair Span | Findings Spanning `> 128K` | Findings Spanning `> 1M` |
|---|---|---:|---:|---:|
| **`edition_diff_3_7m_bundle.json`** | **`9 / 9` (`100.0%`)** exact | `~193K` *(unscaled)* | **`93.8%`** | **`31.2%`** |
| **`polyglot_3_6m_bundle.json`** | **`3 / 3` (`100.0%`)** exact *(4 unverified dropped by Firewall)* | `~125K` | **`40.0%`** | **`40.0%`** |
| **`propaganda_3_8m_bundle.json`** | **`4 / 4` (`100.0%`)** (`3` exact, `1` approx; *3 unverified dropped by Firewall*) | `~153K` | **`64.3%`** | **`14.3%`** |

- **Why the audit mattered:** An initial run of `propaganda_3_8m_bundle.json` checked `DOC_ID` membership alone and passed `0/8` verbatim quotes due to long-`s` OCR noise and adjacent-part indexing, while an initial `polyglot` run with mixed ID prefixes caused `22/39` Pass 1 mention rejections. Adding **`verify_quote_in_body()`** to `CitationFirewall` (`src/firewall.rs`), enforcing uniform `D0001`/`P0001` IDs with 1 slice per source document, and excluding noisy `FLAG_CLOUD_OCR`/`REJECT_CORRUPT` scans eliminated all Pass 1 ID errors (`0` rejected across both `414`-doc and `95`-doc runs) and brought all three final showcase bundles to **`100.0%` quote verification** on every retained claim.

### 3. Context-Size Model Ladder & Fair RAG Baseline (`scripts/span_ladder_eval.py`)

We tested 12 contradictory evidence pairs across 4 span distances (**S1** `<100K`, **S2** `205K–470K`, **S3** `688K–939K`, **S4** `1.52M–3.66M` tokens) inside a `~3.86M`-token corpus under three fair conditions: **C1** best-case single native slice (`<=85%` of comparator window), **C2** chunked map-reduce over the full `3.86M` corpus, and **C3** local `nomic-embed-text-v1.5` top-10 RAG over `2,919` chunks (`benchmarks/span_ladder_results.json`):

| Model / Architecture | Effective Window | C1 Native Window *(fitting pairs)* | C2 Chunked Map-Reduce (`3.86M` full) | S1 (`<100K`) | S2 (`100–500K`) | S3 (`0.5–1M`) | S4 (`>1M`) |
|---|---|---:|---:|---:|---:|---:|---:|
| **Local Vector RAG Top-10** (`nomic-embed-text-v1.5`, **blind audit**) | `2,919` chunks | — | **`0 / 12` (`0.0%`)** | `0/3` | `0/3` | `0/3` | `0/3` |
| **Local Vector RAG Top-10** (**topic-hinted**, knowing what to ask) | `2,919` chunks | — | **`12 / 12` (`100%`)** | `3/3` | `3/3` | `3/3` | `3/3` |
| `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free` (`~128K` rung) | `106,495` tok | `0 / 3` (`0.0%`) | `1 / 12` *(ceil `2/12`)* | `1/3` | `0/3` | `0/3` | `0/3` |
| `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free` (`~256K` rung) | `211,810` tok | `0 / 3` (`0.0%`) | `0 / 12` *(ceil `3/12`)* | `0/3` | `0/3` | `0/3` | `0/3` |
| `nvidia/nemotron-3-ultra-550b-a55b:free` (`~500K` rung) | `479,864` tok | **`5 / 5` (`100.0%`)** | **`4 / 12`** *(ceil `4/12`)* | `3/3` | `1/3` | `0/3` | `0/3` |
| `nvidia/nemotron-3-ultra-550b-a55b:free` (`1M` rung, 2 trials) | `904,305` tok | `6/6` (T1), `0/6` (T2) | **`3 / 12`** *(ceil `4/12`)* | `2/3` | `1/3` | `0/3` | `0/3` |
| **`subq-savant-1.4`** (`8`-needle earlier suite, `needle_results_4m.json`) | **`4,078,882` tok** | **`8 / 8` (`100.0%`)** | — | — | — | — | — |
| **`subq-savant-1.4`** (`12`-needle span ladder, `4M_single_pass`) | **`3,846,468` tok** | **`12 / 12` (`100.0%`)** | — | **`3/3`** | **`3/3`** | **`3/3`** | **`3/3`** |

- **Takeaway:** A strong 550B 1M-window model (`nemotron-3-ultra`) achieves **`100%` recall when pairs already co-reside inside `<500K–900K`** (though Trial 2 degraded to `0/6` near its `904K` ceiling), and **blind RAG scores `0/12`** when you don't know the missing fact ahead of time. Under chunked map-reduce over a `3.86M` corpus, **all sub-4M models hit a hard structural wall of `0/3` on `S3` and `0/3` on `S4` pairs** because the linked evidence cannot inhabit one chunk.

---

## Selected Verified Findings (Real `3.42M–3.74M` Pass Outputs)

Every finding below was surfaced in a single multi-million-token pass and passed `CitationFirewall::verify_quote_in_body()` verbatim against its raw source text (explorable interactively via `make demo`):

### 1. Press & Economic Forensics (`propaganda-analysis` · `3.42M` tokens, `414` docs)
- **CPI Coverage vs. Monetary Velocity** (`D0255` *BBC Business* vs. `D0167` *The Purchasing Power of Money*): Modern CPI reporting attributes price changes strictly to demand, supply, and tariffs while omitting the underlying monetary velocity equation — verified quote: *"the purchasing power of money is the reciprocal of the level of prices"*.
- **"Neutral Liquidity" vs. Treasury Exhaustion** (`D0292` *Guardian World* vs. `D0207` *Financial History of the United States*): Presents emergency cash shipments as a routine liquidity mechanism without noting historical treasury exhaustion — verified quote: *"Immediate action is of great importance. The treasury is nearly empty."*
- **Growth Reporting vs. Finite Resource Constraints** (`D0287` *BBC Business* vs. `D0228` *The Coal Question*): Reports economic expansion as purely self-sustaining while omitting mineral depletion limits — verified quote: *"Day by day it becomes more obvious that the Coal we happily possess in excellent quality and abundance is the Mainspring of Modern Material Civilization."*
- *Firewall Proof:* `3` unverified/paraphrased quotes were automatically dropped; `4/4` (`100%`) retained omissions verified against source text.

### 2. 255-Year Encyclopedia Drift (`edition-diff` · `3.48M` tokens, `377` docs · `31.2%` spanning `>1M` tokens)
- **Modern Summary vs. 1920 Reference Stratum** (`ED_0188` *2026 Wikipedia* vs. `ED_0230` *1920 Encyclopedia Americana*): Across `9/9` (`100%`) exact verbatim quotes, Savant surfaced historical calendar details absent from modern summaries — including the 14-month Julian *"year of confusion"* (`46 B.C.`), England's 1752 11-day skip (*"the day after 2d September becoming the 14th"*), Aloysius Lilius's authorship of the Gregorian reform, and terminology drift (*"Mohammedan"* → *"Islamic"* / *"Hijri"*).

### 3. Comparative Linguistics (`polyglot-etymology` · `3.74M` tokens, `95` docs · `40.0%` spanning `>1M` tokens)
- **Modern Typological Tables vs. 19th-Century Grammars** (`P0001`/`P0005` *Concepticon / Glottolog / WALS / CLTS* vs. `P0024` *A Grammar of the Latin Language*; `P0013` vs. `P0016` *The English Language*): Surfaces omitted British/Celtic substratum evidence (*"the existence of British words in the present English ; these, though not many, being far more numerous than the Latin of the corresponding period"*) and classical Latin `c` = `/k/` phonology shifts.
- *Firewall Proof:* `4` paraphrased quotes were automatically dropped; `3/3` (`100%`) retained omissions verified exact.

---

## SubQ Savant Engineering Notes

1. **Uniform `reasoning_effort` preserves prefix cache:** Keep `reasoning_effort` identical across Passes 1–3 (`low`); changing effort mid-workflow invalidates cached prefixes (`$0.10/M` cold vs `$0.01/M` cached).
2. **Conservative multilingual tokenization sizing:** Dense historical/multilingual prose tokenizes closer to **~`2.9–3.15` chars/token** than `4.0` chars/token; `--max-tokens` uses `3.15` chars/token so `3.8M` payloads don't overflow the 4M limit.
3. **SSE keepalive & strict payload sanitization:** `src/savant.rs` enforces a `900s` streaming timeout, chunk-safe UTF-8 line buffering, flexible historical date deserialization (`models.rs`), and control-character/escape sanitization (`sanitize_json_payload`).

---

## Built for the SubQ Contextmax Competition

Originally built as a standalone open-source module demonstrating genuine **3.5M–4.08M single-pass reliance** for `@subquadratic`'s Contextmax challenge (`#BuiltWithSavant`). See the [interactive viewer](viewer/index.html) (`make demo`), [ENGINES_BRIEFING.md](ENGINES_BRIEFING.md), and [DATA_SOURCES.md](DATA_SOURCES.md) for architecture, benchmarks, and data provenance.

## License

[MIT](LICENSE)
