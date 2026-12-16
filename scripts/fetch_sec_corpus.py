#!/usr/bin/env python3
"""Fetch & pack public SEC EDGAR filings (10-K, 10-Q, 8-K + EX-99.1) for Lacuna.

Defaults to SVB Financial Group (CIK 0000719739, 2018-01-01 to 2023-03-31).
Uses Python 3 stdlib only. Requires no API key; uses a compliant SEC User-Agent
header and 0.16s throttling between requests.

Usage:
  python3 scripts/fetch_sec_corpus.py \
      --out /opt/mimir-dar/data/competition/sec_svb_3_6m.jsonl \
      --sample-out showcases/sec-disclosure-audit/sample_sec_svb.jsonl
"""

from __future__ import annotations

import argparse
import html
import json
import re
import time
import urllib.error
import urllib.request
from html.parser import HTMLParser
from pathlib import Path

USER_AGENT = "LacunaEngine/1.0 (contact@lacuna-engine.dev)"
CHARS_PER_TOKEN = 3.15


class EdgarTextExtractor(HTMLParser):
    """Strips scripts, styles, and hidden iXBRL blocks while preserving readable headings/paragraphs."""

    SKIP_TAGS = {"script", "style", "noscript", "ix:hidden", "ix:header", "head"}
    BLOCK_TAGS = {
        "p", "div", "br", "tr", "li", "h1", "h2", "h3", "h4", "h5", "h6",
        "table", "section", "article", "header", "footer", "blockquote",
    }

    def __init__(self) -> None:
        super().__init__(convert_charrefs=False)
        self.skip_stack: list[str] = []
        self.parts: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        t = tag.lower()
        if self.skip_stack:
            if t == self.skip_stack[-1]:
                self.skip_stack.append(t)
            return
        if t in self.SKIP_TAGS:
            self.skip_stack.append(t)
            return
        for k, v in attrs:
            if k.lower() == "style" and v and "display:none" in v.replace(" ", "").lower():
                self.skip_stack.append(t)
                return
        if t in self.BLOCK_TAGS:
            self.parts.append("\n")
        elif t in ("td", "th"):
            self.parts.append(" | ")

    def handle_endtag(self, tag: str) -> None:
        t = tag.lower()
        if self.skip_stack:
            if t == self.skip_stack[-1]:
                self.skip_stack.pop()
            return
        if t in self.BLOCK_TAGS:
            self.parts.append("\n")

    def handle_data(self, data: str) -> None:
        if not self.skip_stack and data:
            self.parts.append(data)

    def handle_entityref(self, name: str) -> None:
        if not self.skip_stack:
            self.parts.append(html.unescape(f"&{name};"))

    def handle_charref(self, name: str) -> None:
        if not self.skip_stack:
            self.parts.append(html.unescape(f"&#{name};"))

    def get_text(self) -> str:
        raw = "".join(self.parts)
        raw = raw.replace("\u00a0", " ").replace("\r", "\n")
        lines = [re.sub(r"[ \t]+", " ", ln).strip() for ln in raw.split("\n")]
        # Drop empty pipe-only table rows and collapse blank lines
        cleaned: list[str] = []
        blank = 0
        for ln in lines:
            if not ln or re.fullmatch(r"[|\-\s]+", ln):
                blank += 1
                if blank <= 1 and cleaned:
                    cleaned.append("")
                continue
            blank = 0
            cleaned.append(ln)
        return "\n".join(cleaned).strip()


def fetch_bytes(url: str, delay: float = 0.16) -> bytes:
    time.sleep(delay)
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=30) as resp:
        return resp.read()


def html_to_text(raw_bytes: bytes) -> str:
    raw = raw_bytes.decode("utf-8", errors="replace")
    if "<html" not in raw[:4000].lower() and "<document" not in raw[:4000].lower() and "<body" not in raw[:8000].lower():
        return re.sub(r"\n{3,}", "\n\n", raw).strip()
    extractor = EdgarTextExtractor()
    extractor.feed(raw)
    extractor.close()
    return extractor.get_text()


