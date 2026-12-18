#!/usr/bin/env python3
"""Fetch & pack public-domain Federal Reserve FOMC statements & verbatim transcripts for Lacuna.

Scrapes https://www.federalreserve.gov/monetarypolicy/fomchistorical{year}.htm
across crisis/inflection years (default: 2007, 2008, 2009, 2019, 2020).
Requires `pypdf` (already in /opt/mimir-dar/.venv/bin/python) and zero API keys.

Usage:
  /opt/mimir-dar/.venv/bin/python scripts/fetch_fomc_corpus.py \
      --out /opt/mimir-dar/data/competition/fomc_2007_2020_3_5m.jsonl \
      --sample-out showcases/fomc-statement-audit/sample_fomc.jsonl
"""

from __future__ import annotations

import argparse
import html
import io
import json
import re
import time
import urllib.request
from pathlib import Path

from pypdf import PdfReader

USER_AGENT = "LacunaEngine/1.0 (contact@lacuna-engine.dev)"
CHARS_PER_TOKEN = 3.15
DEFAULT_YEARS = [2007, 2008, 2009, 2019, 2020]


def fetch_bytes(url: str, delay: float = 0.15) -> bytes:
    time.sleep(delay)
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=45) as resp:
        return resp.read()


def extract_statement_text(raw_bytes: bytes) -> str:
    raw = raw_bytes.decode("utf-8", errors="replace")
    start = raw.find('id="article"')
    if start != -1:
        raw = raw[start:]
    for end_marker in ('id="lastUpdate"', 'class="lastUpdate"', '<div id="footer"', "</main>"):
        end = raw.find(end_marker)
        if end != -1:
            raw = raw[:end]
    # Remove HTML comments and scripts/styles
    raw = re.sub(r"<!--.*?-->", " ", raw, flags=re.S)
    raw = re.sub(r"<(script|style)[^>]*>.*?</\1>", " ", raw, flags=re.S | re.I)
    # Strip tag attributes up to first `>` if sliced inside tag
    if raw.startswith('id="article"'):
        gt = raw.find(">")
        if gt != -1:
            raw = raw[gt + 1 :]
    raw = re.sub(r"</?(p|div|br|li|h[1-6]|tr)[^>]*>", "\n", raw, flags=re.I)
    raw = re.sub(r"<[^>]+>", " ", raw)
    raw = html.unescape(raw).replace("\u00a0", " ")
    lines = [re.sub(r"[ \t]+", " ", ln).strip() for ln in raw.splitlines()]
    cleaned = [ln for ln in lines if ln and ln.lower() != "share"]
    return "\n".join(cleaned).strip()


SPEAKER_CUE_RE = re.compile(
    r"^(?:MR\.|MS\.|MRS\.|DR\.|CHAIRMAN|CHAIR|VICE\s+CHAIR(?:MAN)?|GOVERNOR|PRESIDENT)\s+[A-Z]"
)


def unwrap_transcript_paragraphs(raw_text: str) -> str:
    """Rejoin hard PDF line wraps inside paragraphs while preserving speaker turns and blank breaks."""
    raw_text = re.sub(r"(?<=\w)-\s*\n\s*(?=\w)", "", raw_text)
    paragraphs: list[str] = []
    cur: list[str] = []
    for ln in raw_text.splitlines():
        s = re.sub(r"[ \t]+", " ", ln).strip()
        if not s:
            if cur:
                paragraphs.append(" ".join(cur))
                cur = []
            continue
        if re.fullmatch(r"[A-Za-z]+\s+\d{1,2}(?:-\d{1,2})?,\s+\d{4}\s+\d+\s+of\s+\d+", s):
            continue
        if re.fullmatch(r"\d+\s+of\s+\d+", s):
            continue
        if SPEAKER_CUE_RE.match(s) and cur:
            paragraphs.append(" ".join(cur))
            cur = [s]
            continue
        cur.append(s)
        if s.endswith((".", "?", "!", ".”", "?”", "!”")) and len(" ".join(cur)) > 260:
            paragraphs.append(" ".join(cur))
            cur = []
    if cur:
        paragraphs.append(" ".join(cur))
    return "\n\n".join(paragraphs).strip()


def extract_transcript_text(raw_bytes: bytes, max_chars: int) -> str:
    reader = PdfReader(io.BytesIO(raw_bytes))
    pages_txt: list[str] = []
    acc = 0
    for page in reader.pages:
        txt = page.extract_text() or ""
        unwrapped = unwrap_transcript_paragraphs(txt)
        if not unwrapped:
            continue
        if acc + len(unwrapped) + 2 > max_chars:
            rem = max_chars - acc
            if rem > 1500:
                pages_txt.append(unwrapped[:rem].strip())
            break
        pages_txt.append(unwrapped)
        acc += len(unwrapped) + 2
    return "\n\n".join(pages_txt).strip()


def format_iso_date(yyyymmdd: str) -> str:
    return f"{yyyymmdd[:4]}-{yyyymmdd[4:6]}-{yyyymmdd[6:8]}"


