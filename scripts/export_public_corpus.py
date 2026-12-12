#!/usr/bin/env python3
"""
Export sanitized public-domain corpora from a local SurrealKV instance (read-only)
into chronological JSONL files for mimir-savant-bridge benchmarking & evaluation.

Outputs:
  1. $EXPORT_CORPUS_OUT (default: data/public_chronicles_full.jsonl)
  2. data/sample_corpus_50k.jsonl (compact ~50K-token sample bundled in the public repo)
  3. data/sample_manifest.json (corpus statistics)
"""

import base64
import json
import os
import re
import urllib.request
from pathlib import Path

SURREAL_HTTP = os.environ.get("SURREAL_HTTP_URL", "http://127.0.0.1:8000/sql")
SURREAL_NS = os.environ.get("SURREAL_NS", "metaware")
SURREAL_DB = os.environ.get("SURREAL_DB", "knowledge")
SURREAL_USER = os.environ.get("SURREAL_USER", "")
SURREAL_PASS = os.environ.get("SURREAL_PASS", "")

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_FULL = Path(os.environ.get("EXPORT_CORPUS_OUT", str(REPO_ROOT / "data" / "public_chronicles_full.jsonl")))
OUT_SAMPLE = REPO_ROOT / "data" / "sample_corpus_50k.jsonl"
OUT_MANIFEST = REPO_ROOT / "data" / "sample_manifest.json"


def surreal_query(sql: str):
    headers = {
        "Accept": "application/json",
        "surreal-ns": SURREAL_NS,
        "surreal-db": SURREAL_DB,
    }
    if SURREAL_USER and SURREAL_PASS:
        headers["Authorization"] = "Basic " + base64.b64encode(f"{SURREAL_USER}:{SURREAL_PASS}".encode()).decode()
    req = urllib.request.Request(
        SURREAL_HTTP,
        data=sql.encode("utf-8"),
        headers=headers,
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as r:
        data = json.loads(r.read().decode("utf-8"))
    for stmt in data:
        if stmt.get("status") != "OK":
            raise RuntimeError(f"SurrealQL error: {stmt}")
    return data


def normalize_iso_date(raw_date: str | None, fallback_year: int | None) -> str:
    if raw_date:
        s = str(raw_date).strip()
        if re.fullmatch(r"\d{4}-\d{2}-\d{2}", s):
            return f"{s}T00:00:00Z"
        if re.fullmatch(r"\d{4}-\d{2}", s):
            return f"{s}-01T00:00:00Z"
        if re.fullmatch(r"\d{4}", s):
            return f"{s}-01-01T00:00:00Z"
        if "T" in s and (s.endswith("Z") or "+" in s):
            return s
    if fallback_year and 1000 <= int(fallback_year) <= 2100:
        return f"{int(fallback_year):04d}-01-01T00:00:00Z"
    return "1771-01-01T00:00:00Z"


def main():
    docs = []

    # 1. Fetch all public-domain chronicle_event records in batches
    offset = 0
    batch_size = 1000
    while True:
        res = surreal_query(
            f"SELECT id, archive_source, gazette_title, issue_date, issue_year, language, raw_text "
            f"FROM chronicle_event ORDER BY id ASC LIMIT {batch_size} START {offset};"
        )
        rows = res[0].get("result", [])
        if not rows:
            break
        for row in rows:
            body = (row.get("raw_text") or "").strip()
            if len(body) < 120:
                continue
            arch = row.get("archive_source") or "chronicle"
            title = row.get("gazette_title") or arch
            doc_type = "primary_gazette" if arch in ("ia_london_gazette", "delpher_nl") else "periodical"
            docs.append({
                "doc_id": row["id"].replace("chronicle_event:", "chr:"),
                "source": f"{arch} ({title})",
                "published_at": normalize_iso_date(row.get("issue_date"), row.get("issue_year")),
                "doc_type": doc_type,
                "body": body,
            })
        offset += len(rows)

    # 2. Fetch Britannica 1771 & Primary Books chunks as primary historical baseline records
    res2 = surreal_query(
        "SELECT id, type::string(source_id) AS sid, title, content, created_at "
        "FROM chunk WHERE source_id IN [source:britannica_1771, source:primary_books] ORDER BY id ASC;"
    )
    for row in res2[0].get("result", []):
        body = (row.get("content") or "").strip()
        if len(body) < 120:
            continue
        sid = row.get("sid") or "source:primary"
        pub = "1771-01-01T00:00:00Z" if "1771" in sid else "1800-01-01T00:00:00Z"
        docs.append({
            "doc_id": row["id"].replace("chunk:", "pri:"),
            "source": row.get("title") or sid,
            "published_at": pub,
            "doc_type": "primary_record",
            "body": body,
        })

    docs.sort(key=lambda d: (d["published_at"], d["doc_id"]))

    OUT_FULL.parent.mkdir(parents=True, exist_ok=True)
    with OUT_FULL.open("w", encoding="utf-8") as f:
        for d in docs:
            f.write(json.dumps(d, ensure_ascii=False) + "\n")

    # Build ~50K-token balanced sample (take up to ~200K chars across all doc_types/archives)
    sample = []
    seen_buckets = {}
    sample_chars = 0
    for d in docs:
        bucket = d["source"].split(" ")[0]
        if seen_buckets.get(bucket, 0) >= 6:
            continue
        if sample_chars + len(d["body"]) > 190_000 and len(sample) >= 18:
            continue
        sample.append(d)
        seen_buckets[bucket] = seen_buckets.get(bucket, 0) + 1
        sample_chars += len(d["body"])
        if sample_chars >= 195_000:
            break

    OUT_SAMPLE.parent.mkdir(parents=True, exist_ok=True)
    with OUT_SAMPLE.open("w", encoding="utf-8") as f:
        for d in sample:
            f.write(json.dumps(d, ensure_ascii=False) + "\n")

    total_chars = sum(len(d["body"]) for d in docs)
    by_type = {}
    for d in docs:
        by_type[d["doc_type"]] = by_type.get(d["doc_type"], 0) + 1

    manifest = {
        "full_corpus_path": str(OUT_FULL),
        "full_doc_count": len(docs),
        "full_total_chars": total_chars,
        "full_approx_tokens": total_chars // 4,
        "by_doc_type": by_type,
        "sample_corpus_path": str(OUT_SAMPLE.relative_to(REPO_ROOT)),
        "sample_doc_count": len(sample),
        "sample_approx_tokens": sample_chars // 4,
    }
    OUT_MANIFEST.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(manifest, indent=2))


if __name__ == "__main__":
    main()
