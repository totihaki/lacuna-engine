# Engines Briefing: Design, Originality, Usefulness & Competition Audit

This briefing provides an honest architectural assessment of the engines inside `mimir-savant-bridge` and their relationship to prior art on GitHub, produced as part of Vör's pre-submission audit.

---

## 1. Honest Architecture: One Core Engine, Three Rust Showcases, Four Domain Applications

A fair technical review must be explicit about what is distinct code versus prompt/corpus specialization:

1. **The Core Engine (`src/` — genuine Rust systems contribution):**
   - `SmartBatcher` (`src/batcher.rs`): Chronologically locks a deterministic dossier prefix up to `3.85M` tokens so prefix caches hit reliably across multi-pass sweeps.
   - `SavantClient` (`src/savant.rs`): Prefix-cached SSE streaming client with `429`/5xx backoff retry, uniform `reasoning_effort` enforcement, flexible historical date parsing (`deserialize_flexible_utc`), `TruncatedByReasoning` detection, and UTF-8 / control-char / invalid-escape JSON sanitization.
   - `CitationFirewall` (`src/firewall.rs`): Zero-trust verification layer that validates every cited `DOC_ID` against the locked manifest, **verifies `primary_quote` substrings/4-grams deterministically against source document bodies** (`verify_quote_in_body`), and commits atomically via idempotent SurrealDB `UPSERT` / `INSERT RELATION ... ON DUPLICATE KEY UPDATE`.
2. **Three Registered Rust Showcases (`src/showcases.rs` — selectable via `--engine`):**
   - `propaganda-analysis`
   - `edition-diff`
   - `polyglot-etymology`
3. **Four Further Domain Applications (Python batch scripts using the same 3-pass schema):**
   - `poam-ontology` (Concepticon / OMW / legal ontology alignment)
   - `cross-lingual-kg` (Person/place & financial institution entity resolution across chronicles and numismatics)
   - `multilingual-narrative` (Cross-cultural flood/deluge motif comparison across Vedic, Eddic, Celtic, and classical corpora)
   - `multilingual-legal` (Roman *lex regia* to crown privilege sovereign immunity and central-bank emergency charter studies)

---

## 2. Prior-Art Comparison (Verified Against Public GitHub Repositories)

We do **not** claim to be the only long-context, propaganda, encyclopedia-diff, or etymology project. Below is how `mimir-savant-bridge` compares to verified public repositories inspected during our audit:

| Project | Repository | Focus & Approach | How `mimir-savant-bridge` Differs |
|---|---|---|---|
| **LC vs RAG** | `lixinze777/LC_VS_RAG` | Academic evaluation benchmark comparing Long Context vs RAG on QA benchmarks | Focuses on QA accuracy; does **not** build an operational prefix-cached extraction + zero-trust graph-commit pipeline |
| **RefChecker** | `markrussinovich/refchecker` *(MIT)* | Verifies academic paper citations via CrossRef/Semantic Scholar/OpenAlex + web search | Open-web scholarly bibliography checker; ours performs **closed-corpus `DOC_ID` + verbatim quote grounding** at 3.5M–4M scale before graph DB writeback |
| **Propasafe / PTC** | `wewakesharma/propasafe` & SemEval-2020 Task 11 | Fine-tuned BERT + LLM classifiers detecting 17–18 closed rhetorical techniques within single articles | Single-article classifier; detects *present rhetoric*, whereas our engine detects **absent facts omitted across outlets/primary decrees** |
| **TimeLens / KP-Editions** | `mohanadkandil/knowledge-across-time` & `TU-plogan/kp-editions` | Britannica (1768–1860) vs Wikipedia via VLM/retrieval; TEI/XML historical editions | Retrieval/article-level comparison; ours places multiple editions plus primary scientific treatises (`377` docs, `3.48M` tokens) into **one attention window** to surface cross-entry omissions |
| **Etymology Atlas / Etymologistics** | `data-poems/etymology-atlas` *(CC BY-SA 3.0)* & `GriffinCanCode/Etymologistics` | Parquet cognate graphs (`IE-CoR`/WALS/Glottolog) & Wiktionary RAG visualization | Structured table lookups & RAG trees; ours jointly attends modern typological datasets alongside 19th-century treatises (`3.98M` tokens) to surface semantic omissions |

