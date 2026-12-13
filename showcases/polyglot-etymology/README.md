# Showcase Engine 3: Polyglot Etymology & Comparative Philology (Multilingual 4M)

Built on the `mimir-savant-bridge` Core Engine (`SmartBatcher` + `SavantClient` + `CitationFirewall`).

## Purpose
Demonstrates 4M-context cross-family comparative philology by uniting structured multilingual linguistic databases alongside classical 19th-century comparative grammars inside one prefix-cached dossier:
- **Concepticon** (`concepticon.tsv`, `conceptrelations.tsv`) — cross-linguistic concept definitions & semantic shift links
- **NorthEuraLex** — phonetic/lexical forms across 107 Eurasian languages (Indo-European, Uralic, Turkic, Dravidian, Sino-Tibetan, Basque, etc.)
- **ASJP** — Swadesh-style comparanda across global African, Amerindian, and Austronesian families
- **WALS, Glottolog & CLTS** — typological parameters and phonetic transcription inventories
- **OpenMultilingualWordnet (OMW)** + **Monier-Williams Sanskrit** + **Unicode Unihan** (Mandarin/Cantonese/Japanese readings & definitions)
- **Classical Treatises** — Bopp (*Vergleichende Grammatik*, 1833), Max Müller (*Science of Language*, 1861), Caldwell (*Comparative Grammar of the Dravidian Languages*, 1856/1913), Skeat (*Etymological Dictionary*, 1882), Sayce (*Principles of Comparative Philology*, 1874), Horne Tooke (*Diversions of Purley*, 1786)

## Run via Unified Showcase CLI
Runs out of the box on the bundled multilingual sample (`sample_polyglot_corpus.jsonl`):
```bash
export SUBQ_API_KEY="your_key_here"
cargo run --release -- showcase --engine polyglot-etymology
```
View the full `2.58M`-char synthesis in Tab 4 (`Polyglot Etymology (Multilingual 4M)`) of `viewer/index.html`.
