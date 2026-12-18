# Engines Briefing: Design, Originality, Usefulness & Competition Audit

This briefing provides an honest architectural assessment of the engines inside `lacuna-engine` and their relationship to prior art on GitHub, produced as part of pre-submission auditing.

---

## 1. Honest Architecture: One Core Engine, Four Flagship Rust Showcases

A fair technical review must be explicit about what is distinct systems code versus prompt/corpus specialization:

1. **The Core Engine (`src/` — genuine Rust systems contribution):**
   - `SmartBatcher` (`src/batcher.rs`): Chronologically locks a deterministic dossier prefix up to `3.85M+` tokens so prefix caches hit reliably across multi-pass sweeps, with SurrealDB 4.1 unfiltered `QUANTIZER BINARY OVERSAMPLE 8` HNSW retrieval and `search::rrf()` BM25+vector hybrid dossier packing.
   - `SavantClient` (`src/savant.rs`): Prefix-cached SSE streaming client with `429`/5xx backoff retry, uniform `reasoning_effort` enforcement, flexible historical date parsing (`deserialize_flexible_utc`), `TruncatedByReasoning` detection, and UTF-8 / control-char / invalid-escape JSON sanitization.
   - `CitationFirewall` (`src/firewall.rs`): Zero-trust **4-check deterministic** verification layer (`BatchManifest DOC_ID` + `Causal Chronology` `outlet_date >= primary_date` + `Exact` → `NormalizedExact` → `Rejected`) that extracts ~180 chars of surrounding context (`context_before`/`context_after`), records every dropped hallucination/paraphrase or temporal violation into `rejected_audit_log`, commits atomically via idempotent SurrealDB 4.1 batch-resolved `UPSERT` / `INSERT RELATION ... ON DUPLICATE KEY UPDATE`, and traces cycle-safe weighted omission chains via `+weight`/`+budget`/`+acyclic`.
2. **Four Flagship Rust Showcases (`src/showcases.rs` — selectable via `--engine`):**
   - `sec-disclosure-audit` (SEC EDGAR SVB Financial Group 2018–2023)
   - `fomc-statement-audit` (Federal Reserve FOMC public press statements vs. closed-door verbatim transcripts, 2007–2009 & 2019–2020)
   - `edition-diff` (255-year encyclopedia & treatise drift, 1771→2026)
   - `polyglot-etymology` (CLDF/Unihan typological tables vs 19th-century comparative grammars)
   *(Plus backwards-compatible CLI option `press-vs-primary` / alias `propaganda-analysis`.)*

---

## 2. Prior-Art Comparison (Verified Against Public GitHub Repositories)

We do **not** claim to be the only long-context, SEC-filing, encyclopedia-diff, or etymology project. Below is how `lacuna-engine` compares to verified public repositories:

| Project | Repository | Focus & Approach | How `lacuna-engine` Differs |
|---|---|---|---|
| **LC vs RAG** | `lixinze777/LC_VS_RAG` | Academic evaluation benchmark comparing Long Context vs RAG on QA benchmarks | Focuses on QA accuracy; does **not** build an operational prefix-cached extraction + zero-trust graph-commit pipeline |
| **RefChecker** | `markrussinovich/refchecker` *(MIT)* | Verifies academic paper citations via CrossRef/Semantic Scholar/OpenAlex + web search | Open-web scholarly bibliography checker; ours performs **closed-corpus `DOC_ID` + causal chronology + deterministic quote grounding** at 2.16M–3.85M scale |
| **Propasafe / PTC** | `wewakesharma/propasafe` & SemEval-2020 Task 11 | Fine-tuned BERT + LLM classifiers detecting rhetorical techniques within single articles | Single-article classifier; detects *present rhetoric*, whereas our engine detects **absent primary facts omitted across filings, FOMC statements, or editions** |
| **TimeLens / KP-Editions** | `mohanadkandil/knowledge-across-time` & `TU-plogan/kp-editions` | Britannica vs Wikipedia via VLM/retrieval; TEI/XML historical editions | Retrieval/article-level comparison; ours places multiple editions plus primary scientific treatises (`377` docs, `3.48M` tokens) into **one attention window** |
| **Etymology Atlas / Etymologistics** | `data-poems/etymology-atlas` & `GriffinCanCode/Etymologistics` | Parquet cognate graphs & Wiktionary RAG visualization | Structured table lookups & RAG trees; ours jointly attends modern typological datasets alongside 19th-century treatises (`3.74M` tokens) |

---

## 3. Per-Showcase Evaluation & Audit Summary

- **`sec-disclosure-audit` (`2.75M` tokens, `107` SVB EDGAR filings):** Native HTML text + causal chronology enforcement (`0` violations); `14` Pass 3 candidates → **`12` (`100%` Tier 1 `Exact`)** retained + `2` near-verbatim LLM paraphrases logged in `rejected_audit_log`, `99.994%` cache hit, `5.54×` TTFT speedup (`$0.330` / 3-pass run, `95.0% >128K`).
- **`fomc-statement-audit` (`2.16M` tokens, `105` FOMC transcripts & statements):** Strict causal pairing (`outlet_date >= primary_date`, `0` violations); `20` candidates → **`8` (`100%` Tier 1 `Exact`)** retained + `12` memory/paraphrase claims blocked in `rejected_audit_log`, `99.995%` cache hit, `6.22×` TTFT speedup (`$0.259` / 3-pass run).
- **`edition-diff` (`3.48M` tokens, `377` docs):** `15` candidates → **`9` (`2` Exact + `7` NormalizedExact)** retained + `6` paraphrases blocked (`0` chronology violations), `99.994%` cache hit, `41.2%` of findings spanning `>1M` tokens (`$0.418` / 3-pass run).
- **`polyglot-etymology` (`3.74M` tokens, `95` docs):** `12` candidates → **`7` (`NormalizedExact`)** retained (`100%` spanning `>1M` tokens, `3.46M` median span) + `5` paraphrased claims blocked cleanly in `rejected_audit_log`, `99.994%` cache hit (`$0.448` / 3-pass run).

---

## 4. Known Weaknesses (Transparently Documented)
1. **Strict deterministic gating intentionally lowers yield on noisy OCR and spoken transcripts:** `CitationFirewall` rejects any claim missing Tier 1/Tier 2 verbatim alignment or violating causal chronology rather than using fuzzy guessing (`fomc-statement-audit` kept `8/20`, `polyglot-etymology` kept `7/12`).
2. **When RAG is enough:** Topic-hinted vector RAG scores `12/12` when you already know what to query; Lacuna's `4M` advantage (`12/12` across 2 trials, `0/4` FPR vs `0/12` blind RAG and `0/3` past `500K` for `nemotron-3-ultra`) is strictly on blind discovery and `>1M`-token cross-archive contradictions.
