use chrono::Utc;
use clap::{Parser, Subcommand};
use lacuna_engine::batcher::SmartBatcher;
use lacuna_engine::firewall::{
    parse_comparable_date, validate_against_manifest_with_options, CitationFirewall,
};
use lacuna_engine::models::{DemoBundle, DocSummary, LockedDossier};
use lacuna_engine::savant::{PassTelemetry, SavantClient};
use lacuna_engine::showcases::{all_showcases, get_showcase, ShowcaseEngine};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use surrealdb::engine::any;
use surrealdb::opt::auth::Root;
use surrealdb::opt::{Config, WebsocketConfig};
use uuid::Uuid;

#[derive(Parser)]
#[command(
    name = "lacuna-engine",
    about = "Rust + SurrealDB 4.1 macro-synthesis engine for SubQ Savant 1.4 (4M context)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run a minimal connectivity smoke test against SubQ Savant 1.4
    SmokeTest,

    /// Pack local .md/.txt files up to a token budget and run all 3 prefix-cached Savant passes
    DossierTest {
        /// Directory containing .md or .txt documents
        #[arg(long)]
        dir: PathBuf,
        /// Approximate token budget (4 chars/token heuristic)
        #[arg(long, default_value_t = 100_000)]
        max_tokens: usize,
        /// Path to append JSONL telemetry
        #[arg(long, default_value = "benchmarks/results.jsonl")]
        log_file: PathBuf,
    },

    /// Pack a chronological JSONL corpus, run 3 prefix-cached Savant passes, and optionally commit via CitationFirewall
    CorpusRun {
        /// Path to input JSONL (each line: doc_id, source, published_at, body, optional doc_type)
        #[arg(long)]
        input: PathBuf,
        /// Approximate token budget (~3.15 chars/token conservative multilingual heuristic)
        #[arg(long, default_value_t = 3_850_000)]
        max_tokens: usize,
        /// Print exact packed docs, chars, est. tokens, and projected USD cost without calling SubQ API
        #[arg(long)]
        dry_run_tokens: bool,
        /// Optional path to write full DemoBundle JSON (for HTML viewer and forensic reports)
        #[arg(long)]
        output_json: Option<PathBuf>,
        /// Path to append JSONL telemetry
        #[arg(long, default_value = "benchmarks/results.jsonl")]
        log_file: PathBuf,
        /// Optional SurrealDB WebSocket URL (e.g. ws://127.0.0.1:8001) to seed & run live CitationFirewall commit
        #[arg(long)]
        surreal_url: Option<String>,
        #[arg(long, default_value = "mimir")]
        ns: String,
        #[arg(long, default_value = "awareness")]
        db: String,
        /// SurrealDB username (or set SURREAL_USER env var)
        #[arg(long)]
        surreal_user: Option<String>,
        /// SurrealDB password (or set SURREAL_PASS env var)
        #[arg(long)]
        surreal_pass: Option<String>,
        /// Canonical glossary hint injected into Pass 1
        #[arg(
            long,
            default_value = "- British Crown / Privy Council (org)\n- Dutch Republic / States General (org)\n- East India Company (org)\n- Parliament of Great Britain (org)"
        )]
        glossary: String,
        /// Enforce causal chronology (reject omissions where outlet predates primary source)
        #[arg(long, default_value_t = true)]
        enforce_chronology: bool,
        /// Allow anachronistic / bidirectional comparisons (disables causal chronology gate)
        #[arg(long)]
        allow_anachronistic: bool,
    },

    /// List or execute one of the Core Showcase Engines (sec-disclosure-audit, fomc-statement-audit, edition-diff, polyglot-etymology)
    Showcase {
        /// List available showcase engines and exit
        #[arg(long)]
        list: bool,
        /// Which showcase engine to run
        #[arg(long, value_enum)]
        engine: Option<ShowcaseEngine>,
        /// Optional override input JSONL path
        #[arg(long)]
        input: Option<PathBuf>,
        /// Approximate token budget (~3.15 chars/token conservative multilingual heuristic)
        #[arg(long, default_value_t = 3_850_000)]
        max_tokens: usize,
        /// Print exact packed docs, chars, est. tokens, and projected USD cost without calling SubQ API
        #[arg(long)]
        dry_run_tokens: bool,
        /// Optional override output bundle JSON path
        #[arg(long)]
        output_json: Option<PathBuf>,
        /// Path to append JSONL telemetry
        #[arg(long, default_value = "benchmarks/results.jsonl")]
        log_file: PathBuf,
        /// Optional SurrealDB WebSocket URL (e.g. ws://127.0.0.1:8001) to seed & run live CitationFirewall commit
        #[arg(long)]
        surreal_url: Option<String>,
        #[arg(long, default_value = "mimir")]
        ns: String,
        #[arg(long)]
        db: Option<String>,
        #[arg(long)]
        surreal_user: Option<String>,
        #[arg(long)]
        surreal_pass: Option<String>,
        /// Override showcase default to allow anachronistic / bidirectional comparisons
        #[arg(long)]
        allow_anachronistic: bool,
    },

    /// Run full SurrealDB SmartBatcher -> Savant 3-Pass -> CitationFirewall pipeline
    Synthesize {
        /// SurrealDB WebSocket URL (or set SURREAL_WS_URL env var)
        #[arg(long)]
        surreal_url: Option<String>,
        #[arg(long, default_value = "mimir")]
        ns: String,
        #[arg(long, default_value = "awareness")]
        db: String,
        #[arg(long, default_value_t = 3_850_000)]
        max_tokens: i64,
        #[arg(long, default_value_t = 30)]
        lookback_days: i64,
    },
}