def trim_filing_intelligently(text: str, form: str, max_chars: int) -> str:
    """Keep high-signal sections (Risk Factors, MD&A, Financial Notes) when trimming huge 10-K/10-Q files."""
    if len(text) <= max_chars:
        return text
    if form == "10-K":
        # Skip repetitive cover-page/index preamble to prioritize Item 1A & Item 7
        m = re.search(r"(?i)\bitem\s+1a[\.\s:\-]+risk\s+factors", text)
        if m and m.start() > 15_000 and len(text) - m.start() > max_chars // 2:
            head = text[:8_000]
            body = text[m.start() : m.start() + (max_chars - 9_000)]
            return f"{head}\n\n[... Cover/TOC omitted; jumping to Item 1A Risk Factors & MD&A ...]\n\n{body}".strip()
    return text[:max_chars].strip()


def find_ex99_exhibits(cik_num: str, acc_no: str, primary_doc: str) -> list[str]:
    """Check EDGAR filing index.json for concise EX-99.1 / press release HTML documents on 8-K filings."""
    acc_clean = acc_no.replace("-", "")
    idx_url = f"https://www.sec.gov/Archives/edgar/data/{cik_num}/{acc_clean}/index.json"
    try:
        idx = json.loads(fetch_bytes(idx_url, delay=0.16))
    except Exception:
        return []
    exhibits: list[str] = []
    for item in idx.get("directory", {}).get("item", []):
        name = item.get("name", "")
        low = name.lower()
        if name == primary_doc or not low.endswith((".htm", ".html", ".txt")):
            continue
        if any(tok in low for tok in ("ex99", "ex-99", "99_1", "99-1", "press", "release")):
            size = int(item.get("size") or 0)
            if 500 < size < 400_000:
                exhibits.append(name)
    return exhibits[:2]


