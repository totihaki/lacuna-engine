#!/usr/bin/env python3
"""
Standalone Reproducible Public-Domain Corpus Builder for `mimir-savant-bridge`.

Downloads verified public-domain texts from Archive.org / Project Gutenberg
and packs them into a normalized JSONL dossier (`doc_id`, `source`, `published_at`,
`doc_type`, `body`) ready for `--dry-run-tokens`, `corpus-run`, or `showcase`.

Usage:
  python3 scripts/build_public_corpus.py --target-tokens 1000000 --out data/public_1m.jsonl
  python3 scripts/build_public_corpus.py --target-tokens 3800000 --out data/public_3_8m.jsonl
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import urllib.request
from pathlib import Path

# Curated public-domain Archive.org text items spanning monetary, maritime, historical & scientific prose
PUBLIC_SEED_ITEMS = [
    ("richmond_niles_register_v1", "Niles Weekly Register Vol 1", "1812-01-01T00:00:00Z", "periodical", "https://www.gutenberg.org/cache/epub/147/pg147.txt"),
    ("wealth_of_nations", "Adam Smith - Wealth of Nations", "1776-03-09T00:00:00Z", "primary_treatise", "https://www.gutenberg.org/cache/epub/3300/pg3300.txt"),
    ("lombard_street", "Walter Bagehot - Lombard Street", "1873-01-01T00:00:00Z", "primary_treatise", "https://www.gutenberg.org/cache/epub/4359/pg4359.txt"),
    ("public_opinion_lippmann", "Walter Lippmann - Public Opinion", "1922-01-01T00:00:00Z", "primary_treatise", "https://www.gutenberg.org/cache/epub/6456/pg6456.txt"),
    ("federalist_papers", "The Federalist Papers", "1788-01-01T00:00:00Z", "statutory_debate", "https://www.gutenberg.org/cache/epub/1404/pg1404.txt"),
    ("origin_of_species", "Charles Darwin - Origin of Species", "1859-11-24T00:00:00Z", "primary_science", "https://www.gutenberg.org/cache/epub/1228/pg1228.txt"),
    ("principles_of_geology", "Charles Lyell - Elements of Geology", "1838-01-01T00:00:00Z", "primary_science", "https://www.gutenberg.org/cache/epub/33224/pg33224.txt"),
    ("economic_consequences", "J.M. Keynes - Economic Consequences of the Peace", "1919-01-01T00:00:00Z", "primary_treatise", "https://www.gutenberg.org/cache/epub/15776/pg15776.txt"),
    ("treatise_on_electricity", "J.C. Maxwell - Matter and Motion", "1877-01-01T00:00:00Z", "primary_science", "https://www.gutenberg.org/cache/epub/47989/pg47989.txt"),
    ("magna_carta_commentary", "William Stubbs - Select Charters", "1870-01-01T00:00:00Z", "statutory_debate", "https://www.gutenberg.org/cache/epub/45238/pg45238.txt"),
    ("extraordinary_delusions", "Charles Mackay - Extraordinary Popular Delusions", "1841-01-01T00:00:00Z", "primary_treatise", "https://www.gutenberg.org/cache/epub/24518/pg24518.txt"),
    ("crowd_le_bon", "Gustave Le Bon - The Crowd", "1895-01-01T00:00:00Z", "primary_treatise", "https://www.gutenberg.org/cache/epub/445/pg445.txt"),
]

SLICE_CHARS = 85_000


def fetch_text(url: str, cache_dir: Path, slug: str) -> str:
    cache_dir.mkdir(parents=True, exist_ok=True)
    cached = cache_dir / f"{slug}.txt"
    if cached.exists() and cached.stat().st_size > 10_000:
        return cached.read_text(encoding="utf-8", errors="replace")
    req = urllib.request.Request(url, headers={"User-Agent": "mimir-savant-bridge-corpus-builder/1.0"})
    with urllib.request.urlopen(req, timeout=60) as resp:
        text = resp.read().decode("utf-8", errors="replace")
    cached.write_text(text, encoding="utf-8")
    return text


def clean_gutenberg(text: str) -> str:
    start = re.search(r"\*\*\* START OF (?:THE|THIS) PROJECT GUTENBERG .*?\*\*\*", text, re.I)
    if start:
        text = text[start.end() :]
    end = re.search(r"\*\*\* END OF (?:THE|THIS) PROJECT GUTENBERG .*?\*\*\*", text, re.I)
    if end:
        text = text[: end.start()]
    return re.sub(r"\n{3,}", "\n\n", text).strip()


def main() -> int:
    ap = argparse.ArgumentParser(description="Build a reproducible public-domain JSONL corpus.")
    ap.add_argument("--target-tokens", type=int, default=3_600_000, help="Target token count (~3.15 chars/token)")
    ap.add_argument("--cache-dir", type=Path, default=Path("data/public_cache"))
    ap.add_argument("--out", type=Path, default=Path("data/public_corpus.jsonl"))
    args = ap.parse_args()

    target_chars = int(args.target_tokens * 3.15)
    docs: list[dict] = []
    manifest = []
    total_chars = 0
    seq = 1

    for slug, label, pub_date, dtype, url in PUBLIC_SEED_ITEMS:
        if total_chars >= target_chars:
            break
        try:
            raw = fetch_text(url, args.cache_dir, slug)
            cleaned = clean_gutenberg(raw)
        except Exception as exc:
            print(f"[WARN] Skipping {slug}: {exc}")
            continue
        sha = hashlib.sha256(cleaned.encode("utf-8")).hexdigest()[:16]
        manifest.append({"slug": slug, "source": label, "sha256_16": sha, "chars": len(cleaned), "url": url})
        parts = max(1, (len(cleaned) + SLICE_CHARS - 1) // SLICE_CHARS)
        for idx in range(parts):
            if total_chars >= target_chars:
                break
            seg = cleaned[idx * SLICE_CHARS : (idx + 1) * SLICE_CHARS].strip()
            if len(seg) < 1000:
                continue
            docs.append({
                "doc_id": f"PUB{seq:04d}",
                "source": f"{label} (Part {idx+1}/{parts})",
                "published_at": pub_date,
                "doc_type": dtype,
                "body": seg,
            })
            total_chars += len(seg)
            seq += 1

    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8") as fh:
        for d in docs:
            fh.write(json.dumps(d, ensure_ascii=False) + "\n")
    man_path = args.out.with_suffix(".manifest.json")
    man_path.write_text(json.dumps({"docs": len(docs), "chars": total_chars, "est_tokens": int(total_chars / 3.15), "sources": manifest}, indent=2), encoding="utf-8")
    print(f"Wrote {len(docs)} docs ({total_chars:,} chars, ~{int(total_chars / 3.15):,} tokens) to {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
