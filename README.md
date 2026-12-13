# mimir-savant-bridge

**RAG retrieves what you already know to ask for. A 4M-token context window reveals what was left out.**

`mimir-savant-bridge` is a Rust + SurrealDB 4.x macro-synthesis engine built for **SubQ Savant 1.4**. Instead of chunking documents into 500-token fragments for vector search, it packs **2.35M+ tokens** of multilingual historical press dispatches, official gazettes, and primary archival texts into a single chronological dossier and compiles them into a verified knowledge graph in three prefix-cached SSE passes.

Built for the **Subquadratic Contextmaxxing Competition** as a modular **Core Engine + Showcase Engines** suite.

---

## Core Engine + Showcase Architecture

- **Core Engine (`src/`):** `SmartBatcher` (`src/batcher.rs`), prefix-cached SSE `SavantClient` (`src/savant.rs`, supporting custom base URLs & 3-pass prompt templates), zero-trust `CitationFirewall` (`src/firewall.rs`), and `ShowcaseSpec` registry (`src/showcases.rs`).
- **Showcase Engines (`showcases/` + `cargo run -- showcase --engine <id>`):**
  1. **`propaganda-analysis`** ([guide](showcases/propaganda-analysis/README.md)): Isolates omitted primary facts & synchronized press framing across `2.35M+` tokens of newspapers, cables & statutory decrees.
  2. **`edition-diff`** ([guide](showcases/edition-diff/README.md)): Tracks `255` years (`1771 → 1842 → 1911 → 1920–1922 → 2026`) of encyclopedia terminological shifts & witness erasure in a single pass.
  3. **`polyglot-etymology`** ([guide](showcases/polyglot-etymology/README.md)): Synthesizes *Concepticon*, *NorthEuraLex*, *ASJP*, *WALS*, *Glottolog*, *CLTS*, *OpenMultilingualWordnet*, *Monier-Williams Sanskrit*, and *Unicode Unihan* alongside 19th-century comparative grammars across Indo-European, Sinitic/CJK, Dravidian, Uralic & Afro-Asiatic families (`967K` tokens, `0` firewall rejections).

---

## Why This Fails Under Small-Context RAG

Vector retrieval excels at finding isolated facts, but chunking destroys corpus-level signals:

1. **Structural Omissions:** You cannot retrieve a fact that an outlet *failed* to mention. In our 2.35M-token run (`3,030` multilingual documents), Savant paired official British *London Gazette* notices (`chr:ia_london_gazette_1932eb85feb23f2fc580`) against Dutch/French *Delpher* dispatches (`chr:delpher_nl_5b597c673cc56e8015b3`, `chr:delpher_nl_81b1cff3fe0af02b8526`) and the *Annual Register* (`chr:ia_annual_register_0fa7b6a88e95d20adbb0`) to expose omitted troop-wreck losses and unmentioned French naval departures.
   - **Empirical RAG Comparison (`nomic-embed-text-v1.5`, top-10 cosine over 2,000 vectors):** Top-10 similarity search failed to co-retrieve the omission pair (`rag_retrieved_complete_pair: false`), returning unrelated war-narrative chunks instead.
2. **Synchronized Framing & Lexicon Propagation:** Across 2.35M tokens, Savant traced *"Invisible government: a small minority engineers mass consent"* directly from Walter Lippmann's *Public Opinion* (1922) to Edward Bernays's *Propaganda* (1928) and tracked 1671 Tower of London crown-theft dispatches across Dutch archives in one pass.
3. **Global Entity Coreference + Zero-Trust Citation Firewall:** LLMs occasionally mangle long hex IDs at 1M–2.35M scale. Our Rust `CitationFirewall` (`src/firewall.rs`) validates every `DOC_ID` against the locked `synthesis_batch` manifest—empirically catching and dropping **5 mangled IDs** in both our 1.02M and 2.35M runs before committing atomically via `INSERT RELATION ... ON DUPLICATE KEY UPDATE`.

---

## Architecture

```text
[Local Ingestion] ──► [SurrealDB 4.x: Docs + HNSW/DISKANN Vectors]
                                     │
                           (Scoped KNN Cluster)
                                     ▼
                       [Smart Batcher (src/batcher.rs)]
                       Locks 2.35M-token dossier manifest
                                     │
         ┌───────────────────────────┴───────────────────────────┐
         ▼ (Cold Load)                                           ▼ (Warm Prefix Cache: 99.99%)
[Savant Pass 1: Entities] ──► [Savant Pass 2: Framing] ──► [Savant Pass 3: Omissions]
         │                               │                               │
         └───────────────────────────────┼───────────────────────────────┘
                                         ▼
                     [Citation Firewall (src/firewall.rs)]
                     Drops hallucinated DOC_IDs · Atomic Upsert
                                         │
                                         ▼
                [SurrealDB 4.x Graph: mentions · propagates_frame · omits_fact]
```

---

## Empirical Benchmarks (`subq-savant-1.4`, SSE Streaming)

Recorded in [`benchmarks/results.jsonl`](benchmarks/results.jsonl) against chronological multilingual historical gazettes, periodicals, and primary books:

