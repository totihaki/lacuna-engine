#!/usr/bin/env python3
"""Audit DemoBundle(s) against source corpora and causal chronology invariants (zero API cost).

Checks, deterministically (mirroring src/firewall.rs 3-tier + chronology verification):
  1. QUOTE VERIFICATION:
     - exact: exact substring match on trimmed quote in raw body
     - normalized_exact: exact match after OCR hyphen rejoining, long-s (ſ->s),
       smart-quote/dash normalization, lowercasing, and whitespace collapsing
     - unverified: failed both deterministic tiers
  2. CAUSAL CHRONOLOGY:
     - Verifies outlet_doc_id published_at >= primary_source_doc_id published_at.
  3. SPAN ANALYSIS: token distance between linked documents in packed dossier order,
     scaled to telemetry[0].prompt_tokens when available (matching viewer/index.html).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import unicodedata
from datetime import datetime, timezone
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

CHRONOLOGICAL_BUNDLES = {
    "sec_disclosure_3_6m_bundle.json",
    "fomc_statement_3_4m_bundle.json",
    "edition_diff_3_7m_bundle.json",
}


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


def parse_comparable_date(raw: str) -> tuple[int, int, int, int, int, int] | None:
    s = (raw or "").strip()
    if not s:
        return None
    try:
        dt = datetime.fromisoformat(s.replace("Z", "+00:00"))
        if dt.tzinfo is not None:
            dt = dt.astimezone(timezone.utc)
        return (dt.year, dt.month, dt.day, dt.hour, dt.minute, dt.second)
    except ValueError:
        pass
    m = re.match(r"^(\d{4})-(\d{2})-(\d{2})", s)
    if m:
        return (int(m.group(1)), int(m.group(2)), int(m.group(3)), 0, 0, 0)
    m = re.search(r"\b(1\d{3}|20\d{2}|2100)\b", s)
    if m:
        return (int(m.group(1)), 1, 1, 0, 0, 0)
    return None


def audit_single_bundle(
    bundle_path: Path,
    corpus_path: Path | None,
    enforce_chronology: bool,
) -> tuple[dict, bool]:
    bundle = json.loads(bundle_path.read_text(encoding="utf-8"))
    doc_sources = bundle.get("doc_sources")
    if not isinstance(doc_sources, list):
        raise ValueError(f"{bundle_path.name} is missing 'doc_sources' list")

    bodies: dict[str, str] = {}
    norm_bodies: dict[str, str] = {}
    if corpus_path is not None:
        for line in corpus_path.read_text(encoding="utf-8").splitlines():
            if line.strip():
                r = json.loads(line)
                bodies[r["doc_id"]] = r["body"]
                norm_bodies[r["doc_id"]] = norm(r["body"])

    doc_meta = {d["doc_id"]: d for d in doc_sources if "doc_id" in d}
    offset: dict[str, int] = {}
    acc = 0
    for d in doc_sources:
        if "doc_id" in d:
            offset[d["doc_id"]] = acc
            acc += int(d.get("approx_tokens", 0))

    telem = bundle.get("telemetry") or []
    p1_prompt = int(telem[0].get("prompt_tokens", 0)) if telem else 0
    scale = (p1_prompt / acc) if (p1_prompt > 0 and acc > 0) else 1.0
    total_tokens = p1_prompt if p1_prompt > 0 else acc

    scaled_offset = {k: round(v * scale) for k, v in offset.items()}

    omissions = bundle.get("pass3", {}).get("omissions", [])
    frames = bundle.get("pass2", {}).get("frames", [])
    fw = bundle.get("firewall_report", {})

    q_results = []
    spans = []
    chronology_violations = []

    for o in omissions:
        pid, oid = o["primary_source_doc_id"], o["outlet_doc_id"]
        if corpus_path is not None:
            status = verify_quote(o["primary_quote"], bodies[pid], norm_bodies[pid]) if pid in bodies else "doc_missing"
        else:
            tier = o.get("verification_tier")
            status = tier if tier in ("exact", "normalized_exact") else "unverified"

        od = doc_meta.get(oid, {})
        pd = doc_meta.get(pid, {})
        odate_raw = str(od.get("published_at", ""))
        pdate_raw = str(pd.get("published_at", ""))
        odate = parse_comparable_date(odate_raw)
        pdate = parse_comparable_date(pdate_raw)
        chrono_ok = True
        if odate is not None and pdate is not None and odate < pdate:
            chrono_ok = False
            chronology_violations.append({
                "outlet": oid,
                "outlet_date": odate_raw,
                "primary": pid,
                "primary_date": pdate_raw,
                "fact": o.get("omitted_fact", "")[:140],
            })

        span = abs(scaled_offset[pid] - scaled_offset[oid]) if (pid in scaled_offset and oid in scaled_offset) else None
        q_results.append({
            "primary": pid,
            "primary_date": pdate_raw,
            "outlet": oid,
            "outlet_date": odate_raw,
            "chronology_ok": chrono_ok,
            "span_tokens": span,
            "quote_status": status,
            "fact": o.get("omitted_fact", "")[:140],
        })
        if span is not None:
            spans.append(("omission", span))

    for f in frames:
        ids = [i for i in f.get("propagating_doc_ids", []) if i in scaled_offset]
        if len(ids) >= 2:
            spans.append(("frame", max(scaled_offset[i] for i in ids) - min(scaled_offset[i] for i in ids)))

    counts = {"exact": 0, "normalized_exact": 0, "unverified": 0, "doc_missing": 0}
    for r in q_results:
        counts[r["quote_status"]] += 1

    def share(kind: str | None, w: int) -> float:
        sel = [s for k, s in spans if kind is None or k == kind]
        return round(100.0 * sum(1 for s in sel if s > w) / len(sel), 1) if sel else 0.0

    verified_count = counts["exact"] + counts["normalized_exact"]
    fw_sum = int(fw.get("verified_exact", 0)) + int(fw.get("verified_normalized", 0))
    fw_consistent = (not fw) or (fw_sum == len(omissions)) or (int(fw.get("accepted_omissions", len(omissions))) == len(omissions))

    report = {
        "bundle": bundle_path.name,
        "dossier_tokens": total_tokens,
        "omissions": len(omissions),
        "quote_verification": counts,
        "quote_verified_pct": round(100.0 * verified_count / max(1, len(omissions)), 1),
        "chronology_violations_count": len(chronology_violations),
        "chronology_violations": chronology_violations,
        "firewall_report_consistent": fw_consistent,
        "findings_with_span": len(spans),
        "median_span_tokens": sorted(s for _, s in spans)[len(spans) // 2] if spans else 0,
        "pct_findings_span_exceeding": {f"{w // 1000}K": share(None, w) for w in WINDOWS},
        "details": q_results,
    }

    ok = (
        counts["unverified"] == 0
        and counts["doc_missing"] == 0
        and fw_consistent
        and (not enforce_chronology or len(chronology_violations) == 0)
    )
    return report, ok


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bundle", type=Path)
    ap.add_argument("--corpus", type=Path)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--self-check", action="store_true", help="Audit all flagship bundles in viewer/ offline")
    ap.add_argument("--enforce-chronology", action="store_true", help="Fail --check if any outlet predates primary source")
    ap.add_argument(
        "--check",
        action="store_true",
        help="Exit non-zero if any omission quote is unverified, missing its source doc, or violates chronology.",
    )
    args = ap.parse_args()

    if args.self_check:
        viewer_dir = Path(__file__).resolve().parent.parent / "viewer"
        targets = [
            "sec_disclosure_3_6m_bundle.json",
            "fomc_statement_3_4m_bundle.json",
            "edition_diff_3_7m_bundle.json",
            "polyglot_3_6m_bundle.json",
        ]
        all_ok = True
        reports = []
        for name in targets:
            bp = viewer_dir / name
            if not bp.exists():
                continue
            enforce = args.enforce_chronology or (name in CHRONOLOGICAL_BUNDLES)
            rep, ok = audit_single_bundle(bp, None, enforce_chronology=enforce)
            if not ok:
                all_ok = False
            reports.append({
                "bundle": rep["bundle"],
                "dossier_tokens": rep["dossier_tokens"],
                "omissions": rep["omissions"],
                "quote_verification": rep["quote_verification"],
                "chronology_violations_count": rep["chronology_violations_count"],
                "pct_findings_span_exceeding": rep["pct_findings_span_exceeding"],
                "ok": ok,
            })
        print(json.dumps({"self_check_ok": all_ok, "bundles": reports}, indent=2))
        return 0 if (all_ok or not args.check) else 1

    if not args.bundle:
        ap.error("--bundle is required unless --self-check is passed")

    report, ok = audit_single_bundle(args.bundle, args.corpus, args.enforce_chronology)
    text = json.dumps(report, indent=2, ensure_ascii=False)
    if args.out:
        args.out.write_text(text, encoding="utf-8")
    print(text)
    if args.check and not ok:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