#[derive(Debug, Deserialize)]
struct InputDocRecord {
    doc_id: String,
    source: String,
    published_at: String,
    body: String,
    #[serde(default = "default_doc_type")]
    doc_type: String,
}

fn default_doc_type() -> String {
    "article".to_string()
}

fn load_api_key() -> Result<String, Box<dyn std::error::Error>> {
    let _ = dotenvy::dotenv();
    if std::env::var("SUBQ_API_KEY").is_err()
        && matches!(
            std::env::var("LACUNA_ALLOW_PARENT_ENV").as_deref(),
            Ok("1") | Ok("true")
        )
    {
        let _ = dotenvy::from_path("../.env");
    }
    Ok(std::env::var("SUBQ_API_KEY")?)
}

fn append_telemetry(
    path: &PathBuf,
    rows: &[PassTelemetry],
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    for row in rows {
        writeln!(f, "{}", serde_json::to_string(row)?)?;
    }
    Ok(())
}

struct CorpusPipelineConfig {
    input: PathBuf,
    max_tokens: usize,
    dry_run_tokens: bool,
    output_json: Option<PathBuf>,
    log_file: PathBuf,
    surreal_url: Option<String>,
    ns: String,
    db_name: String,
    surreal_user: Option<String>,
    surreal_pass: Option<String>,
    enforce_chronology: bool,
    prompts: (String, String, String),
}

