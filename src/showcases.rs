use clap::ValueEnum;

/// Selectable Showcase Engine built atop the core `mimir-savant-bridge` 4M-context engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShowcaseEngine {
    /// Coordinated press framing, statutory omissions & disinformation detection
    #[value(name = "propaganda-analysis")]
    PropagandaAnalysis,
    /// Diachronic encyclopedia drift & erasure audit (1771 -> 1842 -> 1911 -> 1922 -> 2026)
    #[value(name = "edition-diff")]
    EditionDiff,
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

pub fn get_showcase(engine: ShowcaseEngine) -> ShowcaseSpec {
    match engine {
        ShowcaseEngine::PropagandaAnalysis => ShowcaseSpec {
            engine,
            id: "propaganda-analysis",
            name: "Propaganda & Structural Omission Showcase",
            tagline: "Correlates synchronized press framing, diplomatic cables & statutory notices across 2.35M+ tokens to isolate omitted primary facts.",
            default_input: "data/sample_corpus_50k.jsonl",
            default_bundle: "viewer/live_dec2026_bundle.json",
            default_db: "awareness",
            glossary: "- Bank for International Settlements (org)\n- European Commission (org)\n- Federal Reserve System (org)\n- Dutch Republic / States General (org)",
            pass1_prompt: "TASK: PASS 1 — ENTITY & INSTITUTIONAL ACTOR RESOLUTION.\n\
Identify 20 to 40 key statesmen, journalists, central banks, intelligence/regulatory agencies, treaties, or news outlets \
(`entity_type` MUST be `person`, `org`, `legislation`, or `think_tank`). Emit mentions citing ONLY single exact DOC_ID strings from the headers.",
            pass2_prompt: "TASK: PASS 2 — SYNCHRONIZED FRAMING & LEXICON PROPAGATION.\n\
Detect 6 to 10 coordinated narratives, recurring tropes, or abrupt terminology shifts propagating across disparate sources. \
Emit RFC3339 `first_seen_at` and exact `propagating_doc_ids`.",
            pass3_prompt: "TASK: PASS 3 — STRUCTURAL OMISSION & CONTRADICTION MATRIX.\n\
Contrast secondary/press/official summaries (`outlet_doc_id`) against primary evidence (`primary_source_doc_id`). \
In EVERY item, `outlet_doc_id` and `primary_source_doc_id` MUST be TWO DISTINCT single exact DOC_IDs from the headers with a verbatim `primary_quote`.",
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
Identify 20 to 40 real historical authorities, scientists, jurists, encyclopedists, or institutions cited across strata \
(`person`, `org`, `legislation`, or `think_tank`; NEVER output headwords or ED-* strings as entities). Map mentions to single exact DOC_IDs.",
            pass2_prompt: "TASK: PASS 2 — PARADIGM SHIFT & TERMINOLOGICAL ERASURE FRAMES (1771 -> 2026).\n\
Identify 6 to 12 systematic disciplinary or doctrinal shifts (e.g., aether -> relativity, alchemy -> chemistry, sovereign immunity narrowing, \
miasma -> germ theory, gold standard -> fiat central banking). Cite exact `propagating_doc_ids`.",
            pass3_prompt: "TASK: PASS 3 — CROSS-EDITION OMISSIONS & ANACHRONISMS.\n\
Identify 6 to 12 concrete erasures or paradigm compressions comparing an earlier stratum (`primary_source_doc_id`) against a later edition (`outlet_doc_id`). \
Use TWO DISTINCT single exact DOC_IDs and a short verbatim `primary_quote`.",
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
Identify 20 to 40 key philologists, linguists, Sanskrit/Dravidian scholars, classical lexicons, and linguistic consortia \
(`entity_type`: `person`, `org`, `legislation`, `think_tank`). Map mentions to single exact DOC_ID strings from the headers.",
            pass2_prompt: "TASK: PASS 2 — CROSS-FAMILY MORPHEME, SOUND-LAW & SEMANTIC DRIFT CHAINS.\n\
Extract 6 to 12 systematic cognate shifts, sound-law correspondences, or cross-family semantic fields uniting Indo-European (Sanskrit/Greek/Latin/Germanic), \
Sino-Tibetan/CJK (Unihan), Dravidian, Uralic, Turkic, and Afro-Asiatic witnesses with exact `propagating_doc_ids`.",
            pass3_prompt: "TASK: PASS 3 — PHILOLOGICAL OMISSIONS & CROSS-FAMILY COLLISIONS.\n\
Flag 6 to 12 concrete empirical gaps or collisions comparing 19th-century classical treatises (`outlet_doc_id` or `primary_source_doc_id`) against modern \
cross-family CLDF/Concepticon/NorthEuraLex/ASJP/Unihan evidence. Use TWO DISTINCT single exact DOC_IDs and a verbatim `primary_quote`.",
        },
    }
}

pub fn all_showcases() -> Vec<ShowcaseSpec> {
    vec![
        get_showcase(ShowcaseEngine::PropagandaAnalysis),
        get_showcase(ShowcaseEngine::EditionDiff),
        get_showcase(ShowcaseEngine::PolyglotEtymology),
    ]
}
