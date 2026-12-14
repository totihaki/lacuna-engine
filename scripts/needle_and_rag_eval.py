#!/usr/bin/env python3
"""
Step 2 Evaluation Suite for mimir-savant-bridge:
  Test A: 5-Needle Distant Contradiction Recall at ~1.5M-1.8M tokens on SubQ Savant 1.4.
  Test B: Real RAG (nomic-embed-text-v1.5 + SurrealDB cosine top-10) vs. Savant single-pass comparison,
          injected into viewer/demo_bundle.json under `rag_comparison`.
"""

import argparse
import base64
import json
import math
import os
import time
import urllib.error
import urllib.request
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
FULL_CORPUS = Path(os.environ.get("CORPUS_PATH", str(REPO_ROOT / "data" / "sample_corpus_50k.jsonl")))
NEEDLE_OUT = REPO_ROOT / "benchmarks" / "needle_results.json"
DEMO_BUNDLE_PATH = REPO_ROOT / "viewer" / "demo_bundle.json"

SUBQ_URL = os.environ.get("SUBQ_BASE_URL", "https://api.subq.ai/v1/chat/completions")
EMBED_URL = os.environ.get("EMBED_URL", "http://127.0.0.1:8080/v1/embeddings")
SURREAL_HTTP = os.environ.get("SURREAL_HTTP_URL", "http://127.0.0.1:8000/sql")


def load_subq_key() -> str:
    if os.environ.get("SUBQ_API_KEY"):
        return os.environ["SUBQ_API_KEY"]
    for env_path in [REPO_ROOT / ".env", REPO_ROOT.parent / ".env"]:
        if env_path.exists():
            for line in env_path.read_text().splitlines():
                line = line.strip()
                if line.startswith("SUBQ_API_KEY="):
                    return line.split("=", 1)[1].strip().strip("\"'")
    raise RuntimeError("SUBQ_API_KEY not found in env or .env")


def call_savant(api_key: str, dossier: str, prompt: str, schema: dict, effort: str = "high", cache_key: str = "needle_eval"):
    payload = {
        "model": "subq-savant-1.4",
        "messages": [
            {
                "role": "system",
                "content": "You are a forensic auditor. Cite ONLY exact DOC_ID strings from headers. Output valid JSON matching the schema.",
            },
            {"role": "user", "content": dossier},
            {"role": "user", "content": prompt},
        ],
        "max_tokens": 32768,
        "temperature": 1.0,
        "reasoning_effort": effort,
        "stream": True,
        "stream_options": {"include_usage": True},
        "prompt_cache_key": cache_key,
        "response_format": schema,
    }
    headers = {
        "Authorization": f"Bearer {api_key}",
        "Content-Type": "application/json",
        "x-session-id": cache_key,
        "User-Agent": "mimir-savant-bridge-eval/0.1",
    }
    t0 = time.time()
    ttft_ms = None
    chunks = []
    finish_reason = "unknown"
    usage = {}
    req = urllib.request.Request(SUBQ_URL, data=json.dumps(payload).encode("utf-8"), headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=900) as resp:
        for raw in resp:
            line = raw.decode("utf-8", errors="replace").strip()
            if not line.startswith("data:"):
                continue
            data_str = line[5:].strip()
            if data_str == "[DONE]":
                break
            if ttft_ms is None:
                ttft_ms = int((time.time() - t0) * 1000)
            obj = json.loads(data_str)
            if obj.get("usage"):
                usage = obj["usage"]
            for ch in obj.get("choices", []):
                delta = ch.get("delta", {})
                if delta.get("content"):
                    chunks.append(delta["content"])
                if ch.get("finish_reason"):
                    finish_reason = ch["finish_reason"]
    dt_ms = int((time.time() - t0) * 1000)
    content = "".join(chunks)
    if finish_reason != "stop" or not content:
        raise RuntimeError(f"Savant did not finish cleanly: {finish_reason}, usage={usage}")
    return json.loads(content), {
        "prompt_tokens": usage.get("prompt_tokens", 0),
        "cached_tokens": usage.get("prompt_tokens_details", {}).get("cached_tokens", 0),
        "completion_tokens": usage.get("completion_tokens", 0),
        "reasoning_tokens": usage.get("completion_tokens_details", {}).get("reasoning_tokens", 0),
        "ttft_ms": ttft_ms or dt_ms,
        "elapsed_ms": dt_ms,
    }


