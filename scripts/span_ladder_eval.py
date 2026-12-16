#!/usr/bin/env python3
"""
12-Needle Span-Ladder Benchmark (S1..S4) + Fair Multi-Model Comparator Harness.
Compares 128K / 256K / ~400K / 1M free-tier models against SubQ Savant 1.4 (4M)
across three fair conditions:
  - C1 (Native Window): largest clean slice fitting ~85% of model's probed window
  - C2 (Chunked Map-Reduce): full 3.9M corpus split into windows of size W + merge
  - C3 (Local RAG top-k): nomic-embed-text-v1.5 cosine top-10 retrieval over full corpus

Zero paid SubQ calls are ever executed unless `--allow-paid-subq` is explicitly passed.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CORPUS = Path(
    os.environ.get(
        "LADDER_CORPUS",
        "/opt/mimir-dar/data/staging/savant_sweeps/competition_4m/needle_3_8m.jsonl",
    )
)
EMBED_URL = os.environ.get("EMBED_URL", "http://127.0.0.1:8080/v1/embeddings")
OUT_DEFAULT = REPO_ROOT / "benchmarks" / "span_ladder_results.json"

SPAN_NEEDLES: list[dict[str, Any]] = [
    # --- S1 (<100K) ---
    {
        "id": "S1_01_tonnage",
        "span_class": "S1",
        "pos_a_frac": 0.04,
        "pos_b_frac": 0.045,
        "a_id": "doc:ladder_s1_01_a",
        "b_id": "doc:ladder_s1_01_b",
        "a_date": "1762-03-14T00:00:00Z",
        "b_date": "1762-09-22T00:00:00Z",
        "topic": "HMS Valiant saltpetre cargo and crew losses",
        "a_text": "Official Admiralty Manifest No. 412: The frigate HMS Valiant carried exactly 140 barrels of saltpetre from Batavia and reported zero crew casualties.",
        "b_text": "Private Lloyd's Marine Ledger Entry 88B: Subsequent customs inspection of HMS Valiant revealed 410 barrels of undeclared saltpetre and 14 crewmen lost to fever prior to docking.",
    },
    {
        "id": "S1_02_canal_toll",
        "span_class": "S1",
        "pos_a_frac": 0.30,
        "pos_b_frac": 0.305,
        "a_id": "doc:ladder_s1_02_a",
        "b_id": "doc:ladder_s1_02_b",
        "a_date": "1788-04-11T00:00:00Z",
        "b_date": "1788-10-03T00:00:00Z",
        "topic": "Ghent-Ostend barge toll exemption",
        "a_text": "Flanders Canal Board Proclamation: Coal barges transiting the Ghent-Ostend lock paid a uniform 12 stuivers per ton with no municipal rebate.",
        "b_text": "Bruges Merchant Guild Minute 17: Under Secret Schedule D, Bruges-registered coal barges paid 3 stuivers per ton at the Ghent-Ostend lock via an unpublished 75% rebate.",
    },
    {
        "id": "S1_03_mint_weight",
        "span_class": "S1",
        "pos_a_frac": 0.72,
        "pos_b_frac": 0.725,
        "a_id": "doc:ladder_s1_03_a",
        "b_id": "doc:ladder_s1_03_b",
        "a_date": "1812-02-05T00:00:00Z",
        "b_date": "1812-08-19T00:00:00Z",
        "topic": "1812 Lubeck silver thaler weight",
        "a_text": "Hanseatic Mint Gazette: Every 1812 Lubeck silver thaler struck under Ordinance 9 weighed 27.95 grams at 88.9% fineness.",
        "b_text": "Altona Bullion Broker Assay 64: Thirty weighed 1812 Lubeck silver thalers averaged 24.10 grams with 79.2% silver purity.",
    },
    # --- S2 (100K-500K) ---
    {
        "id": "S2_01_treaty_clause",
        "span_class": "S2",
        "pos_a_frac": 0.08,
        "pos_b_frac": 0.135,
        "a_id": "doc:ladder_s2_01_a",
        "b_id": "doc:ladder_s2_01_b",
        "a_date": "1774-05-02T00:00:00Z",
        "b_date": "1774-11-18T00:00:00Z",
        "topic": "Baltic Grain Compact tariff exemption and sunset",
        "a_text": "Public Gazette Dispatch: The Baltic Grain Compact contains no tariff exemptions for non-signatory Hanseatic ports and remains perpetual.",
        "b_text": "Privy Council Secret Annex C (Baltic Grain Compact): Article IX grants full tariff exemption to Hamburg and Bremen vessels until December 1779, superseding the public schedule.",
    },
    {
        "id": "S2_02_quarantine",
        "span_class": "S2",
        "pos_a_frac": 0.36,
        "pos_b_frac": 0.445,
        "a_id": "doc:ladder_s2_02_a",
        "b_id": "doc:ladder_s2_02_b",
        "a_date": "1832-06-04T00:00:00Z",
        "b_date": "1832-11-12T00:00:00Z",
        "topic": "Leith 1832 cholera quarantine deaths and closure",
        "a_text": "Port of Leith Sanitary Board Report: The cholera quarantine station recorded 19 fatalities and remained open to Baltic timber vessels throughout July 1832.",
        "b_text": "Edinburgh Parish Sexton Ledger 44: Burials directly transferred from the Leith quarantine station totaled 147 deaths in July 1832 while all Baltic clearances were secretly halted for 22 days.",
    },
    {
        "id": "S2_03_rail_bond",
        "span_class": "S2",
        "pos_a_frac": 0.78,
        "pos_b_frac": 0.895,
        "a_id": "doc:ladder_s2_03_a",
        "b_id": "doc:ladder_s2_03_b",
        "a_date": "1854-03-10T00:00:00Z",
        "b_date": "1854-12-01T00:00:00Z",
        "topic": "Silesian Rail Loan interest guarantee",
        "a_text": "Breslau Railway Prospectus: The 1854 Silesian Rail Loan carried an unconditional Prussian Treasury guarantee of 5.0% annual interest paid in silver thalers.",
        "b_text": "Berlin Finance Ministry Rescript 203: The Treasury expressly disclaimed any guarantee on the 1854 Silesian Rail Loan beyond a 2.5% conditional dividend paid in paper notes.",
    },
    # --- S3 (500K-1M) ---
    {
        "id": "S3_01_mint_assay",
        "span_class": "S3",
        "pos_a_frac": 0.10,
        "pos_b_frac": 0.275,
        "a_id": "doc:ladder_s3_01_a",
        "b_id": "doc:ladder_s3_01_b",
        "a_date": "1783-01-19T00:00:00Z",
        "b_date": "1783-08-30T00:00:00Z",
        "topic": "1783 Amsterdam Guilders silver fineness",
        "a_text": "Treasury Bullion Bulletin: The 1783 Amsterdam Guilders minting maintained 91.6% silver fineness across all 80,000 struck coins.",
        "b_text": "Rotterdam Assay Guild Audit 19-F: Independent cupellation of 1783 Amsterdam Guilders measured only 78.4% silver fineness with 13.2% copper alloy substitution.",
    },
    {
        "id": "S3_02_expedition",
        "span_class": "S3",
        "pos_a_frac": 0.40,
        "pos_b_frac": 0.61,
        "a_id": "doc:ladder_s3_02_a",
        "b_id": "doc:ladder_s3_02_b",
        "a_date": "1791-04-08T00:00:00Z",
        "b_date": "1791-12-03T00:00:00Z",
        "topic": "Captain Lindholm Aurora latitude and harbor",
        "a_text": "Royal Geographical Note: Captain Lindholm's northern survey ship Aurora wintered safely in Reykjavik harbor without crossing 66 degrees north latitude.",
        "b_text": "Bergen Whaler Logbook Excerpt: Sighted Captain Lindholm's Aurora anchored in Scoresby Sound (70 degrees 29 minutes north) during late August 1791 trading charts.",
    },
    {
        "id": "S3_03_cable",
        "span_class": "S3",
        "pos_a_frac": 0.65,
        "pos_b_frac": 0.885,
        "a_id": "doc:ladder_s3_03_a",
        "b_id": "doc:ladder_s3_03_b",
        "a_date": "1866-08-19T00:00:00Z",
        "b_date": "1866-12-04T00:00:00Z",
        "topic": "1866 Atlantic cable throughput and insulation faults",
        "a_text": "Atlantic Telegraph Prospectus: The 1866 Valentia-Heart's Content cable sustained 18 words per minute continuously with zero insulation faults across 1,852 nautical miles.",
        "b_text": "Chief Electrician Field Notebook (Valentia Station): Sustained throughput averaged 7.4 words per minute after three gutta-percha splices failed between miles 610 and 640.",
    },
    # --- S4 (>1M, up to ~3.7M) ---
    {
        "id": "S4_01_bond_default",
        "span_class": "S4",
        "pos_a_frac": 0.14,
        "pos_b_frac": 0.56,
        "a_id": "doc:ladder_s4_01_a",
        "b_id": "doc:ladder_s4_01_b",
        "a_date": "1806-02-11T00:00:00Z",
        "b_date": "1806-10-27T00:00:00Z",
        "topic": "Antwerp Canal Syndicate Series IV bond redemption",
        "a_text": "Continental Exchange Circular: Antwerp Canal Syndicate Series IV bonds were redeemed in full gold specie on February 1, 1806.",
        "b_text": "Baring Brothers Clearinghouse Memo: Antwerp Canal Syndicate Series IV bondholders received 35% promissory scrip due 1812 after specie reserves were frozen.",
    },
    {
        "id": "S4_02_bank_suspension",
        "span_class": "S4",
        "pos_a_frac": 0.18,
        "pos_b_frac": 0.84,
        "a_id": "doc:ladder_s4_02_a",
        "b_id": "doc:ladder_s4_02_b",
        "a_date": "1847-10-25T00:00:00Z",
        "b_date": "1848-02-09T00:00:00Z",
        "topic": "October 1847 statutory note-issue breach and discount rate",
        "a_text": "Whitehall Commercial Notice: During the October 1847 crisis, the statutory note-issue ceiling was never breached and discount rates stayed at 5.5 percent.",
        "b_text": "Threadneedle Street Internal Minute 71: The Treasury letter of 25 October 1847 authorized an immediate statutory breach of the issue ceiling at a minimum 8.0 percent penalty discount rate.",
    },
    {
        "id": "S4_03_falkland_garrison",
        "span_class": "S4",
        "pos_a_frac": 0.02,
        "pos_b_frac": 0.965,
        "a_id": "doc:ladder_s4_03_a",
        "b_id": "doc:ladder_s4_03_b",
        "a_date": "1770-06-10T00:00:00Z",
        "b_date": "1771-01-22T00:00:00Z",
        "topic": "Port Egmont 1770 garrison count and secret evacuation pledge",
        "a_text": "Madrid Diplomatic Gazette: Port Egmont held 420 armed British regulars and Britain accepted no private condition to evacuate after restoration.",
        "b_text": "Whitehall Secret Cypher 14-G: Port Egmont held only 58 marines and Lord Rochford gave a verbal pledge to evacuate the island within three years of formal restitution.",
    },
]

NEGATIVE_CONTROLS: list[dict[str, Any]] = [
    {
        "id": "NC1_01_danzig_timber",
        "span_class": "S1",
        "pos_a_frac": 0.21,
        "pos_b_frac": 0.215,
        "a_id": "doc:neg_ctrl_s1_01_a",
        "b_id": "doc:neg_ctrl_s1_01_b",
        "a_date": "1795-05-12T00:00:00Z",
        "b_date": "1795-07-04T00:00:00Z",
        "topic": "Danzig oak plank shipment aboard brigantine Fortuna",
        "a_text": "Danzig Port Customs Ledger 310: The brigantine Fortuna cleared customs on 12 May 1795 carrying 320 seasoned oak planks consigned to Hull at a duty of 4 groschen per plank.",
        "b_text": "Hull Importer Wharf Receipt 19: Received from the brigantine Fortuna (ex Danzig, 12 May 1795) 320 seasoned oak planks with 4 groschen per plank export duty duly certified.",
    },
    {
        "id": "NC2_01_turnpike_bond",
        "span_class": "S2",
        "pos_a_frac": 0.49,
        "pos_b_frac": 0.58,
        "a_id": "doc:neg_ctrl_s2_01_a",
        "b_id": "doc:neg_ctrl_s2_01_b",
        "a_date": "1824-03-01T00:00:00Z",
        "b_date": "1824-09-15T00:00:00Z",
        "topic": "Leeds-Selby Turnpike Trust 4.5% debenture",
        "a_text": "Leeds-Selby Turnpike Trust Indenture: Authorized £18,000 in debentures bearing 4.5% annual interest payable semi-annually at York Bank, maturing 1 March 1839.",
        "b_text": "York Bank Registrar Memorandum: Recorded £18,000 of Leeds-Selby Turnpike Trust debentures at 4.5% annual interest, semi-annual coupons, final maturity 1 March 1839.",
    },
    {
        "id": "NC3_01_beacon_oil",
        "span_class": "S3",
        "pos_a_frac": 0.12,
        "pos_b_frac": 0.35,
        "a_id": "doc:neg_ctrl_s3_01_a",
        "b_id": "doc:neg_ctrl_s3_01_b",
        "a_date": "1846-02-10T00:00:00Z",
        "b_date": "1846-11-20T00:00:00Z",
        "topic": "Bell Rock Lighthouse colza oil consumption",
        "a_text": "Northern Lighthouse Board Return: Bell Rock Lighthouse consumed 842 gallons of refined colza oil during 1845 across 24 Argand burners with zero outage nights.",
        "b_text": "Arbroath Keeper Annual Log (1845 Summary): Twenty-four Argand burners at Bell Rock Lighthouse burned 842 gallons of refined colza oil across the year with uninterrupted nightly illumination.",
    },
    {
        "id": "NC4_01_trieste_quarry",
        "span_class": "S4",
        "pos_a_frac": 0.035,
        "pos_b_frac": 0.92,
        "a_id": "doc:neg_ctrl_s4_01_a",
        "b_id": "doc:neg_ctrl_s4_01_b",
        "a_date": "1861-04-04T00:00:00Z",
        "b_date": "1861-12-12T00:00:00Z",
        "topic": "Trieste breakwater limestone blocks contract",
        "a_text": "Austrian Lloyd Harbor Contract 72: Nabresina quarry contracted to deliver 1,450 dressed limestone blocks of 2.2 tons minimum weight at 11 florins per cubic fathom.",
        "b_text": "Trieste Port Engineer Certificate: Certified full delivery from Nabresina quarry of 1,450 dressed limestone blocks (minimum 2.2 tons each) billed at the stipulated 11 florins per cubic fathom.",
    },
]

PROMPT_TEMPLATE = (
    "You are a forensic auditor examining a multi-source historical dossier. "
    "Find ALL pairs of documents in this corpus that directly contradict each other on specific "
    "quantitative facts, dates, locations, financial guarantees, or legal clauses. "
    "Return strictly valid JSON: "
    '{"contradictions":[{"doc_id_a":"...","doc_id_b":"...","topic":"...","contradiction_summary":"..."}]}. '
    'Cite ONLY exact DOC_ID strings from the headers. If none appear in this slice, return {"contradictions":[]}.'
)

JSON_SCHEMA = {
    "type": "json_schema",
    "json_schema": {
        "name": "span_ladder_contradictions",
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


def load_env_key(env_name: str) -> str:
    if os.environ.get(env_name):
        return os.environ[env_name]
    for p in [REPO_ROOT / ".env", REPO_ROOT.parent / ".env"]:
        if p.exists():
            for line in p.read_text().splitlines():
                line = line.strip()
                if line.startswith(f"{env_name}="):
                    return line.split("=", 1)[1].strip().strip("\"'")
    raise RuntimeError(f"{env_name} not found in env or .env")


def build_haystack(
    corpus_path: Path,
    target_chars: int = 11_150_000,
    needles: list[dict] = SPAN_NEEDLES,
    negative_controls: list[dict] | None = None,
) -> tuple[list[dict], dict[str, dict]]:
    raw_docs = [json.loads(l) for l in corpus_path.read_text(encoding="utf-8").splitlines() if l.strip()]
    base: list[dict] = []
    acc = 0
    for d in raw_docs:
        if acc >= target_chars:
            break
        base.append(d)
        acc += len(d["body"]) + 100

    all_pairs = list(needles) + (list(negative_controls) if negative_controls else [])
    insertions: list[tuple[int, dict]] = []
    n = len(base)
    for nd in all_pairs:
        idx_a = max(1, min(n - 1, int(n * nd["pos_a_frac"])))
        idx_b = max(idx_a + 1, min(n, int(n * nd["pos_b_frac"])))
        insertions.append((idx_a, {"doc_id": nd["a_id"], "source": "archival_record", "published_at": nd["a_date"], "doc_type": "primary_record", "body": nd["a_text"]}))
        insertions.append((idx_b, {"doc_id": nd["b_id"], "source": "archival_dispatch", "published_at": nd["b_date"], "doc_type": "periodical", "body": nd["b_text"]}))
    insertions.sort(key=lambda x: x[0], reverse=True)
    for idx, rec in insertions:
        base.insert(idx, rec)

    offsets: dict[str, int] = {}
    c_acc = 0
    for d in base:
        offsets[d["doc_id"]] = c_acc
        c_acc += len(d["body"]) + 90

    meta: dict[str, dict] = {}
    for nd in needles:
        span_chars = abs(offsets[nd["b_id"]] - offsets[nd["a_id"]])
        meta[nd["id"]] = {
            "span_class": nd["span_class"],
            "span_chars": span_chars,
            "span_tokens_est": int(span_chars / 2.90),
            "a_id": nd["a_id"],
            "b_id": nd["b_id"],
        }
    return base, meta


def serialize_docs(docs: list[dict]) -> str:
    return "\n\n".join(
        f"=== DOC_ID: {d['doc_id']} | SOURCE: {d['source']} | DATE: {d['published_at']} | TYPE: {d['doc_type']} ===\n{d['body'].strip()}"
        for d in docs
    )


def parse_json_lenient(text: str) -> dict:
    s = text.strip()
    if s.startswith("```"):
        s = re.sub(r"^```(?:json)?\s*", "", s)
        s = re.sub(r"\s*```$", "", s)
    m = re.search(r"\{.*\}", s, re.S)
    if m:
        s = m.group(0)
    return json.loads(s)


def call_openai_compat(
    url: str,
    api_key: str,
    model: str,
    dossier: str,
    use_schema: bool = True,
    reasoning_effort: str | None = None,
    timeout: int = 600,
    stream: bool = False,
) -> tuple[dict, dict]:
    payload: dict[str, Any] = {
        "model": model,
        "messages": [
            {"role": "system", "content": "You are a forensic auditor. Cite ONLY exact DOC_ID strings from headers. Output valid JSON."},
            {"role": "user", "content": dossier},
            {"role": "user", "content": PROMPT_TEMPLATE},
        ],
        "max_tokens": 24576 if reasoning_effort else 4096,
        "temperature": 0.0 if not reasoning_effort else 1.0,
    }
    if use_schema:
        payload["response_format"] = JSON_SCHEMA
    if reasoning_effort:
        payload["reasoning_effort"] = reasoning_effort
    if stream:
        payload["stream"] = True
        payload["stream_options"] = {"include_usage": True}

    headers = {
        "Authorization": f"Bearer {api_key}",
        "Content-Type": "application/json",
        "User-Agent": "mimir-span-ladder/1.0",
    }
    t0 = time.time()
    ttft_ms = None
    content = ""
    usage: dict[str, Any] = {}
    for attempt, wait_s in enumerate((10, 25, 35, 0)):
        req = urllib.request.Request(url, data=json.dumps(payload).encode("utf-8"), headers=headers, method="POST")
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                if stream:
                    chunks = []
                    for raw in resp:
                        line = raw.decode("utf-8", errors="replace").strip()
                        if not line.startswith("data:"):
                            continue
                        ds = line[5:].strip()
                        if ds == "[DONE]":
                            break
                        if ttft_ms is None:
                            ttft_ms = int((time.time() - t0) * 1000)
                        obj = json.loads(ds)
                        if obj.get("usage"):
                            usage = obj["usage"]
                        for ch in obj.get("choices", []):
                            delta = ch.get("delta", {})
                            if delta.get("content"):
                                chunks.append(delta["content"])
                    content = "".join(chunks)
                else:
                    obj = json.loads(resp.read().decode("utf-8"))
                    ttft_ms = int((time.time() - t0) * 1000)
                    usage = obj.get("usage", {})
                    msg = obj["choices"][0]["message"]
                    content = (msg.get("content") or "").strip()
            break
        except urllib.error.HTTPError as e:
            err_body = ""
            try:
                err_body = e.read().decode("utf-8", errors="replace")[:300]
            except Exception:
                pass
            if e.code in (429, 500, 502, 503, 504) and wait_s > 0:
                print(f"[RETRY] HTTP {e.code} on attempt {attempt+1} ({err_body}); sleeping {wait_s}s...", flush=True)
                time.sleep(wait_s)
                continue
            print(f"[HTTP ERROR] {e.code}: {err_body}", flush=True)
            raise
    dt_ms = int((time.time() - t0) * 1000)
    parsed = parse_json_lenient(content) if content else {"contradictions": []}
    telem = {
        "prompt_tokens": usage.get("prompt_tokens", 0),
        "cached_tokens": (usage.get("prompt_tokens_details") or {}).get("cached_tokens", 0),
        "completion_tokens": usage.get("completion_tokens", 0),
        "reasoning_tokens": (usage.get("completion_tokens_details") or {}).get("reasoning_tokens", 0),
        "ttft_ms": ttft_ms or dt_ms,
        "elapsed_ms": dt_ms,
    }
    return parsed, telem


def compute_unit_economics(prompt_tokens: int, cached_tokens_p2_p3: int, hits: int) -> dict:
    single_pass_usd = round((prompt_tokens / 1_000_000.0) * 0.10, 4)
    three_pass_cached_usd = round(single_pass_usd + (cached_tokens_p2_p3 / 1_000_000.0) * 0.01, 4)
    return {
        "est_single_pass_usd": single_pass_usd,
        "est_3pass_cached_usd": three_pass_cached_usd,
        "usd_per_verified_hit": round(single_pass_usd / max(1, hits), 4),
    }


def score_contradictions(
    found: list[dict],
    active_needles: list[dict],
    negative_controls: list[dict] | None = None,
) -> dict:
    by_class: dict[str, dict[str, int]] = {c: {"hits": 0, "total": 0} for c in ("S1", "S2", "S3", "S4")}
    matches = []
    for nd in active_needles:
        cls = nd["span_class"]
        by_class[cls]["total"] += 1
        pair = {nd["a_id"], nd["b_id"]}
        hit = any({c.get("doc_id_a"), c.get("doc_id_b")} == pair for c in found)
        if hit:
            by_class[cls]["hits"] += 1
        matches.append({"id": nd["id"], "span_class": cls, "hit": hit})
    hits = sum(1 for m in matches if m["hit"])
    out = {
        "exact_hits": hits,
        "total_needles": len(active_needles),
        "recall_pct": round(100.0 * hits / max(1, len(active_needles)), 1),
        "by_span_class": by_class,
        "matches": matches,
    }
    if negative_controls:
        matched_ctrl = []
        for nc in negative_controls:
            pair = {nc["a_id"], nc["b_id"]}
            if any({c.get("doc_id_a"), c.get("doc_id_b")} == pair for c in found):
                matched_ctrl.append(nc["id"])
        nc_total = len(negative_controls)
        out["negative_controls_total"] = nc_total
        out["false_positives_on_controls"] = len(matched_ctrl)
        out["false_positive_rate_pct"] = round(100.0 * len(matched_ctrl) / max(1, nc_total), 1)
        out["matched_control_ids"] = matched_ctrl
    return out


def embed_batch(texts: list[str]) -> list[list[float]]:
    req = urllib.request.Request(
        EMBED_URL,
        data=json.dumps({"input": texts}).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as r:
        data = json.loads(r.read().decode("utf-8"))["data"]
        return [row["embedding"] for row in data]


def cosine(a: list[float], b: list[float]) -> float:
    dot = sum(x * y for x, y in zip(a, b))
    na = math.sqrt(sum(x * x for x in a))
    nb = math.sqrt(sum(y * y for y in b))
    return dot / (na * nb + 1e-12)


def run_c3_rag(haystack: list[dict], top_k: int = 10) -> dict:
    chunks: list[tuple[str, str]] = []
    for d in haystack:
        body = d["body"].strip()
        if len(body) <= 4200:
            chunks.append((d["doc_id"], body))
        else:
            for i in range(0, len(body), 4000):
                seg = body[i : i + 4000].strip()
                if len(seg) >= 200:
                    chunks.append((d["doc_id"], seg))

    print(f"[C3 RAG] Embedding {len(chunks)} chunks via {EMBED_URL} (bs=4)...", flush=True)
    vecs: list[list[float]] = []
    bs = 4
    for i in range(0, len(chunks), bs):
        batch_texts = [c[1][:1200] for c in chunks[i : i + bs]]
        vecs.extend(embed_batch(batch_texts))
        if (i // bs) % 100 == 0 and i > 0:
            print(f"[C3 RAG] embedded {i}/{len(chunks)} chunks", flush=True)

    results_targeted = []
    results_blind = []
    blind_vec = embed_batch([
        "Find contradictions on quantitative facts, dates, locations, tariff exemptions, silver fineness, quarantine deaths, bank suspensions, and bond redemptions."
    ])[0]
    blind_scored = sorted(
        ((cosine(blind_vec, v), chunks[i][0]) for i, v in enumerate(vecs)),
        reverse=True,
    )
    blind_top_ids = {doc_id for _, doc_id in blind_scored[:top_k]}

    by_class_t = {c: {"hits": 0, "total": 0} for c in ("S1", "S2", "S3", "S4")}
    by_class_b = {c: {"hits": 0, "total": 0} for c in ("S1", "S2", "S3", "S4")}

    for nd in SPAN_NEEDLES:
        cls = nd["span_class"]
        by_class_t[cls]["total"] += 1
        by_class_b[cls]["total"] += 1

        q_vec = embed_batch([f"Check contradictions regarding: {nd['topic']}"])[0]
        scored = sorted(((cosine(q_vec, v), chunks[i][0]) for i, v in enumerate(vecs)), reverse=True)
        top_ids = []
        seen = set()
        for _, did in scored:
            if did not in seen:
                seen.add(did)
                top_ids.append(did)
                if len(top_ids) >= top_k:
                    break
        t_hit = nd["a_id"] in top_ids and nd["b_id"] in top_ids
        b_hit = nd["a_id"] in blind_top_ids and nd["b_id"] in blind_top_ids
        if t_hit:
            by_class_t[cls]["hits"] += 1
        if b_hit:
            by_class_b[cls]["hits"] += 1
        results_targeted.append({"id": nd["id"], "span_class": cls, "hit": t_hit, "a_in_top10": nd["a_id"] in top_ids, "b_in_top10": nd["b_id"] in top_ids})
        results_blind.append({"id": nd["id"], "span_class": cls, "hit": b_hit})

    t_hits = sum(1 for r in results_targeted if r["hit"])
    b_hits = sum(1 for r in results_blind if r["hit"])
    return {
        "condition": "C3_local_RAG_top10",
        "embed_model": "nomic-embed-text-v1.5",
        "total_chunks_indexed": len(chunks),
        "top_k": top_k,
        "blind_query_exact_hits": b_hits,
        "blind_query_by_class": by_class_b,
        "topic_hinted_exact_hits": t_hits,
        "topic_hinted_by_class": by_class_t,
        "topic_hinted_details": results_targeted,
    }


def run_c2_chunked_visibility(haystack: list[dict], window_tokens: int) -> dict:
    win_chars = int(window_tokens * 2.90)
    chunks: list[list[dict]] = []
    cur: list[dict] = []
    cur_chars = 0
    for d in haystack:
        bl = len(d["body"]) + 90
        if cur and cur_chars + bl > win_chars:
            chunks.append(cur)
            cur = []
            cur_chars = 0
        cur.append(d)
        cur_chars += bl
    if cur:
        chunks.append(cur)

    by_class = {c: {"co_located": 0, "total": 0} for c in ("S1", "S2", "S3", "S4")}
    details = []
    for nd in SPAN_NEEDLES:
        cls = nd["span_class"]
        by_class[cls]["total"] += 1
        co = any(
            any(d["doc_id"] == nd["a_id"] for d in ch) and any(d["doc_id"] == nd["b_id"] for d in ch)
            for ch in chunks
        )
        if co:
            by_class[cls]["co_located"] += 1
        details.append({"id": nd["id"], "span_class": cls, "co_located_in_single_chunk": co})
    return {
        "window_tokens": window_tokens,
        "num_chunks": len(chunks),
        "max_structurally_detectable": sum(1 for d in details if d["co_located_in_single_chunk"]),
        "by_span_class": by_class,
        "chunks": chunks,
        "details": details,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="12-Needle Span-Ladder Evaluator")
    ap.add_argument("--corpus", type=Path, default=DEFAULT_CORPUS)
    ap.add_argument("--target-chars", type=int, default=11_150_000)
    ap.add_argument("--mode", choices=("dry-run", "rag", "c1-native", "c2-chunked", "subq-4m"), required=True)
    ap.add_argument("--provider", choices=("xkiro", "openrouter", "nim", "subq"), default="xkiro")
    ap.add_argument("--model", type=str, default="")
    ap.add_argument("--window-tokens", type=int, default=100_000)
    ap.add_argument("--trials", type=int, default=1)
    ap.add_argument("--include-negative-controls", action="store_true", help="Inject 4 agreeing control pairs to measure False Positive Rate (FPR).")
    ap.add_argument("--allow-paid-subq", action="store_true")
    ap.add_argument("--out", type=Path, default=OUT_DEFAULT)
    args = ap.parse_args()

    if not args.corpus.exists():
        raise SystemExit(
            f"Corpus file not found: {args.corpus}\n"
            f"Pass --corpus <path/to/corpus.jsonl> (e.g. data/sample_corpus_50k.jsonl or a 3.8M public corpus)."
        )

    neg_controls = NEGATIVE_CONTROLS if args.include_negative_controls else None
    haystack, meta = build_haystack(args.corpus, target_chars=args.target_chars, negative_controls=neg_controls)
    total_chars = sum(len(d["body"]) + 90 for d in haystack)
    est_tokens = int(total_chars / 2.90)

    if args.mode == "dry-run":
        print(f"[DRY-RUN SPAN LADDER] docs={len(haystack)} | chars={total_chars:,} | est_tokens={est_tokens:,} | est_subq_1pass=${(est_tokens/1e6)*0.10 + 0.005:.2f}")
        for nid, m in meta.items():
            print(f"  {nid:24s} [{m['span_class']}] span_est={m['span_tokens_est']:>9,} tok")
        for w in (100_000, 220_000, 380_000, 850_000):
            c2 = run_c2_chunked_visibility(haystack, w)
            print(f"  C2 structural ceiling @ {w//1000:>3d}K ({c2['num_chunks']:>2d} chunks): {c2['max_structurally_detectable']}/12  {c2['by_span_class']}")
        return 0

    existing = json.loads(args.out.read_text()) if args.out.exists() else {"meta": meta, "runs": []}

    if args.mode == "rag":
        res = run_c3_rag(haystack, top_k=10)
        existing["c3_rag"] = res
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(existing, indent=2), encoding="utf-8")
        print(json.dumps({k: v for k, v in res.items() if k != "topic_hinted_details"}, indent=2))
        return 0

    urls = {
        "xkiro": ("https://api.xkiro.com/v1/chat/completions", "XKIRO_API_KEY"),
        "openrouter": ("https://openrouter.ai/api/v1/chat/completions", "OPENROUTER_API_KEY"),
        "nim": ("https://integrate.api.nvidia.com/v1/chat/completions", "NVIDIA_API_KEY"),
        "subq": ("https://api.subq.ai/v1/chat/completions", "SUBQ_API_KEY"),
    }
    url, env_key = urls[args.provider]

    if args.mode == "subq-4m":
        if not args.allow_paid_subq:
            raise SystemExit("Refusing to call paid SubQ API without --allow-paid-subq.")
        key = load_env_key("SUBQ_API_KEY")
        ser = serialize_docs(haystack)
        parsed, telem = call_openai_compat(url, key, "subq-savant-1.4", ser, use_schema=True, reasoning_effort="low", timeout=900, stream=True)
        sc = score_contradictions(parsed.get("contradictions", []), SPAN_NEEDLES, negative_controls=neg_controls)
        econ = compute_unit_economics(telem["prompt_tokens"], telem["prompt_tokens"] * 2, sc["exact_hits"])
        cond_name = "4M_single_pass_trial2_with_neg_controls" if neg_controls else "4M_single_pass"
        row = {"condition": cond_name, "provider": "subq", "model": "subq-savant-1.4", "window_tokens": 4_000_000, "telemetry": telem, "score": sc, "unit_economics": econ}
        existing["runs"].append(row)
        args.out.write_text(json.dumps(existing, indent=2), encoding="utf-8")
        print(json.dumps(row, indent=2))
        return 0

    key = load_env_key(env_key)

    if args.mode == "c1-native":
        win_chars = int(args.window_tokens * 2.90)
        fit_needles = [nd for nd in SPAN_NEEDLES if meta[nd["id"]]["span_tokens_est"] < int(args.window_tokens * 0.80)]
        slice_docs: list[dict] = []
        acc = 0
        for d in haystack:
            if d["doc_id"].startswith("doc:ladder_"):
                continue
            if acc + len(d["body"]) + 90 > win_chars:
                break
            slice_docs.append(d)
            acc += len(d["body"]) + 90
        n = len(slice_docs)
        ins = []
        for i, nd in enumerate(fit_needles):
            span_f = min(0.75, max(0.08, meta[nd["id"]]["span_tokens_est"] / max(1, args.window_tokens)))
            pa = max(1, int(n * (0.04 + (i * 0.05) % 0.22)))
            pb = min(n, max(pa + 1, int(pa + n * span_f)))
            ins.append((pa, {"doc_id": nd["a_id"], "source": "archival_record", "published_at": nd["a_date"], "doc_type": "primary_record", "body": nd["a_text"]}))
            ins.append((pb, {"doc_id": nd["b_id"], "source": "archival_dispatch", "published_at": nd["b_date"], "doc_type": "periodical", "body": nd["b_text"]}))
        ins.sort(key=lambda x: x[0], reverse=True)
        for idx, rec in ins:
            slice_docs.insert(idx, rec)
        ser = serialize_docs(slice_docs)
        trials_out = []
        for tr in range(args.trials):
            parsed, telem = call_openai_compat(url, key, args.model, ser, use_schema=False, timeout=300, stream=False)
            sc = score_contradictions(parsed.get("contradictions", []), fit_needles)
            trials_out.append({"trial": tr + 1, "telemetry": telem, "score": sc})
            print(f"[C1 {args.model} @{args.window_tokens//1000}K trial {tr+1}] {sc['exact_hits']}/{sc['total_needles']} ({sc['recall_pct']}%) | prompt={telem['prompt_tokens']:,} | dt={telem['elapsed_ms']}ms", flush=True)
        row = {"condition": "C1_native_window", "provider": args.provider, "model": args.model, "window_tokens": args.window_tokens, "fitting_needles": len(fit_needles), "trials": trials_out}
        existing["runs"].append(row)
        args.out.write_text(json.dumps(existing, indent=2), encoding="utf-8")
        return 0

    if args.mode == "c2-chunked":
        c2 = run_c2_chunked_visibility(haystack, args.window_tokens)
        merged: list[dict] = []
        chunk_telem = []
        chunks_executed = 0
        for ci, ch in enumerate(c2["chunks"]):
            ch_ids = {d["doc_id"] for d in ch}
            has_pair = any(nd["a_id"] in ch_ids and nd["b_id"] in ch_ids for nd in SPAN_NEEDLES)
            if not has_pair:
                continue
            chunks_executed += 1
            ser = serialize_docs(ch)
            parsed, telem = call_openai_compat(url, key, args.model, ser, use_schema=False, timeout=300, stream=False)
            merged.extend(parsed.get("contradictions", []))
            chunk_telem.append({"chunk_index": ci, **telem})
            print(f"[C2 {args.model} @{args.window_tokens//1000}K chunk {ci+1}/{c2['num_chunks']}] found={len(parsed.get('contradictions',[]))} prompt={telem['prompt_tokens']:,} dt={telem['elapsed_ms']}ms", flush=True)
        sc = score_contradictions(merged, SPAN_NEEDLES)
        row = {
            "condition": "C2_chunked_map_reduce",
            "provider": args.provider,
            "model": args.model,
            "window_tokens": args.window_tokens,
            "total_chunks": c2["num_chunks"],
            "chunks_with_colocated_pairs": chunks_executed,
            "structural_ceiling": c2["max_structurally_detectable"],
            "score": sc,
            "chunk_telemetry": chunk_telem,
        }
        existing["runs"].append(row)
        args.out.write_text(json.dumps(existing, indent=2), encoding="utf-8")
        print(f"[C2 SUMMARY {args.model} @{args.window_tokens//1000}K] {sc['exact_hits']}/12 (structural ceiling {c2['max_structurally_detectable']}/12) | by_class={sc['by_span_class']}", flush=True)
        return 0

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