def main() -> int:
    ap = argparse.ArgumentParser(description="Fetch FOMC public statements and verbatim transcripts.")
    ap.add_argument("--years", nargs="+", type=int, default=DEFAULT_YEARS)
    ap.add_argument("--target-tokens", type=int, default=3_450_000)
    ap.add_argument("--max-transcript-chars", type=int, default=230_000)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--sample-out", type=Path, default=None)
    args = ap.parse_args()

    items: list[dict] = []
    seen_urls: set[str] = set()

    for year in args.years:
        idx_url = f"https://www.federalreserve.gov/monetarypolicy/fomchistorical{year}.htm"
        print(f"Fetching index {idx_url} ...", flush=True)
        page_html = fetch_bytes(idx_url, delay=0.15).decode("utf-8", errors="replace")

        # Transcript PDFs
        for rel_url, ymd, kind in re.findall(
            r'href="(/monetarypolicy/files/FOMC(\d{8})(meeting|confcall)\.pdf)"',
            page_html,
        ):
            full_url = f"https://www.federalreserve.gov{rel_url}"
            if full_url in seen_urls:
                continue
            seen_urls.add(full_url)
            iso = format_iso_date(ymd)
            items.append({
                "date": iso,
                "published_at": f"{iso}T12:00:00Z",
                "doc_type": "fomc_transcript",
                "source": f"FOMC_{'ConfCall' if kind == 'confcall' else 'Transcript'}_{iso}",
                "url": full_url,
            })

        # Press statements
        for rel_url, ymd in re.findall(
            r'href="(/newsevents/press(?:releases)?/monetary/?(\d{8})[a-z]?\.htm)"',
            page_html,
        ):
            full_url = f"https://www.federalreserve.gov{rel_url}"
            if full_url in seen_urls:
                continue
            seen_urls.add(full_url)
            iso = format_iso_date(ymd)
            items.append({
                "date": iso,
                "published_at": f"{iso}T18:15:00Z",
                "doc_type": "fomc_statement",
                "source": f"FOMC_Statement_{iso}",
                "url": full_url,
            })

    # Sort chronologically; transcripts (12:00Z) before statements (18:15Z)
    items.sort(key=lambda r: (r["published_at"], r["doc_type"], r["url"]))
    print(f"Discovered {len(items)} FOMC documents across {args.years}", flush=True)

    docs: list[dict] = []
    seen_stmt_dates: set[str] = set()
    for idx, item in enumerate(items, 1):
        try:
            raw = fetch_bytes(item["url"], delay=0.12)
            if item["doc_type"] == "fomc_transcript":
                body = extract_transcript_text(raw, args.max_transcript_chars)
                if len(body) < 2000:
                    continue
            else:
                body = extract_statement_text(raw)
                # Keep genuine monetary policy FOMC statements (skip standalone procedural notices if duplicate date)
                low = body.lower()
                if len(body) < 400 or ("federal open market committee" not in low and "federal reserve" not in low):
                    continue
                if item["date"] in seen_stmt_dates and "fomc statement" not in low[:300] and "decided today" not in low:
                    continue
                seen_stmt_dates.add(item["date"])
        except Exception as e:
            print(f"  [WARN] skipped {item['url']}: {e}", flush=True)
            continue

        docs.append({
            "source": item["source"],
            "published_at": item["published_at"],
            "doc_type": item["doc_type"],
            "body": body,
        })
        if idx % 10 == 0 or item["date"] in ("2008-09-16", "2008-12-16", "2020-03-15"):
            print(f"  [{idx}/{len(items)}] {item['source']} -> {len(body):,} chars", flush=True)

    target_chars = int(args.target_tokens * CHARS_PER_TOKEN)
    total_chars = sum(len(d["body"]) for d in docs)
    if total_chars > target_chars:
        stmt_chars = sum(len(d["body"]) for d in docs if d["doc_type"] == "fomc_statement")
        trans_docs = [d for d in docs if d["doc_type"] == "fomc_transcript"]
        avail_for_trans = max(500_000, target_chars - stmt_chars - 50_000)
        per_trans_cap = max(80_000, avail_for_trans // max(1, len(trans_docs)))
        for d in docs:
            if d["doc_type"] == "fomc_transcript" and len(d["body"]) > per_trans_cap:
                d["body"] = d["body"][:per_trans_cap].strip()

    final_records: list[dict] = []
    acc_chars = 0
    for i, d in enumerate(docs, 1):
        if acc_chars + len(d["body"]) > target_chars and final_records:
            rem = target_chars - acc_chars
            if rem < 2000:
                continue
            d["body"] = d["body"][:rem].strip()
        final_records.append({
            "doc_id": f"F{i:04d}",
            "source": d["source"],
            "published_at": d["published_at"],
            "doc_type": d["doc_type"],
            "body": d["body"],
        })
        acc_chars += len(d["body"])

    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8") as f:
        for r in final_records:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")

    est_tokens = int(acc_chars / CHARS_PER_TOKEN)
    n_stmt = sum(1 for r in final_records if r["doc_type"] == "fomc_statement")
    n_trans = sum(1 for r in final_records if r["doc_type"] == "fomc_transcript")
    print(
        f"Wrote {len(final_records)} FOMC docs ({n_trans} transcripts, {n_stmt} statements; {acc_chars:,} chars, ~{est_tokens:,} est tokens) -> {args.out}",
        flush=True,
    )

    if args.sample_out:
        args.sample_out.parent.mkdir(parents=True, exist_ok=True)
        picks: list[dict] = []
        for target_date in ("2008-03-18", "2008-09-16", "2020-03-15"):
            for r in final_records:
                if r["published_at"].startswith(target_date):
                    cap = 35_000 if r["doc_type"] == "fomc_transcript" else len(r["body"])
                    picks.append({**r, "body": r["body"][:cap].strip()})
        if not picks:
            picks = [{**r, "body": r["body"][:25_000].strip()} for r in final_records[:6]]
        with args.sample_out.open("w", encoding="utf-8") as sf:
            for r in picks:
                sf.write(json.dumps(r, ensure_ascii=False) + "\n")
        s_chars = sum(len(r["body"]) for r in picks)
        print(f"Wrote {len(picks)} sample FOMC docs ({s_chars:,} chars, ~{int(s_chars / CHARS_PER_TOKEN):,} tok) -> {args.sample_out}", flush=True)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
