#!/usr/bin/env python3
"""Checks the links of the user docs (T064): README.md, THIRD-PARTY-NOTICES.md and docs/*.md.

Every relative link must point to an existing file, and a `#fragment` to a heading of the target (GitHub's anchor rules).
External http(s) links are listed but not fetched; `--external` also requests each one (needs the network).

Usage: python3 -I scripts/check-links.py [--external] [FILE...]
"""
import argparse, glob, os, re, sys, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LINK = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
FENCE = re.compile(r"^(```+|~~~+)")


def strip_code(text):
    lines, fence = [], None
    for line in text.split("\n"):
        match = FENCE.match(line.strip())
        if fence:
            if match and match.group(1)[0] == fence[0] and len(match.group(1)) >= len(fence):
                fence = None
            lines.append("")
            continue
        if match:
            fence = match.group(1)
            lines.append("")
            continue
        lines.append(re.sub(r"`[^`]*`", "", line))
    return "\n".join(lines)


def anchors(path):
    found, counts = set(), {}
    for line in strip_code(open(path, encoding="utf-8").read()).split("\n"):
        heading = re.match(r"^#{1,6}\s+(.*?)\s*#*$", line)
        if not heading:
            continue
        slug = re.sub(r"[^\w\- ]", "", heading.group(1).strip().lower()).replace(" ", "-")
        count = counts.get(slug, 0)
        counts[slug] = count + 1
        found.add(slug if count == 0 else f"{slug}-{count}")
    return found


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--external", action="store_true")
    parser.add_argument("files", nargs="*")
    args = parser.parse_args()
    files = args.files or [os.path.join(ROOT, "README.md"), os.path.join(ROOT, "THIRD-PARTY-NOTICES.md")] + sorted(
        glob.glob(os.path.join(ROOT, "docs", "*.md")))
    errors, external, checked = [], set(), 0
    for path in files:
        text = strip_code(open(path, encoding="utf-8").read())
        for target in LINK.findall(text):
            checked += 1
            if re.match(r"^[a-z]+:", target):
                if target.startswith(("http://", "https://")):
                    external.add(target)
                continue
            file_part, _, fragment = target.partition("#")
            resolved = os.path.normpath(os.path.join(os.path.dirname(path), file_part)) if file_part else path
            name = os.path.relpath(path, ROOT)
            if not os.path.exists(resolved):
                errors.append(f"{name}: {target}: no such file")
            elif fragment and resolved.endswith(".md") and fragment not in anchors(resolved):
                errors.append(f"{name}: {target}: no heading #{fragment}")
    if args.external:
        for url in sorted(external):
            try:
                request = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "link-check"})
                urllib.request.urlopen(request, timeout=15)
            except Exception as err:
                errors.append(f"{url}: {err}")
    for error in errors:
        print(f"FAIL {error}")
    print(f"{checked} links in {len(files)} files, {len(external)} external"
          f"{' (fetched)' if args.external else ' (not fetched)'}: {'ok' if not errors else f'{len(errors)} broken'}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
