#!/usr/bin/env python3
"""Audit a DemoBundle against its source corpus (zero API cost).

Checks, deterministically:
  1. QUOTE VERIFICATION: every omission's `primary_quote` must appear in the cited
     primary document (whitespace/case/quote-style normalised). Reported as
     exact / approx (>=90% of word 4-grams present) / unverified.
  2. SPAN ANALYSIS: token distance between the documents each finding links
     (omissions: outlet vs primary; frames: first vs last propagating doc), measured
     in the packed dossier order. Reported as the share of findings whose span
     exceeds common context windows (128K / 256K / 500K / 1M tokens).

Usage:
  python3 scripts/audit_bundle.py --bundle viewer/propaganda_3_8m_bundle.json \
      --corpus data/competition/propaganda_3_8m.jsonl [--out audit.json]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import unicodedata
from pathlib import Path

WINDOWS = [128_000, 256_000, 500_000, 1_000_000]
_QUOTES = str.maketrans({"\u2018": "'", "\u2019": "'", "\u201c": '"', "\u201d": '"', "\u2013": "-", "\u2014": "-", "\u00a0": " "})


def norm(text: str) -> str:
    text = unicodedata.normalize("NFKC", text).translate(_QUOTES).lower()
    text = re.sub(r"[^\w\s']", " ", text)
    return re.sub(r"\s+", " ", text).strip()


def ngrams(words: list[str], n: int = 4) -> set[tuple[str, ...]]:
    return {tuple(words[i : i + n]) for i in range(max(0, len(words) - n + 1))}


def verify_quote(quote: str, doc_norm: str) -> str:
    q = norm(quote)
    if not q:
        return "unverified"
    if q in doc_norm:
        return "exact"
    qw = q.split()
    if len(qw) < 4:
        return "unverified"
    qg = ngrams(qw)
    dg = ngrams(doc_norm.split())
    hit = sum(1 for g in qg if g in dg) / max(1, len(qg))
    return "approx" if hit >= 0.9 else "unverified"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bundle", type=Path, required=True)
    ap.add_argument("--corpus", type=Path, required=True)
    ap.add_argument("--out", type=Path)
    args = ap.parse_args()

    bundle = json.loads(args.bundle.read_text(encoding="utf-8"))
    bodies: dict[str, str] = {}
    for line in args.corpus.read_text(encoding="utf-8").splitlines():
        if line.strip():
            r = json.loads(line)
            bodies[r["doc_id"]] = r["body"]

    # cumulative token offset of each document in packed order
    offset: dict[str, int] = {}
    acc = 0
    for d in bundle["doc_sources"]:
        offset[d["doc_id"]] = acc
        acc += int(d.get("approx_tokens", 0))
    total_tokens = acc

    omissions = bundle.get("pass3", {}).get("omissions", [])
    frames = bundle.get("pass2", {}).get("frames", [])

    q_results = []
    spans = []
    for o in omissions:
        pid, oid = o["primary_source_doc_id"], o["outlet_doc_id"]
        status = verify_quote(o["primary_quote"], norm(bodies.get(pid, ""))) if pid in bodies else "doc_missing"
        q_results.append({"primary": pid, "outlet": oid, "quote_status": status, "fact": o["omitted_fact"][:140]})
        if pid in offset and oid in offset:
            spans.append(("omission", abs(offset[pid] - offset[oid])))
    for f in frames:
        ids = [i for i in f.get("propagating_doc_ids", []) if i in offset]
        if len(ids) >= 2:
            spans.append(("frame", max(offset[i] for i in ids) - min(offset[i] for i in ids)))

    counts = {"exact": 0, "approx": 0, "unverified": 0, "doc_missing": 0}
    for r in q_results:
        counts[r["quote_status"]] += 1

    def share(kind: str | None, w: int) -> float:
        sel = [s for k, s in spans if kind is None or k == kind]
        return round(100.0 * sum(1 for s in sel if s > w) / len(sel), 1) if sel else 0.0

    report = {
        "bundle": args.bundle.name,
        "dossier_tokens_approx": total_tokens,
        "omissions": len(omissions),
        "quote_verification": counts,
        "quote_verified_pct": round(100.0 * (counts["exact"] + counts["approx"]) / max(1, len(omissions)), 1),
        "findings_with_span": len(spans),
        "median_span_tokens": sorted(s for _, s in spans)[len(spans) // 2] if spans else 0,
        "pct_findings_span_exceeding": {f"{w // 1000}K": share(None, w) for w in WINDOWS},
        "details": q_results,
    }
    text = json.dumps(report, indent=2, ensure_ascii=False)
    if args.out:
        args.out.write_text(text, encoding="utf-8")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
