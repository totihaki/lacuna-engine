use clap::ValueEnum;

/// Selectable Showcase Engine built atop the core `lacuna-engine` 4M-context engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShowcaseEngine {
    /// Contemporaneous SEC EDGAR filings: 8-K/MD&A claims vs. buried 10-K/10-Q risk factors & footnotes
    #[value(name = "sec-disclosure-audit")]
    SecDisclosureAudit,
    /// Diachronic encyclopedia drift & erasure audit (1771 -> 1842 -> 1911 -> 1922 -> 2026)
    #[value(name = "edition-diff")]
    EditionDiff,
    /// Coordinated press framing, statutory omissions & narrative discrepancy detection
    #[value(name = "press-vs-primary", alias = "propaganda-analysis")]
    PressVsPrimary,
    /// Multilingual comparative philology, cognate chains & semantic drift across language families
    #[value(name = "polyglot-etymology")]
    PolyglotEtymology,
}

/// Declarative specification for a showcase engine running over the prefix-cached 3-pass pipeline.
#[derive(Debug, Clone)]
pub struct ShowcaseSpec {
    pub engine: ShowcaseEngine,
    pub id: &'static str,
    pub name: &'static str,
    pub tagline: &'static str,
    pub default_input: &'static str,
    pub default_bundle: &'static str,
    pub default_db: &'static str,
    pub glossary: &'static str,
    pub pass1_prompt: &'static str,
    pub pass2_prompt: &'static str,
    pub pass3_prompt: &'static str,
}

const STRICT_QUOTE_RULE: &str =
    "`primary_quote` MUST be copied character-for-character from `primary_source_doc_id` \
     (12 to 35 continuous words, exact punctuation/case, NO ellipses `...`, NO paraphrasing, \
     NO silent spelling corrections). Prioritize high-signal document pairs separated by >128K tokens where possible.";

