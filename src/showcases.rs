use clap::ValueEnum;

/// Selectable Showcase Engine built atop the core `lacuna-engine` 4M-context engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShowcaseEngine {
    /// Contemporaneous SEC EDGAR filings: 8-K/MD&A claims vs. buried 10-K/10-Q risk factors & footnotes
    #[value(name = "sec-disclosure-audit")]
    SecDisclosureAudit,
    /// Federal Reserve FOMC public press statements vs. closed-door verbatim meeting transcripts (2007-2020)
    #[value(name = "fomc-statement-audit")]
    FomcStatementAudit,
    /// Diachronic encyclopedia drift & erasure audit (1771 -> 1842 -> 1911 -> 1922 -> 2026)
    #[value(name = "edition-diff")]
    EditionDiff,
    /// Multilingual comparative philology, cognate chains & semantic drift across language families
    #[value(name = "polyglot-etymology")]
    PolyglotEtymology,
    /// Coordinated press framing, statutory omissions & narrative discrepancy detection
    #[value(name = "press-vs-primary", alias = "propaganda-analysis")]
    PressVsPrimary,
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
    pub enforce_chronology: bool,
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
            tagline: "Contrasts upbeat 8-K press releases & MD&A commentary against multi-year 10-K/10-Q Risk Factors and footnotes across 2.75M+ tokens.",
            default_input: "showcases/sec-disclosure-audit/sample_sec_svb.jsonl",
            default_bundle: "viewer/sec_disclosure_3_6m_bundle.json",
            default_db: "sec_audit",
            enforce_chronology: true,
            glossary: "- SVB Financial Group (org)\n- Silicon Valley Bank (org)\n- Federal Reserve Board (org)\n- FDIC (org)\n- Greg Becker (person)\n- Daniel Beck (person)",
            pass1_prompt: "TASK: PASS 1 — ISSUER, EXECUTIVE, REGULATOR & BALANCE-SHEET ENTITY RESOLUTION.\n\
Identify 20 to 30 key issuers, subsidiaries, executives, regulators, accounting standards, and financial instruments (`entity_type` MUST be `person`, `org`, `legislation`, or `think_tank`) \
and emit AT MOST 45 high-confidence mentions. Every `mentions[i].doc_id` MUST be ONLY a bare single exact DOC_ID string from a header (e.g. `S0001`), NEVER extra keys or lists. Reason briefly and emit compact JSON.",
            pass2_prompt: "TASK: PASS 2 — DISCLOSURE TERMINOLOGY DRIFT & RISK RECLASSIFICATION FRAMES.\n\
Detect 6 to 10 systematic disclosure shifts across filings (e.g., held-to-maturity securities duration risk, uninsured deposit concentration, interest-rate sensitivity language softened or omitted, liquidity buffer framing). \
Emit RFC3339 `first_seen_at` and exact `propagating_doc_ids`. Reason briefly and emit compact JSON.",
            pass3_prompt: "TASK: PASS 3 — CAUSAL MATERIAL DISCLOSURE OMISSIONS & RISK-FACTOR CONTRADICTIONS.\n\
Emit 14 to 18 high-signal material omissions or contradictions contrasting later upbeat `8-K` press releases, investor letters, `DEF 14A`, or `10-Q`/`10-K` summaries (`outlet_doc_id`) \
against earlier or same-period `10-K` / `10-Q` Risk Factors, HTM/AFS securities notes, or deposit concentration disclosures (`primary_source_doc_id`). \
STRICT CAUSAL CHRONOLOGY RULE: `outlet_doc_id` MUST be published ON OR AFTER `primary_source_doc_id` (`outlet_date >= primary_date`). NEVER cite a later filing as `primary_source_doc_id` for an earlier `outlet_doc_id` — temporal violations are automatically rejected. \
ANTI-BOILERPLATE RULE: Do NOT emit generic 1-sentence boilerplate risk headings (e.g. 'Liquidity risk could impair our ability to fund operations'); focus on concrete numeric/accounting/policy commitments and reversals (AFS non-sale intent vs March 8 loss sale, HTM unrealized losses & duration mismatch, uninsured deposit totals, deposit-growth capital dilution, interest-rate swaps, risk governance). \
`outlet_doc_id` and `primary_source_doc_id` MUST be TWO DISTINCT single exact DOC_IDs from the headers. \
`primary_quote` MUST be copied character-for-character from `primary_source_doc_id` (12 to 35 continuous words, exact punctuation/case, NO ellipses `...`, NO paraphrasing, NO silent corrections). \
Prioritize forward-in-time pairs separated by >128K to 2M+ tokens. Reason briefly and emit compact JSON.",
        },
        ShowcaseEngine::FomcStatementAudit => ShowcaseSpec {
            engine,
            id: "fomc-statement-audit",
            name: "Federal Reserve FOMC Statements vs. Verbatim Transcripts (4M)",
            tagline: "Contrasts public FOMC post-meeting press statements against closed-door verbatim FOMC transcripts across 2007-2009 and 2019-2020.",
            default_input: "showcases/fomc-statement-audit/sample_fomc.jsonl",
            default_bundle: "viewer/fomc_statement_3_4m_bundle.json",
            default_db: "fomc_audit",
            enforce_chronology: true,
            glossary: "- Federal Open Market Committee (org)\n- Ben Bernanke (person)\n- Jerome Powell (person)\n- Timothy Geithner (person)\n- Janet Yellen (person)\n- Donald Kohn (person)\n- Bear Stearns (org)\n- Lehman Brothers (org)\n- AIG (org)\n- Primary Dealer Credit Facility (legislation)",
            pass1_prompt: "TASK: PASS 1 — FOMC PARTICIPANTS, INSTITUTIONS & POLICY INSTRUMENTS.\n\
Identify 20 to 30 key Federal Reserve officials, FOMC members, financial institutions, crisis liquidity facilities, and monetary instruments \
(`entity_type` MUST be `person`, `org`, `legislation`, or `think_tank`) and emit AT MOST 45 high-confidence mentions. \
Every `mentions[i].doc_id` MUST be ONLY a bare single exact DOC_ID string from a header (e.g. `F0001`), NEVER extra keys or lists. Reason briefly and emit compact JSON.",
            pass2_prompt: "TASK: PASS 2 — FOMC INTERNAL-TO-PUBLIC FRAMING & RISK DRIFT.\n\
Detect 6 to 10 systematic shifts in monetary and systemic-risk framing across cycles (e.g., subprime 'contained' framing vs systemic contagion warnings, repo/funding market stress, zero-bound & QE emergency transitions, inflation persistence vs 'transitory' language). \
Emit RFC3339 `first_seen_at` and exact `propagating_doc_ids`. Reason briefly and emit compact JSON.",
            pass3_prompt: "TASK: PASS 3 — PUBLIC FOMC STATEMENTS VS. CLOSED-DOOR TRANSCRIPT OMISSIONS.\n\
Emit 18 to 22 high-signal material omissions or contradictions contrasting a public FOMC Press Statement (`outlet_doc_id`, `fomc_statement`) \
against a closed-door FOMC Meeting or Conference Call Transcript (`primary_source_doc_id`, `fomc_transcript`). \
STRICT CAUSAL CHRONOLOGY RULE: `outlet_doc_id` MUST be published ON OR AFTER `primary_source_doc_id` (`outlet_date >= primary_date`). \
CROSS-MEETING SPAN RULE: At least HALF of your findings MUST pair an earlier transcript (`primary_source_doc_id`) against a LATER FOMC press statement (`outlet_doc_id`) separated by >128K to >1.5M tokens later in the dossier (e.g., 2007-2008 internal warnings still omitted or contradicted in later 2008-2009 or 2020 statements), alongside key same-day transcript-vs-statement omissions. \
`outlet_doc_id` and `primary_source_doc_id` MUST be TWO DISTINCT single exact DOC_IDs from the headers. \
ANTI-PARAPHRASE / NO-MEMORY RULE: Copy `primary_quote` verbatim character-for-character from the exact text of `primary_source_doc_id` in this prompt (12 to 30 continuous words, exact punctuation/case, NO ellipses `...`, NEVER quote from memory, NEVER insert parenthetical acronyms like `(ABCP)`, NEVER alter wording). \
Focus on concrete substantive warnings (named institution fragility, funding/repo freezes, recession/solvency probabilities, policy dissents, balance-sheet risks). Reason briefly and emit compact JSON.",
        },
        ShowcaseEngine::EditionDiff => ShowcaseSpec {
            engine,
            id: "edition-diff",
            name: "255-Year Encyclopedia Edition-Diff Showcase (1771->2026)",
            tagline: "Tracks terminological erasure, paradigm shifts & historical witness loss across 1771, 1842, 1911, 1920-1922, and 2026 encyclopedias.",
            default_input: "showcases/edition-diff/sample_edition_diff.jsonl",
            default_bundle: "viewer/edition_diff_1771_2026_bundle.json",
            default_db: "edition_evolution",
            enforce_chronology: true,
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
            enforce_chronology: true,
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
            enforce_chronology: false,
            glossary: "- Franz Bopp (person)\n- Friedrich Max Müller (person)\n- Robert Caldwell (person)\n- Walter W. Skeat (person)\n- Glottolog (org)\n- Concepticon (org)",
            pass1_prompt: "TASK: PASS 1 — PHILOLOGISTS, LEXICOGRAPHERS & COMPARATIVE CORPORA.\n\
Identify 20 to 30 key philologists, linguists, Sanskrit/Dravidian scholars, classical lexicons, and linguistic consortia \
(`entity_type`: `person`, `org`, `legislation`, `think_tank`) and emit AT MOST 45 high-confidence mentions to single exact DOC_ID strings from the headers. Reason briefly and emit compact JSON.",
            pass2_prompt: "TASK: PASS 2 — CROSS-FAMILY MORPHEME, SOUND-LAW & SEMANTIC DRIFT CHAINS.\n\
Extract 6 to 10 systematic cognate shifts, sound-law correspondences, or cross-family semantic fields uniting Indo-European (Sanskrit/Greek/Latin/Germanic), \
Sino-Tibetan/CJK (Unihan), Dravidian, Uralic, Turkic, and Afro-Asiatic witnesses with exact `propagating_doc_ids`. Reason briefly and emit compact JSON.",
            pass3_prompt: "TASK: PASS 3 — PHILOLOGICAL OMISSIONS & CROSS-FAMILY COLLISIONS.\n\
Flag 10 to 14 concrete empirical gaps or collisions comparing 19th-century classical treatises against modern \
cross-family CLDF/Concepticon/NorthEuraLex/ASJP/Glottolog/Unihan evidence. \
`primary_quote` MUST be copied character-for-character from `primary_source_doc_id` (12 to 30 continuous words, NO ellipses `...`, NO paraphrasing, NO silent spelling corrections) AND must directly state or prove the exact claim in `omitted_fact` (never pair a quote about one language family with an `omitted_fact` about an unrelated family). \
`outlet_doc_id` MUST be a distinct contrasting document separated by >128K tokens where possible. Keep hidden reasoning brief and emit compact JSON directly.",
        },
    }
}

pub fn all_showcases() -> Vec<ShowcaseSpec> {
    let _ = STRICT_QUOTE_RULE;
    vec![
        get_showcase(ShowcaseEngine::SecDisclosureAudit),
        get_showcase(ShowcaseEngine::FomcStatementAudit),
        get_showcase(ShowcaseEngine::EditionDiff),
        get_showcase(ShowcaseEngine::PolyglotEtymology),
        get_showcase(ShowcaseEngine::PressVsPrimary),
    ]
}