**Distinctive niche:** Combining **single-pass multi-million-token prefix-cached extraction** (targeting *structural omissions* across documents separated by 1M–3.6M tokens) with a **zero-trust Rust Citation Firewall** (ID + quote grounding before graph persistence) across investigative journalism, historical edition drift, and comparative philology.

---

## 3. Per-Showcase Evaluation, Usefulness & Honest Audit Weaknesses

### A. `propaganda-analysis`
- **Design:** Contrasts modern primary regulatory/research filings (`primary_regulatory`/`primary_research` at front), `PASS`-OCR banking/charter/propaganda treatises (`primary_treatise` in middle), and contemporary Dec 2026 periodicals (`periodical` at tail) across Passes 1–3 (`414` docs, `3.42M` prompt tokens).
- **Usefulness:** Investigative journalism, regulatory compliance auditing, historical press forensics, and corporate disclosure reconciliation.
- **Audit Finding & Final Result:** In our initial `3.87M` run (`propaganda_3_8m_bundle.json`), `CitationFirewall` checked `DOC_ID`s (`0` ID rejections), **but a deterministic quote audit revealed `0/8` exact verbatim quotes** due to long-s (`f`/`ſ`) OCR noise and Savant mis-indexing adjacent parts. After adding `CitationFirewall::verify_quote_in_body`, excluding `FLAG_CLOUD_OCR`/`REJECT_CORRUPT` books, and rebuilding `propaganda_3_8m.jsonl` with uniform `D0001..D0414` IDs, our final `3.42M` run delivered **`26` entities, `43/43` mentions (`0` rejected), `10/10` frames, `3` unverified quotes filtered out by the Firewall, and `4/4` (`100.0%`) kept omissions quote-verified** (`3` exact + `1` approx).

### B. `edition-diff`
- **Design:** Packs `1771`, `1911`, and early-20th-century encyclopedia strata alongside primary natural philosophy and monetary treatises (`377` docs, `3.48M` tokens).
- **Usefulness:** History of science, historiographical drift audits, curriculum/reference integrity checks, and digital humanities.
- **Audit Result:** **`9/9` (`100.0%`) verbatim quotes verified exact**, `0` Firewall rejections (`30` entities, `33/33` mentions, `8/8` frames), **`99.998%` prefix cache hit** across passes, and **`31.2%` of findings span `> 1M` tokens**.

### C. `polyglot-etymology`
- **Design:** Jointly packs *Concepticon*, *NorthEuraLex*, *ASJP*, *WALS*, *Glottolog*, *CLTS*, *OMW*, *Monier-Williams Sanskrit*, and *Unicode Unihan* alongside `PASS`-OCR comparative grammars (`95` unique 1-slice documents, `3.74M` prompt tokens).
- **Usefulness:** Historical linguistics, dictionary/thesaurus alignment QA, ontology engineering, and digital humanities.
- **Audit Finding & Final Result:** An earlier mixed-ID run rejected `22/39` Pass 1 mentions due to `-` vs `_` separator swaps at `3.98M` tokens. Switching to uniform `P0001..P0095` IDs and 1 slice per book eliminated all ID errors (`30` entities, **`44/44` mentions with `0` rejected**, `6/6` frames), while `CitationFirewall::verify_quote_in_body` filtered out `4` paraphrased quotes and retained **`3/3` (`100.0%`) verbatim exact omissions** (`40.0%` spanning `> 1M` tokens).

---

## 4. Known Weaknesses (Transparently Documented)
1. **Quote grounding was essential post-audit:** `DOC_ID` checks alone do not prevent paraphrased or cross-slice quotes (`CitationFirewall::verify_quote_in_body` now enforces deterministic grounding and filters rejected items out of both SurrealDB commits and exported `DemoBundle` JSON).
2. **Mixed ID formatting invites frontier-scale separator swaps:** Fixed by enforcing uniform alphanumeric+zero-padded IDs (`D0001`, `P0001`).
3. **Sub-1M comparators vs. 4M:** A model with a 1M window (`nemotron-3-ultra-550b:free`) *can* detect pairs within its active window (`5/5` at `480K`, `6/6` in Trial 1 at `904K` though Trial 2 dropped to `0/6`), and topic-hinted RAG works when you already know what to search (`12/12` vs `0/12` blind). The decisive advantage of `subq-savant-1.4` (`12/12 = 100.0%` across `S1–S4` on `3.85M` tokens in `114.8s`) is on **blind corpus audits and `>1M`-token `S4` omissions** where sub-4M models hit a structural ceiling of `0/3` under map-reduce.