| Dossier Tier | Pass | Reasoning Effort | Prompt Tokens | Cached Tokens | Cache Hit | TTFT | Total Latency | Firewall Rejections |
|---|---|---|---:|---:|---:|---:|---:|---:|
| **323K** (`396` docs) | Pass 1 (Entities) | `low` | 323,632 | 0 | 0.0% | 7.60s | 200.73s | 0 |
| **323K** (`396` docs) | Pass 2 (Framing) | `high` *(cache break)* | 323,610 | 0 | 0.0% | 12.81s | 200.32s | 0 |
| **323K** (`396` docs) | Pass 3 (Omissions) | `high` *(warm)* | 323,613 | 323,456 | **99.95%** | **2.74s** | 428.32s | 0 |
| **1.02M** (`1,313` docs) | Pass 1 (Entities) | `low` | 1,026,565 | 0 | 0.0% | 46.75s | 184.42s | 0 |
| **1.02M** (`1,313` docs) | Pass 2 (Framing) | `low` | 1,026,545 | 1,026,432 | **99.99%** | **8.07s** | 58.49s | 0 |
| **1.02M** (`1,313` docs) | Pass 3 (Omissions) | `low` | 1,026,548 | 1,026,432 | **99.99%** | **5.23s** | 238.90s | 5 *(dropped)* |
| **2.35M** (`3,030` docs) | Pass 1 (Entities) | `low` | 2,355,946 | 0 | 0.0% | 74.52s | 263.71s | 5 *(dropped)* |
| **2.35M** (`3,030` docs) | Pass 2 (Framing) | `low` | 2,355,926 | 2,355,712 | **99.99%** | **12.22s** | 103.40s | 0 |
| **2.35M** (`3,030` docs) | Pass 3 (Omissions) | `low` | 2,355,929 | 2,355,840 | **99.996%** | **10.17s** | 871.41s | 0 |
| **328K Diff** (`147` strata, `1771→2026`) | Pass 1 (Entities) | `low` | 328,022 | 0 | 0.0% | 9.20s | 122.35s | 0 |
| **328K Diff** (`147` strata, `1771→2026`) | Pass 2 (Patterns) | `low` | 327,988 | 327,808 | **99.9%** | **2.62s** | 41.76s | 0 |
| **328K Diff** (`147` strata, `1771→2026`) | Pass 3 (Collisions) | `low` | 328,052 | 327,808 | **99.9%** | **1.47s** | 67.68s | 0 |
| **967K Polyglot** (`32` docs, `2.58M` chars) | Pass 1 (Entities) | `low` | 966,887 | 0 | 0.0% | 30.14s | 134.29s | 0 |
| **967K Polyglot** (`32` docs, `2.58M` chars) | Pass 2 (Patterns) | `low` | 966,883 | 966,656 | **99.98%** | **5.16s** | 127.01s | 0 |
| **967K Polyglot** (`32` docs, `2.58M` chars) | Pass 3 (Collisions) | `low` | 966,900 | 966,656 | **99.97%** | **6.45s** | 188.04s | 0 |

### Key Engineering Findings on SubQ Savant 1.4
1. **Prefix Cache Sensitivity to `reasoning_effort`:** Switching `reasoning_effort` between passes (`low` → `high` in the 323K run) invalidated the prefix cache (`cached_tokens: 0`). Keeping uniform `reasoning_effort` across Passes 1–3 yielded **99.99%–99.996% cache hits** at 1.02M and 2.35M tokens and cut TTFT **6.1×–8.9×** (`74.52s` → `10.17s` at 2.35M tokens).
2. **SSE Streaming Required for Large Payloads:** Non-streaming requests on >=250K-token payloads risk proxy idle timeouts during hidden reasoning generation. Streaming (`stream: true` + `stream_options: {"include_usage": true}`) maintains live keepalive and logs exact TTFT.
3. **5-Needle Distant Contradiction Recall (`1.64M` tokens):** Recorded in [`benchmarks/needle_results.json`](benchmarks/needle_results.json) — **5/5 (100.0%)** exact `DOC_ID` pair recall across `1,636,090` prompt tokens (`1,982` docs, `47.62s` TTFT, `69.26s` total).

---

## Quickstart

### 1. Verify the Citation Firewall, Idempotent Graph Writes & SSE Streaming Client (Zero External Deps)
Runs the in-memory SurrealDB (`mem://`) Citation Firewall suite AND the `wiremock` SSE integration tests (`SavantClient::with_base_url`, `x-session-id` / `prompt_cache_key` headers, `429` backoff retry, and `TruncatedByReasoning` detection):
```bash
cargo test -- --nocapture
```

### 2. Smoke-Test SubQ Savant 1.4 Connectivity
```bash
export SUBQ_API_KEY="your_key_here"
cargo run -- smoke-test
```

### 3. List or Run a Showcase Engine
```bash
cargo run -- showcase --list
export SUBQ_API_KEY="your_key_here"
cargo run --release -- showcase --engine polyglot-etymology
```

### 4. Run Any Custom JSONL Corpus (~50K–2.5M Tokens)
```bash
export SUBQ_API_KEY="your_key_here"
cargo run --release -- corpus-run \
  --input data/sample_corpus_50k.jsonl \
  --max-tokens 60000 \
  --output-json viewer/sample_out.json
```

### 5. View the Interactive Forensic Demo (4-Tab Explorer)
The zero-dependency HTML viewer (`viewer/index.html`) comes pre-populated with four selectable synthesis bundles:
- **Live Dec 2026 (News + Law)** ([`viewer/live_dec2026_bundle.json`](viewer/live_dec2026_bundle.json))
- **2.35M Historical Archive** ([`viewer/demo_bundle.json`](viewer/demo_bundle.json), including the RAG vs. Savant side-by-side comparison)
- **255-Year Edition Diff (1771→2026)** ([`viewer/edition_diff_1771_2026_bundle.json`](viewer/edition_diff_1771_2026_bundle.json))
- **Polyglot Etymology (Multilingual 4M)** ([`viewer/polyglot_etymology_bundle.json`](viewer/polyglot_etymology_bundle.json))

```bash
cd viewer && python3 -m http.server 8099
# Open http://localhost:8099
```

## License
MIT