async fn execute_corpus_pipeline(
    cfg: CorpusPipelineConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = File::open(&cfg.input)?;
    let reader = BufReader::new(file);
    let mut records = Vec::new();
    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let rec: InputDocRecord = serde_json::from_str(trimmed)?;
        records.push(rec);
    }

    records.sort_by(|a, b| {
        let da = parse_comparable_date(&a.published_at);
        let db = parse_comparable_date(&b.published_at);
        da.cmp(&db)
            .then_with(|| a.published_at.cmp(&b.published_at))
            .then_with(|| a.doc_id.cmp(&b.doc_id))
    });

    // Conservative multilingual tokenization heuristic (~3.15 chars/token) to prevent 4M overflow
    let max_chars = ((cfg.max_tokens as f64) * 3.15) as usize;
    let mut prefix = String::with_capacity(max_chars.min(16 * 1024 * 1024));
    let mut valid_doc_ids = HashSet::new();
    let mut doc_bodies = HashMap::new();
    let mut doc_dates = HashMap::new();
    let mut doc_summaries = Vec::new();
    let mut total_chars = 0usize;

    for rec in records {
        if !valid_doc_ids.insert(rec.doc_id.clone()) {
            continue;
        }
        let header = format!(
            "=== DOC_ID: {} | SOURCE: {} | DATE: {} | TYPE: {} ===\n",
            rec.doc_id, rec.source, rec.published_at, rec.doc_type
        );
        let body_clean = rec.body.trim();
        let block_len = header.len() + body_clean.len() + 2;
        if total_chars + block_len > max_chars && !doc_summaries.is_empty() {
            valid_doc_ids.remove(&rec.doc_id);
            break;
        }
        doc_bodies.insert(rec.doc_id.clone(), body_clean.to_string());
        doc_dates.insert(rec.doc_id.clone(), rec.published_at.clone());
        prefix.push_str(&header);
        prefix.push_str(body_clean);
        prefix.push_str("\n\n");
        total_chars += block_len;
        doc_summaries.push(DocSummary {
            doc_id: rec.doc_id,
            source: rec.source,
            published_at: rec.published_at,
            doc_type: rec.doc_type,
            approx_tokens: ((block_len as f64) / 3.15).round() as i64,
        });
    }

    let batch_id = format!("batch_{}", Uuid::now_v7().simple());
    let approx_tokens = ((total_chars as f64) / 3.15) as i64;
    let est_3pass_usd = (approx_tokens as f64 / 1_000_000.0) * (0.10 + 0.02) + 0.02;
    println!(
        "Locked corpus dossier {} ({} docs, {} chars, ~{} tokens @ 3.15 chars/tok, est 3-pass ~${:.2})",
        batch_id,
        doc_summaries.len(),
        total_chars,
        approx_tokens,
        est_3pass_usd
    );
    if cfg.dry_run_tokens {
        println!("[DRY-RUN] Preflight complete. Zero SubQ API calls made.");
        return Ok(());
    }
    let api_key = load_api_key()?;

    let dossier = LockedDossier {
        batch_id: batch_id.clone(),
        total_tokens: approx_tokens,
        serialized_prefix: prefix,
        valid_doc_ids,
        doc_bodies,
        doc_dates,
    };

    let savant = SavantClient::new(api_key)?.with_max_tokens(49_152);
    let bundle = savant
        .run_three_pass_with_prompts(&dossier, &cfg.prompts.0, &cfg.prompts.1, &cfg.prompts.2)
        .await?;
    append_telemetry(&cfg.log_file, &bundle.telemetry)?;

    let validated = validate_against_manifest_with_options(
        &dossier,
        bundle.pass1.clone(),
        bundle.pass2.clone(),
        bundle.pass3.clone(),
        cfg.enforce_chronology,
    );
    let mut firewall_report = validated.report.clone();

    if let Some(ref out_path) = cfg.output_json {
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let prelim = DemoBundle {
            batch_id: batch_id.clone(),
            doc_count: doc_summaries.len(),
            approx_tokens,
            doc_sources: doc_summaries.clone(),
            telemetry: bundle.telemetry.clone(),
            firewall_report: firewall_report.clone(),
            pass1: validated.accepted_pass1.clone(),
            pass2: validated.accepted_pass2.clone(),
            pass3: validated.accepted_pass3.clone(),
        };
        fs::write(out_path, serde_json::to_string_pretty(&prelim)?)?;
    }

    let surreal_url = cfg
        .surreal_url
        .or_else(|| std::env::var("SURREAL_WS_URL").ok());
    if let Some(url) = surreal_url {
        // SurrealDB 4.1 SDK defaults to 128 MiB; kept explicit for clarity.
        let config = Config::new()
            .websocket(WebsocketConfig::new().max_message_size(Some(128 * 1024 * 1024)))?;
        let db = any::connect((url, config)).await?;
        let u = cfg.surreal_user.or_else(|| std::env::var("SURREAL_USER").ok());
        let p = cfg.surreal_pass.or_else(|| std::env::var("SURREAL_PASS").ok());
        if let (Some(username), Some(password)) = (u, p) {
            db.signin(Root { username, password }).await?;
        }
        db.use_ns(&cfg.ns).use_db(&cfg.db_name).await?;

        let mut seed_rows = Vec::with_capacity(doc_summaries.len());
        for d in &doc_summaries {
            let pub_dt = chrono::DateTime::parse_from_rfc3339(&d.published_at)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            let slug = lacuna_engine::firewall::slugify(&d.doc_id);
            seed_rows.push(serde_json::json!({
                "slug": slug,
                "doc_id": d.doc_id,
                "source": d.source,
                "published_at": pub_dt.to_rfc3339(),
                "content_hash": format!("h_{}", d.doc_id),
                "body": format!("Loaded in batch {}", batch_id),
                "token_count": d.approx_tokens,
            }));
        }

        let chunk_sql = "
            BEGIN TRANSACTION;
            FOR $d IN $docs {
                UPSERT type::record('document', $d.slug) SET
                    doc_id = $d.doc_id,
                    source = $d.source,
                    published_at = type::datetime($d.published_at),
                    content_hash = $d.content_hash,
                    body = $d.body,
                    token_count = $d.token_count,
                    synth_status = 'batched'
                RETURN NONE;
            };
            COMMIT TRANSACTION;
        ";
        for chunk in seed_rows.chunks(200) {
            db.query(chunk_sql)
                .bind(("docs", chunk.to_vec()))
                .await?
                .check()?;
        }

        let manifest_ids: Vec<String> = doc_summaries.iter().map(|d| d.doc_id.clone()).collect();
        let batch_sql = "
            UPSERT type::record('synthesis_batch', $batch_id) SET
                batch_id = $batch_id,
                total_tokens = $total_tokens,
                doc_ids = $doc_ids,
                status = 'locked'
            RETURN NONE;
        ";
        db.query(batch_sql)
            .bind(("batch_id", batch_id.clone()))
            .bind(("total_tokens", approx_tokens))
            .bind(("doc_ids", manifest_ids))
            .await?
            .check()?;

        let firewall = CitationFirewall::new(db, "subq-savant-1.4");
        firewall_report = firewall
            .verify_and_commit(
                &dossier,
                bundle.pass1.clone(),
                bundle.pass2.clone(),
                bundle.pass3.clone(),
            )
            .await?;
    }

    let demo_bundle = DemoBundle {
        batch_id,
        doc_count: doc_summaries.len(),
        approx_tokens,
        doc_sources: doc_summaries,
        telemetry: bundle.telemetry.clone(),
        firewall_report: firewall_report.clone(),
        pass1: validated.accepted_pass1,
        pass2: validated.accepted_pass2,
        pass3: validated.accepted_pass3,
    };

    if let Some(out_path) = cfg.output_json {
        let json_str = serde_json::to_string_pretty(&demo_bundle)?;
        fs::write(&out_path, json_str)?;
        println!("Wrote DemoBundle to {}", out_path.display());
    }

    println!(
        "Firewall report:\n{}",
        serde_json::to_string_pretty(&firewall_report)?
    );
    println!(
        "Telemetry:\n{}",
        serde_json::to_string_pretty(&bundle.telemetry)?
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("lacuna_engine=info")),
        )
        .init();
    let cli = Cli::parse();

    match cli.command {
        Commands::SmokeTest => {
            let api_key = load_api_key()?;
            let savant = SavantClient::new(api_key)?;
            let (reply, telemetry) = savant.smoke_test().await?;
            println!("Reply: {}", reply.trim());
            println!("Telemetry: {}", serde_json::to_string_pretty(&telemetry)?);
        }

        Commands::DossierTest {
            dir,
            max_tokens,
            log_file,
        } => {
            let api_key = load_api_key()?;
            let mut entries: Vec<PathBuf> = fs::read_dir(&dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.is_file()
                        && matches!(
                            p.extension().and_then(|s| s.to_str()),
                            Some("md" | "txt")
                        )
                })
                .collect();
            entries.sort();

            let max_chars = max_tokens * 4;
            let mut prefix = String::new();
            let mut valid_doc_ids = HashSet::new();
            let mut doc_bodies = HashMap::new();
            let mut total_chars = 0usize;

            for (idx, path) in entries.into_iter().enumerate() {
                let raw = match fs::read_to_string(&path) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                if total_chars >= max_chars {
                    break;
                }
                let remaining = max_chars.saturating_sub(total_chars);
                let slice: String = raw.chars().take(remaining).collect();
                let fname = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown");
                let doc_id = format!("doc:local_{:04}", idx + 1);
                valid_doc_ids.insert(doc_id.clone());
                doc_bodies.insert(doc_id.clone(), slice.trim().to_string());

                let block = format!(
                    "=== DOC_ID: {} | SOURCE: {} | DATE: 2026-12-12T00:00:00Z ===\n{}\n\n",
                    doc_id,
                    fname,
                    slice.trim()
                );
                total_chars += block.len();
                prefix.push_str(&block);
            }

            let batch_id = format!("bench_{}", Uuid::now_v7().simple());
            let approx_tokens = (total_chars / 4) as i64;
            println!(
                "Locked local dossier {} ({} docs, ~{} tokens)",
                batch_id,
                valid_doc_ids.len(),
                approx_tokens
            );

            let dossier = LockedDossier {
                batch_id,
                total_tokens: approx_tokens,
                serialized_prefix: prefix,
                valid_doc_ids,
                doc_bodies,
                doc_dates: HashMap::new(),
            };

            let savant = SavantClient::new(api_key)?.with_max_tokens(24_576);
            let bundle = savant
                .run_three_pass_synthesis(
                    &dossier,
                    "- European Commission (org)\n- European Union (org)",
                )
                .await?;

            append_telemetry(&log_file, &bundle.telemetry)?;
            println!(
                "Summary: {} entities, {} mentions, {} frames, {} omissions",
                bundle.pass1.entities.len(),
                bundle.pass1.mentions.len(),
                bundle.pass2.frames.len(),
                bundle.pass3.omissions.len()
            );
            println!(
                "Telemetry:\n{}",
                serde_json::to_string_pretty(&bundle.telemetry)?
            );
        }

        Commands::CorpusRun {
            input,
            max_tokens,
            dry_run_tokens,
            output_json,
            log_file,
            surreal_url,
            ns,
            db: db_name,
            surreal_user,
            surreal_pass,
            glossary,
            enforce_chronology,
            allow_anachronistic,
        } => {
            let p1 = format!(
                "TASK: PASS 1 — GLOBAL ENTITY & COREFERENCE RESOLUTION.\n\
                 Existing canonical glossary (reuse these exact names where applicable):\n{}\n\n\
                 Identify the top 20 most significant persons, organizations, institutions, and legislative/treaty instruments across the dossier and up to 45 high-confidence mentions. \
                 Merge variant surface forms and aliases under one canonical_name. \
                 Emit mentions using ONLY exact DOC_ID strings from the dossier headers. Reason briefly and emit compact JSON.",
                glossary
            );
            let p2 = "TASK: PASS 2 — SYNCHRONIZED FRAMING & LEXICON PROPAGATION.\n\
                 Scan the full chronological dossier for coordinated talking points, unusual shared metaphors, \
                 shared dispatch narratives, or abrupt terminology shifts appearing across distinct outlets/dates within narrow time windows. \
                 Identify up to 8 high-signal narrative frames. Record the earliest RFC3339 timestamp (first_seen_at) where each frame appears and list \
                 all propagating_doc_ids using ONLY exact DOC_ID strings from the dossier headers. Reason briefly and emit compact JSON.".to_string();
            let p3 = "TASK: PASS 3 — STRUCTURAL OMISSION & CONTRADICTION MATRIX.\n\
                 Compare primary records, official decrees, or detailed reports against competing outlet/chronicle accounts \
                 in the dossier. Flag up to 8 material facts, caveats, or factual contradictions present in one source (primary_source_doc_id) that a specific \
                 later or competing account (outlet_doc_id) omits or contradicts. Include a verbatim primary_quote and cite ONLY \
                 exact DOC_ID strings from the dossier headers. Reason briefly and emit compact JSON.".to_string();

            execute_corpus_pipeline(CorpusPipelineConfig {
                input,
                max_tokens,
                dry_run_tokens,
                output_json,
                log_file,
                surreal_url,
                ns,
                db_name,
                surreal_user,
                surreal_pass,
                enforce_chronology: enforce_chronology && !allow_anachronistic,
                prompts: (p1, p2, p3),
            })
            .await?;
        }

        Commands::Showcase {
            list,
            engine,
            input,
            max_tokens,
            dry_run_tokens,
            output_json,
            log_file,
            surreal_url,
            ns,
            db: db_override,
            surreal_user,
            surreal_pass,
            allow_anachronistic,
        } => {
            if list || engine.is_none() {
                println!("Available Showcase Engines (built on lacuna-engine Core Engine):");
                for sc in all_showcases() {
                    println!(
                        "  - {:20} | {} [default input: {}, bundle: {}]",
                        sc.id, sc.name, sc.default_input, sc.default_bundle
                    );
                    println!("    {}", sc.tagline);
                }
                return Ok(());
            }
            let spec = get_showcase(engine.expect("checked is_some"));
            println!("Running Showcase Engine: {} ({})", spec.name, spec.id);
            execute_corpus_pipeline(CorpusPipelineConfig {
                input: input.unwrap_or_else(|| PathBuf::from(spec.default_input)),
                max_tokens,
                dry_run_tokens,
                output_json: Some(output_json.unwrap_or_else(|| PathBuf::from(spec.default_bundle))),
                log_file,
                surreal_url,
                ns,
                db_name: db_override.unwrap_or_else(|| spec.default_db.to_string()),
                surreal_user,
                surreal_pass,
                enforce_chronology: spec.enforce_chronology && !allow_anachronistic,
                prompts: (
                    spec.pass1_prompt.to_string(),
                    spec.pass2_prompt.to_string(),
                    spec.pass3_prompt.to_string(),
                ),
            })
            .await?;
        }

        Commands::Synthesize {
            surreal_url,
            ns,
            db: db_name,
            max_tokens,
            lookback_days,
        } => {
            let api_key = load_api_key()?;
            let config = Config::new()
                .websocket(WebsocketConfig::new().max_message_size(Some(128 * 1024 * 1024)))?;
            let ws_url = surreal_url
                .or_else(|| std::env::var("SURREAL_WS_URL").ok())
                .unwrap_or_else(|| "ws://127.0.0.1:8000".to_string());
            let db = any::connect((ws_url, config)).await?;
            db.use_ns(&ns).use_db(&db_name).await?;

            let batcher = SmartBatcher::new(db.clone(), max_tokens, 1500, 100);
            let seed_embedding: Vec<f32> = vec![0.0; 768];
            let dossier = batcher
                .build_and_lock_dossier(seed_embedding, lookback_days)
                .await?;

            let savant = SavantClient::new(api_key)?.with_max_tokens(24_576);
            let bundle = savant
                .run_three_pass_synthesis(&dossier, "- European Commission (org)\n- NATO (org)")
                .await?;

            let firewall = CitationFirewall::new(db, "subq-savant-1.4");
            let report = firewall
                .verify_and_commit(&dossier, bundle.pass1, bundle.pass2, bundle.pass3)
                .await?;

            println!(
                "Firewall commit report:\n{}",
                serde_json::to_string_pretty(&report)?
            );
            println!(
                "Pass telemetry:\n{}",
                serde_json::to_string_pretty(&bundle.telemetry)?
            );
        }
    }

    Ok(())
}