def main() -> int:
    ap = argparse.ArgumentParser(description="Fetch SEC EDGAR filings for Lacuna sec-disclosure-audit.")
    ap.add_argument("--cik", default="0000719739", help="10-digit SEC CIK (default: SVB Financial 0000719739)")
    ap.add_argument("--start-date", default="2018-01-01")
    ap.add_argument("--end-date", default="2023-03-31")
    ap.add_argument("--target-tokens", type=int, default=3_600_000)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--sample-out", type=Path, default=None)
    args = ap.parse_args()

    cik_padded = args.cik.zfill(10)
    cik_num = str(int(cik_padded))
    sub_url = f"https://data.sec.gov/submissions/CIK{cik_padded}.json"
    print(f"Fetching SEC submissions manifest: {sub_url}", flush=True)
    sub = json.loads(fetch_bytes(sub_url, delay=0.16))
    entity_name = sub.get("name", f"CIK_{cik_padded}")

    rec = sub["filings"]["recent"]
    candidates = []
    for i, form in enumerate(rec["form"]):
        dt = rec["filingDate"][i]
        if not (args.start_date <= dt <= args.end_date):
            continue
        if form not in ("10-K", "10-Q", "8-K", "DEF 14A"):
            continue
        candidates.append({
            "filing_date": dt,
            "form": form,
            "accession": rec["accessionNumber"][i],
            "primary_doc": rec["primaryDocument"][i],
            "desc": rec.get("primaryDocDescription", [""])[i] if i < len(rec.get("primaryDocDescription", [])) else "",
        })

    # Sort strictly chronologically ascending
    candidates.sort(key=lambda r: (r["filing_date"], r["form"], r["accession"]))
    print(f"Selected {len(candidates)} filings for {entity_name} ({args.start_date} .. {args.end_date})", flush=True)

    # Budget caps per filing type so the entire 2018..March 2023 timeline fits in ~3.5M-3.65M tokens
    target_chars = int(args.target_tokens * CHARS_PER_TOKEN)
    per_form_cap = {"10-K": 1_000_000, "10-Q": 450_000, "8-K": 180_000, "DEF 14A": 350_000}

    docs: list[dict] = []
    for idx, c in enumerate(candidates, 1):
        acc_clean = c["accession"].replace("-", "")
        url = f"https://www.sec.gov/Archives/edgar/data/{cik_num}/{acc_clean}/{c['primary_doc']}"
        try:
            raw = fetch_bytes(url, delay=0.16)
            text = html_to_text(raw)
        except Exception as e:
            print(f"  [WARN] skipped {c['filing_date']} {c['form']} ({url}): {e}", flush=True)
            continue

        if c["form"] == "8-K":
            for ex_name in find_ex99_exhibits(cik_num, c["accession"], c["primary_doc"]):
                ex_url = f"https://www.sec.gov/Archives/edgar/data/{cik_num}/{acc_clean}/{ex_name}"
                try:
                    ex_text = html_to_text(fetch_bytes(ex_url, delay=0.16))
                    if len(ex_text) > 200:
                        text = f"{text}\n\n--- EXHIBIT {ex_name} ---\n{ex_text}"
                except Exception:
                    pass

        text = trim_filing_intelligently(text, c["form"], per_form_cap[c["form"]])
        if len(text) < 250:
            continue

        docs.append({
            "form": c["form"],
            "filing_date": c["filing_date"],
            "source": f"SVB_{c['form']}_{c['filing_date']}",
            "published_at": f"{c['filing_date']}T00:00:00Z",
            "doc_type": f"sec_{c['form'].lower().replace('-', '')}",
            "body": text,
        })
        if idx % 10 == 0 or c["filing_date"] >= "2023-02-01":
            print(f"  [{idx}/{len(candidates)}] {c['filing_date']} {c['form']} -> {len(text):,} chars", flush=True)

    # If still over target_chars, shrink 10-K/10-Q caps proportionally while preserving all 2022-2023 8-Ks and Feb 2023 10-K
    total_chars = sum(len(d["body"]) for d in docs)
    if total_chars > target_chars:
        scale = (target_chars * 0.96) / total_chars
        for d in docs:
            if d["form"] in ("10-K", "10-Q") and not d["filing_date"].startswith("2023"):
                new_cap = max(80_000, int(len(d["body"]) * scale))
                d["body"] = trim_filing_intelligently(d["body"], d["form"], new_cap)

    # Final pass ensuring chronological order and strict target_chars ceiling
    final_records: list[dict] = []
    acc_chars = 0
    for i, d in enumerate(docs, 1):
        if acc_chars + len(d["body"]) > target_chars and final_records:
            remaining = target_chars - acc_chars
            if remaining < 4000:
                continue
            d["body"] = d["body"][:remaining].strip()
        final_records.append({
            "doc_id": f"S{i:04d}",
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
    print(
        f"Wrote {len(final_records)} filings ({acc_chars:,} chars, ~{est_tokens:,} est tokens @ 3.15 chars/tok) -> {args.out}",
        flush=True,
    )

    if args.sample_out:
        args.sample_out.parent.mkdir(parents=True, exist_ok=True)
        # Pick 4 representative filings spanning 2021 -> Mar 2023 (~40K tokens total)
        picks = []
        for target_prefix, target_type in [
            ("2021-", "sec_10k"),
            ("2022-", "sec_10q"),
            ("2023-02", "sec_10k"),
            ("2023-03", "sec_8k"),
        ]:
            for r in final_records:
                if r["published_at"].startswith(target_prefix) and r["doc_type"] == target_type:
                    picks.append({**r, "body": r["body"][:30_000].strip()})
                    break
        if not picks:
            picks = [{**r, "body": r["body"][:30_000].strip()} for r in final_records[:4]]
        with args.sample_out.open("w", encoding="utf-8") as sf:
            for r in picks:
                sf.write(json.dumps(r, ensure_ascii=False) + "\n")
        sample_chars = sum(len(r["body"]) for r in picks)
        print(f"Wrote {len(picks)} sample filings ({sample_chars:,} chars, ~{int(sample_chars/CHARS_PER_TOKEN):,} tok) -> {args.sample_out}", flush=True)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
