#!/usr/bin/env python3
"""Audit a DemoBundle against its source corpus (zero API cost).

Checks, deterministically (mirroring src/firewall.rs 3-tier verification):
  1. QUOTE VERIFICATION:
     - exact: exact substring match on trimmed quote in raw body
     - normalized_exact: exact match after OCR hyphen rejoining, long-s (ſ->s),
       smart-quote/dash normalization, lowercasing, and whitespace collapsing
     - unverified: failed both deterministic tiers
  2. SPAN ANALYSIS: token distance between linked documents in packed dossier order.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import unicodedata
from pathlib import Path

WINDOWS = [128_000, 256_000, 500_000, 1_000_000]
_TRANS = str.maketrans({
    "\u017f": "s",
    "\u2018": "'",
    "\u2019": "'",
    "\u201c": '"',
    "\u201d": '"',
    "\u2013": "-",
    "\u2014": "-",
    "\u00a0": " ",
})


def norm(text: str) -> str:
    text = re.sub(r"(?<=\w)-\s*[\r\n]+\s*(?=\w)", "", text)
    text = unicodedata.normalize("NFKC", text).translate(_TRANS).lower()
    return re.sub(r"\s+", " ", text).strip()


def verify_quote(quote: str, raw_body: str, norm_body: str) -> str:
    q = quote.strip()
    if not q or not raw_body:
        return "unverified"
    if q in raw_body:
        return "exact"
    nq = norm(q)
    if nq and nq in norm_body:
        return "normalized_exact"
    return "unverified"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bundle", type=Path, required=True)
    ap.add_argument("--corpus", type=Path, required=True)
    ap.add_argument("--out", type=Path)
    ap.add_argument(
        "--check",
        action="store_true",
        help="Exit non-zero if any omission quote is unverified or missing its source document.",
    )
    args = ap.parse_args()

    bundle = json.loads(args.bundle.read_text(encoding="utf-8"))
    bodies: dict[str, str] = {}
    norm_bodies: dict[str, str] = {}
    for line in args.corpus.read_text(encoding="utf-8").splitlines():
        if line.strip():
            r = json.loads(line)
            bodies[r["doc_id"]] = r["body"]
            norm_bodies[r["doc_id"]] = norm(r["body"])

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
        status = verify_quote(o["primary_quote"], bodies[pid], norm_bodies[pid]) if pid in bodies else "doc_missing"
        q_results.append({"primary": pid, "outlet": oid, "quote_status": status, "fact": o["omitted_fact"][:140]})
        if pid in offset and oid in offset:
            spans.append(("omission", abs(offset[pid] - offset[oid])))
    for f in frames:
        ids = [i for i in f.get("propagating_doc_ids", []) if i in offset]
        if len(ids) >= 2:
            spans.append(("frame", max(offset[i] for i in ids) - min(offset[i] for i in ids)))

    counts = {"exact": 0, "normalized_exact": 0, "unverified": 0, "doc_missing": 0}
    for r in q_results:
        counts[r["quote_status"]] += 1

    def share(kind: str | None, w: int) -> float:
        sel = [s for k, s in spans if kind is None or k == kind]
        return round(100.0 * sum(1 for s in sel if s > w) / len(sel), 1) if sel else 0.0

    verified_count = counts["exact"] + counts["normalized_exact"]
    report = {
        "bundle": args.bundle.name,
        "dossier_tokens_approx": total_tokens,
        "omissions": len(omissions),
        "quote_verification": counts,
        "quote_verified_pct": round(100.0 * verified_count / max(1, len(omissions)), 1),
        "findings_with_span": len(spans),
        "median_span_tokens": sorted(s for _, s in spans)[len(spans) // 2] if spans else 0,
        "pct_findings_span_exceeding": {f"{w // 1000}K": share(None, w) for w in WINDOWS},
        "details": q_results,
    }
    text = json.dumps(report, indent=2, ensure_ascii=False)
    if args.out:
        args.out.write_text(text, encoding="utf-8")
    print(text)
    if args.check and (counts["unverified"] > 0 or counts["doc_missing"] > 0):
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