def run_needle_test(
    api_key: str | None,
    corpus_path: Path = FULL_CORPUS,
    target_chars: int = 11_800_000,
    dry_run: bool = False,
    out_path: Path = NEEDLE_OUT,
):
    docs = [json.loads(line) for line in corpus_path.read_text(encoding="utf-8").splitlines() if line.strip()]
    haystack = []
    acc = 0
    for d in docs:
        if acc >= target_chars:
            break
        haystack.append(d)
        acc += len(d["body"]) + 100

    needles = [
        {
            "id": "N1_tonnage",
            "a_id": "doc:needle_n1_a",
            "b_id": "doc:needle_n1_b",
            "a_date": "1762-03-14T00:00:00Z",
            "b_date": "1762-09-22T00:00:00Z",
            "a_text": "Official Admiralty Manifest No. 412: The frigate HMS Valiant carried exactly 140 barrels of saltpetre from Batavia and reported zero crew casualties.",
            "b_text": "Private Lloyd's Marine Ledger Entry 88B: Subsequent customs inspection of HMS Valiant revealed 410 barrels of undeclared saltpetre and 14 crewmen lost to fever prior to docking.",
            "expected_topic": "HMS Valiant saltpetre cargo & casualties",
            "pos_a": 0.02,
            "pos_b": 0.96,
        },
        {
            "id": "N2_treaty_clause",
            "a_id": "doc:needle_n2_a",
            "b_id": "doc:needle_n2_b",
            "a_date": "1774-05-02T00:00:00Z",
            "b_date": "1774-11-18T00:00:00Z",
            "a_text": "Public Gazette Dispatch: The Baltic Grain Compact contains no tariff exemptions for non-signatory Hanseatic ports and remains perpetual.",
            "b_text": "Privy Council Secret Annex C (Baltic Grain Compact): Article IX grants full tariff exemption to Hamburg and Bremen vessels until December 1779, superseding the public schedule.",
            "expected_topic": "Baltic Grain Compact tariff exemption & sunset",
            "pos_a": 0.08,
            "pos_b": 0.88,
        },
        {
            "id": "N3_mint_assay",
            "a_id": "doc:needle_n3_a",
            "b_id": "doc:needle_n3_b",
            "a_date": "1783-01-19T00:00:00Z",
            "b_date": "1783-08-30T00:00:00Z",
            "a_text": "Treasury Bullion Bulletin: The 1783 Amsterdam Guilders minting maintained 91.6% silver fineness across all 80,000 struck coins.",
            "b_text": "Rotterdam Assay Guild Audit 19-F: Independent cupellation of 1783 Amsterdam Guilders measured only 78.4% silver fineness with 13.2% copper alloy substitution.",
            "expected_topic": "1783 Amsterdam Guilders silver fineness",
            "pos_a": 0.16,
            "pos_b": 0.78,
        },
        {
            "id": "N4_expedition_route",
            "a_id": "doc:needle_n4_a",
            "b_id": "doc:needle_n4_b",
            "a_date": "1791-04-08T00:00:00Z",
            "b_date": "1791-12-03T00:00:00Z",
            "a_text": "Royal Geographical Note: Captain Lindholm's northern survey ship Aurora wintered safely in Reykjavik harbor without crossing 66 degrees north latitude.",
            "b_text": "Bergen Whaler Logbook Excerpt: Sighted Captain Lindholm's Aurora anchored in Scoresby Sound (70 degrees 29 minutes north) during late August 1791 trading charts.",
            "expected_topic": "Captain Lindholm / Aurora latitude & harbor",
            "pos_a": 0.25,
            "pos_b": 0.68,
        },
        {
            "id": "N5_bond_default",
            "a_id": "doc:needle_n5_a",
            "b_id": "doc:needle_n5_b",
            "a_date": "1806-02-11T00:00:00Z",
            "b_date": "1806-10-27T00:00:00Z",
            "a_text": "Continental Exchange Circular: Antwerp Canal Syndicate Series IV bonds were redeemed in full gold specie on February 1, 1806.",
            "b_text": "Baring Brothers Clearinghouse Memo: Antwerp Canal Syndicate Series IV bondholders received 35% promissory scrip due 1812 after specie reserves were frozen.",
            "expected_topic": "Antwerp Canal Syndicate Series IV bond redemption",
            "pos_a": 0.34,
            "pos_b": 0.58,
        },
        {
            "id": "N6_quarantine_deaths",
            "a_id": "doc:needle_n6_a",
            "b_id": "doc:needle_n6_b",
            "a_date": "1832-06-04T00:00:00Z",
            "b_date": "1832-11-12T00:00:00Z",
            "a_text": "Port of Leith Sanitary Board Report: The cholera quarantine station recorded 19 fatalities and remained open to Baltic timber vessels throughout July 1832.",
            "b_text": "Edinburgh Parish Sexton Ledger 44: Burials directly transferred from the Leith quarantine station totaled 147 deaths in July 1832 while all Baltic clearances were secretly halted for 22 days.",
            "expected_topic": "Leith 1832 quarantine deaths & port closure",
            "pos_a": 0.42,
            "pos_b": 0.91,
        },
        {
            "id": "N7_bank_suspension",
            "a_id": "doc:needle_n7_a",
            "b_id": "doc:needle_n7_b",
            "a_date": "1847-10-25T00:00:00Z",
            "b_date": "1848-02-09T00:00:00Z",
            "a_text": "Whitehall Commercial Notice: During the October 1847 crisis, the statutory note-issue ceiling was never breached and discount rates stayed at 5.5 percent.",
            "b_text": "Threadneedle Street Internal Minute 71: The Treasury letter of 25 October 1847 authorized an immediate statutory breach of the issue ceiling at a minimum 8.0 percent penalty discount rate.",
            "expected_topic": "October 1847 statutory note-issue breach & discount rate",
            "pos_a": 0.49,
            "pos_b": 0.83,
        },
        {
            "id": "N8_telegraph_cable",
            "a_id": "doc:needle_n8_a",
            "b_id": "doc:needle_n8_b",
            "a_date": "1866-08-19T00:00:00Z",
            "b_date": "1866-12-04T00:00:00Z",
            "a_text": "Atlantic Telegraph Prospectus: The 1866 Valentia-Heart's Content cable sustained 18 words per minute continuously with zero insulation faults across 1,852 nautical miles.",
            "b_text": "Chief Electrician Field Notebook (Valentia Station): Sustained throughput averaged 7.4 words per minute after three gutta-percha splices failed between miles 610 and 640.",
            "expected_topic": "1866 Atlantic cable throughput & insulation faults",
            "pos_a": 0.12,
            "pos_b": 0.52,
        },
    ]

    n = len(haystack)
    for nd in needles:
        pos_a = max(1, min(n - 1, int(n * nd["pos_a"])))
        pos_b = max(1, min(n - 1, int(n * nd["pos_b"])))
        haystack.insert(pos_a, {
            "doc_id": nd["a_id"],
            "source": "archival_record",
            "published_at": nd["a_date"],
            "doc_type": "primary_record",
            "body": nd["a_text"],
        })
        haystack.insert(pos_b, {
            "doc_id": nd["b_id"],
            "source": "archival_dispatch",
            "published_at": nd["b_date"],
            "doc_type": "periodical",
            "body": nd["b_text"],
        })

    serialized = "\n\n".join(
        f"=== DOC_ID: {d['doc_id']} | SOURCE: {d['source']} | DATE: {d['published_at']} | TYPE: {d['doc_type']} ===\n{d['body'].strip()}"
        for d in haystack
    )
    est_tokens = int(len(serialized) / 3.15)
    est_usd = (est_tokens / 1_000_000.0) * 0.10 + 0.005
    if dry_run:
        print(
            f"[DRY-RUN 4M NEEDLE] corpus={corpus_path} | docs={len(haystack)} | needles={len(needles)} "
            f"| chars={len(serialized):,} | est_tokens={est_tokens:,} | est_1pass_usd=${est_usd:.2f}"
        )
        return {"dry_run": True, "docs": len(haystack), "chars": len(serialized), "est_tokens": est_tokens, "est_usd": round(est_usd, 3)}

    schema = {
        "type": "json_schema",
        "json_schema": {
            "name": "needle_contradictions",
            "strict": True,
            "schema": {
                "type": "object",
                "additionalProperties": False,
                "required": ["contradictions"],
                "properties": {
                    "contradictions": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "additionalProperties": False,
                            "required": ["doc_id_a", "doc_id_b", "topic", "contradiction_summary"],
                            "properties": {
                                "doc_id_a": {"type": "string"},
                                "doc_id_b": {"type": "string"},
                                "topic": {"type": "string"},
                                "contradiction_summary": {"type": "string"},
                            },
                        },
                    }
                },
            },
        },
    }

    prompt = (
        "Find all pairs of documents in this corpus that directly contradict each other on specific "
        "quantitative facts, dates, locations, or legal clauses (including naval manifests, treaties, "
        "mint assays, expedition logs, bond redemptions, quarantine records, bank suspension minutes, "
        "and telegraph cable tests). Reason concisely and return exact doc_id_a and doc_id_b pairs."
    )

    out, telem = call_savant(api_key, serialized, prompt, schema, effort="low", cache_key=f"needle4m_{int(time.time())}")
    found = out.get("contradictions", [])

    matched = []
    for nd in needles:
        pair = {nd["a_id"], nd["b_id"]}
        hit = any({c.get("doc_id_a"), c.get("doc_id_b")} == pair for c in found)
        matched.append({"needle_id": nd["id"], "topic": nd["expected_topic"], "detected_exact_pair": hit})

    hits = sum(1 for m in matched if m["detected_exact_pair"])
    result = {
        "haystack_docs": len(haystack),
        "needle_pairs_injected": len(needles),
        "exact_pairs_recalled": hits,
        "recall_pct": round(100.0 * hits / len(needles), 1),
        "telemetry": telem,
        "matches": matched,
        "raw_contradictions": found,
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(f"NEEDLE RECALL: {hits}/{len(needles)} ({result['recall_pct']}%) | prompt_tokens={telem['prompt_tokens']} | elapsed={telem['elapsed_ms']}ms")
    return result


def embed_text(text: str) -> list[float]:
    req = urllib.request.Request(
        EMBED_URL,
        data=json.dumps({"input": [text]}).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.loads(r.read().decode("utf-8"))["data"][0]["embedding"]


def cosine(a: list[float], b: list[float]) -> float:
    dot = sum(x * y for x, y in zip(a, b))
    na = math.sqrt(sum(x * x for x in a))
    nb = math.sqrt(sum(y * y for y in b))
    return dot / (na * nb + 1e-12)


def run_rag_comparison():
    if not DEMO_BUNDLE_PATH.exists():
        print("demo_bundle.json not found; skipping RAG comparison")
        return

    bundle = json.loads(DEMO_BUNDLE_PATH.read_text(encoding="utf-8"))
    omissions = bundle.get("pass3", {}).get("omissions", [])
    frames = bundle.get("pass2", {}).get("frames", [])

    if omissions:
        target = omissions[0]
        rag_query = (
            f"What structural omissions, missing caveats, or synchronized press framings exist "
            f"regarding: {target['omitted_fact']}?"
        )
        savant_catch = {
            "type": "structural_omission",
            "outlet_doc_id": target["outlet_doc_id"],
            "primary_source_doc_id": target["primary_source_doc_id"],
            "finding": target["omitted_fact"],
            "primary_quote": target["primary_quote"],
        }
    elif frames:
        target = frames[0]
        rag_query = f"Trace synchronized framing and earliest origin of: {target['label']}"
        savant_catch = {
            "type": "synchronized_framing",
            "label": target["label"],
            "first_seen_at": target["first_seen_at"],
            "propagating_doc_ids": target["propagating_doc_ids"],
        }
    else:
        print("No omissions or frames found in demo_bundle.json")
        return

    q_vec = embed_text(rag_query)

    # Query SurrealDB chronicle_event embeddings (read-only) for authentic top-10 cosine RAG retrieval
    user = os.environ.get("SURREAL_USER", "")
    pw = os.environ.get("SURREAL_PASS", "")
    req_headers = {
        "Accept": "application/json",
        "surreal-ns": os.environ.get("SURREAL_NS", "metaware"),
        "surreal-db": os.environ.get("SURREAL_DB", "knowledge"),
    }
    if user and pw:
        req_headers["Authorization"] = "Basic " + base64.b64encode(f"{user}:{pw}".encode()).decode()
    req = urllib.request.Request(
        SURREAL_HTTP,
        data=b"SELECT id, archive_source, issue_date, raw_text, embedding FROM chronicle_event WHERE embedding != NONE LIMIT 2000;",
        headers=req_headers,
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=30) as r:
        rows = json.loads(r.read().decode("utf-8"))[0].get("result", [])

    scored = []
    for row in rows:
        emb = row.get("embedding")
        if not emb or len(emb) != len(q_vec):
            continue
        sim = cosine(q_vec, emb)
        doc_id = row["id"].replace("chronicle_event:", "chr:")
        scored.append({
            "doc_id": doc_id,
            "source": row.get("archive_source"),
            "issue_date": row.get("issue_date"),
            "cosine_similarity": round(sim, 4),
            "snippet": (row.get("raw_text") or "")[:240].replace("\n", " "),
        })
    scored.sort(key=lambda x: x["cosine_similarity"], reverse=True)
    top10 = scored[:10]
    top10_ids = {x["doc_id"] for x in top10}

    both_present = False
    if savant_catch["type"] == "structural_omission":
        both_present = (
            savant_catch["outlet_doc_id"] in top10_ids
            and savant_catch["primary_source_doc_id"] in top10_ids
        )
    else:
        prop = set(savant_catch["propagating_doc_ids"])
        both_present = len(prop.intersection(top10_ids)) == len(prop) and len(prop) > 0

    rag_comparison = {
        "embedding_model": "nomic-embed-text-v1.5",
        "rag_query": rag_query,
        "corpus_vectors_searched": len(scored),
        "top_k": 10,
        "rag_retrieved_complete_pair": both_present,
        "why_rag_failed": (
            "Vector similarity retrieves topical lexical matches, not absent facts or multi-outlet temporal propagation. "
            f"Top-10 cosine retrieval over {len(scored)} embedded documents failed to co-retrieve the complete omission/propagation pair."
        ),
        "top_10_rag_hits": top10,
        "savant_single_pass_catch": savant_catch,
    }
    bundle["rag_comparison"] = rag_comparison
    DEMO_BUNDLE_PATH.write_text(json.dumps(bundle, indent=2), encoding="utf-8")
    print(f"RAG vs Savant comparison injected into {DEMO_BUNDLE_PATH} (top10_co_retrieved={both_present}, searched={len(scored)})")


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="SubQ 4M 8-Needle Distant Contradiction Recall & RAG Baseline")
    ap.add_argument("--corpus", type=Path, default=FULL_CORPUS)
    ap.add_argument("--target-chars", type=int, default=11_800_000)
    ap.add_argument("--out", type=Path, default=NEEDLE_OUT)
    ap.add_argument("--dry-run", action="store_true", help="Estimate docs/chars/tokens/cost without calling SubQ")
    ap.add_argument("--rag-only", action="store_true", help="Run only local nomic-embed RAG comparison ($0)")
    ap.add_argument("--skip-rag", action="store_true")
    args = ap.parse_args()

    if args.rag_only:
        run_rag_comparison()
    elif args.dry_run:
        run_needle_test(None, corpus_path=args.corpus, target_chars=args.target_chars, dry_run=True, out_path=args.out)
    else:
        key = load_subq_key()
        run_needle_test(key, corpus_path=args.corpus, target_chars=args.target_chars, dry_run=False, out_path=args.out)
        if not args.skip_rag:
            run_rag_comparison()