pub fn get_showcase(engine: ShowcaseEngine) -> ShowcaseSpec {
    match engine {
        ShowcaseEngine::SecDisclosureAudit => ShowcaseSpec {
            engine,
            id: "sec-disclosure-audit",
            name: "SEC Disclosure & Risk-Factor Drift Audit (EDGAR 4M)",
            tagline: "Contrasts upbeat 8-K press releases & MD&A commentary against multi-year 10-K/10-Q Risk Factors and footnotes across 3.6M+ tokens.",
            default_input: "showcases/sec-disclosure-audit/sample_sec_svb.jsonl",
            default_bundle: "viewer/sec_disclosure_3_6m_bundle.json",
            default_db: "sec_audit",
            glossary: "- SVB Financial Group (org)\n- Silicon Valley Bank (org)\n- Federal Reserve Board (org)\n- FDIC (org)\n- Greg Becker (person)\n- Daniel Beck (person)",
            pass1_prompt: "TASK: PASS 1 — ISSUER, EXECUTIVE, REGULATOR & BALANCE-SHEET ENTITY RESOLUTION.\n\
Identify 20 to 30 key issuers, subsidiaries, executives, regulators, accounting standards, and financial instruments (`entity_type` MUST be `person`, `org`, `legislation`, or `think_tank`) \
and emit AT MOST 45 high-confidence mentions. Every `mentions[i].doc_id` MUST be ONLY a bare single exact DOC_ID string from a header (e.g. `S0001`), NEVER extra keys or lists. Reason briefly and emit compact JSON.",
            pass2_prompt: "TASK: PASS 2 — DISCLOSURE TERMINOLOGY DRIFT & RISK RECLASSIFICATION FRAMES.\n\
Detect 6 to 10 systematic disclosure shifts across filings (e.g., held-to-maturity securities duration risk, uninsured deposit concentration, interest-rate sensitivity language softened or omitted, liquidity buffer framing). \
Emit RFC3339 `first_seen_at` and exact `propagating_doc_ids`. Reason briefly and emit compact JSON.",
            pass3_prompt: "TASK: PASS 3 — MATERIAL DISCLOSURE OMISSIONS & RISK-FACTOR CONTRADICTIONS.\n\
Emit 12 to 18 high-signal material omissions or contradictions contrasting upbeat `8-K` press releases, investor letters, or `MD&A` summaries (`outlet_doc_id`) \
against buried `10-K` / `10-Q` Risk Factors, HTM/AFS securities notes, or deposit concentration disclosures (`primary_source_doc_id`). \
`outlet_doc_id` and `primary_source_doc_id` MUST be TWO DISTINCT single exact DOC_IDs from the headers. \
`primary_quote` MUST be copied character-for-character from `primary_source_doc_id` (12 to 35 continuous words, exact punctuation/case, NO ellipses `...`, NO paraphrasing, NO silent corrections). \
Prioritize cross-filing pairs separated by >128K tokens. Reason briefly and emit compact JSON.",
        },
        ShowcaseEngine::EditionDiff => ShowcaseSpec {
            engine,
            id: "edition-diff",
            name: "255-Year Encyclopedia Edition-Diff Showcase (1771->2026)",
            tagline: "Tracks terminological erasure, paradigm shifts & historical witness loss across 1771, 1842, 1911, 1920-1922, and 2026 encyclopedias.",
            default_input: "showcases/edition-diff/sample_edition_diff.jsonl",
            default_bundle: "viewer/edition_diff_1771_2026_bundle.json",
            default_db: "edition_evolution",
            glossary: "- Royal Society of London (org)\n- Federal Reserve System (org)\n- Sir Isaac Newton (person)\n- Marcus Vitruvius Pollio (person)",
            pass1_prompt: "TASK: PASS 1 — AUTHORITIES, SCIENTISTS & INSTITUTIONS ACROSS EDITIONS.\n\
Identify 20 to 30 real historical authorities, scientists, jurists, encyclopedists, or institutions cited across strata \
(`person`, `org`, `legislation`, or `think_tank`; NEVER output headwords or ED-* strings as entities) and emit AT MOST 45 high-confidence mentions to single exact DOC_IDs. Reason briefly and emit compact JSON.",
            pass2_prompt: "TASK: PASS 2 — PARADIGM SHIFT & TERMINOLOGICAL ERASURE FRAMES (1771 -> 2026).\n\
Identify 6 to 10 systematic disciplinary or doctrinal shifts (e.g., aether -> relativity, alchemy -> chemistry, sovereign immunity narrowing, \
miasma -> germ theory, gold standard -> fiat central banking). Cite exact `propagating_doc_ids`. Reason briefly and emit compact JSON.",
            pass3_prompt: "TASK: PASS 3 — CROSS-EDITION OMISSIONS & ANACHRONISMS.\n\
Identify 12 to 18 concrete erasures or paradigm compressions comparing an earlier stratum (`primary_source_doc_id`) against a later edition (`outlet_doc_id`). \
Use TWO DISTINCT single exact DOC_IDs. `primary_quote` MUST be copied character-for-character from `primary_source_doc_id` (12 to 35 continuous words, exact punctuation/case, NO ellipses `...`, NO paraphrasing, NO silent spelling corrections). \
Prioritize pairs separated by >128K tokens. Reason briefly and emit compact JSON.",
        },
        ShowcaseEngine::PressVsPrimary => ShowcaseSpec {
            engine,
            id: "press-vs-primary",
            name: "Press-vs-Primary Structural Omission Showcase",
            tagline: "Correlates contemporaneous press coverage against primary regulatory, statutory, and economic records to isolate omitted facts.",
            default_input: "data/sample_corpus_50k.jsonl",
            default_bundle: "viewer/live_dec2026_bundle.json",
            default_db: "awareness",
            glossary: "- Bank for International Settlements (org)\n- European Commission (org)\n- Federal Reserve System (org)\n- Dutch Republic / States General (org)",
            pass1_prompt: "TASK: PASS 1 — ENTITY & INSTITUTIONAL ACTOR RESOLUTION.\n\
Identify 20 to 30 key statesmen, journalists, central banks, intelligence/regulatory agencies, treaties, or news outlets \
(`entity_type` MUST be `person`, `org`, `legislation`, or `think_tank`) and emit AT MOST 45 high-confidence mentions. \
Every `mentions[i].doc_id` MUST be ONLY a bare single exact DOC_ID string from a header (e.g. `D0042`), NEVER extra JSON keys, embedded quotes, or comma-separated lists. Reason briefly and emit compact JSON.",
            pass2_prompt: "TASK: PASS 2 — SYNCHRONIZED FRAMING & LEXICON PROPAGATION.\n\
Detect 6 to 10 coordinated narratives, recurring tropes, or abrupt terminology shifts propagating across disparate sources. \
Emit RFC3339 `first_seen_at` and exact `propagating_doc_ids`. Reason briefly and emit compact JSON.",
            pass3_prompt: "TASK: PASS 3 — STRUCTURAL OMISSION & CONTRADICTION MATRIX.\n\
Emit 12 to 18 high-signal omissions contrasting secondary press narratives (`outlet_doc_id`) against primary regulatory, statutory, or research evidence (`primary_source_doc_id`). \
FORBID cross-century genre mismatches unless the secondary article explicitly cites or summarizes that historical event/treaty; explain in `omitted_fact` why the omitted primary fact is directly material to the secondary article's specific claim. \
Use TWO DISTINCT single exact DOC_IDs. `primary_quote` MUST be copied character-for-character from `primary_source_doc_id` (12 to 35 continuous words, NO ellipses `...`, NO paraphrasing, NO silent spelling corrections). \
Prioritize pairs separated by >128K tokens. Reason briefly and emit compact JSON.",
        },
        ShowcaseEngine::PolyglotEtymology => ShowcaseSpec {
            engine,
            id: "polyglot-etymology",
            name: "Polyglot Etymology & Philology Showcase (Multilingual 4M)",
            tagline: "Synthesizes Concepticon, NorthEuraLex, ASJP, WALS, Glottolog, CLTS, OMW, Monier-Williams Sanskrit & Unihan alongside 19th-century comparative philology in one 4M pass.",
            default_input: "showcases/polyglot-etymology/sample_polyglot_corpus.jsonl",
            default_bundle: "viewer/polyglot_etymology_bundle.json",
            default_db: "polyglot_etymology",
            glossary: "- Franz Bopp (person)\n- Friedrich Max Müller (person)\n- Robert Caldwell (person)\n- Walter W. Skeat (person)\n- Glottolog (org)\n- Concepticon (org)",
            pass1_prompt: "TASK: PASS 1 — PHILOLOGISTS, LEXICOGRAPHERS & COMPARATIVE CORPORA.\n\
Identify 20 to 30 key philologists, linguists, Sanskrit/Dravidian scholars, classical lexicons, and linguistic consortia \
(`entity_type`: `person`, `org`, `legislation`, `think_tank`) and emit AT MOST 45 high-confidence mentions to single exact DOC_ID strings from the headers. Reason briefly and emit compact JSON.",
            pass2_prompt: "TASK: PASS 2 — CROSS-FAMILY MORPHEME, SOUND-LAW & SEMANTIC DRIFT CHAINS.\n\
Extract 6 to 10 systematic cognate shifts, sound-law correspondences, or cross-family semantic fields uniting Indo-European (Sanskrit/Greek/Latin/Germanic), \
Sino-Tibetan/CJK (Unihan), Dravidian, Uralic, Turkic, and Afro-Asiatic witnesses with exact `propagating_doc_ids`. Reason briefly and emit compact JSON.",
            pass3_prompt: "TASK: PASS 3 — PHILOLOGICAL OMISSIONS & CROSS-FAMILY COLLISIONS.\n\
Flag 8 to 12 concrete empirical gaps or collisions comparing 19th-century classical treatises against modern \
cross-family CLDF/Concepticon/NorthEuraLex/ASJP/Glottolog/Unihan evidence. `primary_source_doc_id` MUST be the exact document from which `primary_quote` is copied character-for-character (12 to 35 continuous words, NO ellipses `...`, NO paraphrasing, NO silent spelling corrections), \
and `outlet_doc_id` MUST be a distinct contrasting document separated by >128K tokens where possible. Keep hidden reasoning brief and emit compact JSON directly.",
        },
    }
}

pub fn all_showcases() -> Vec<ShowcaseSpec> {
    let _ = STRICT_QUOTE_RULE;
    vec![
        get_showcase(ShowcaseEngine::SecDisclosureAudit),
        get_showcase(ShowcaseEngine::EditionDiff),
        get_showcase(ShowcaseEngine::PressVsPrimary),
        get_showcase(ShowcaseEngine::PolyglotEtymology),
    ]
}
