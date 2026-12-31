#!/usr/bin/env python3
"""Checks that every test cited as `path/to/file.rs → name`, `name` in a spec section is defined in that file.

Usage: python3 -I scripts/check-traceability.py SPEC_FILE HEADING_PREFIX
"""
import os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def section(text, prefix):
    lines = text.split("\n")
    start = next(i for i, line in enumerate(lines) if line.startswith(prefix))
    end = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("#")), len(lines))
    return "\n".join(lines[start:end])


def main():
    spec, prefix = sys.argv[1], sys.argv[2]
    body = section(open(spec, encoding="utf-8").read(), prefix)
    cited, missing, current = 0, [], None
    sources = {}
    for row in body.split("\n"):
        if not row.startswith("| ") or row.startswith("| ID") or row.startswith("|---"):
            continue
        current = None
        for token in re.findall(r"`([^`]+)`", row):
            if " → " in token:
                current, name = [part.strip() for part in token.split(" → ", 1)]
            elif current and re.fullmatch(r"[a-z0-9_]+", token):
                name = token
            else:
                continue
            path = os.path.join(ROOT, current)
            if path not in sources:
                sources[path] = open(path, encoding="utf-8").read() if os.path.isfile(path) else None
            source = sources[path]
            cited += 1
            if source is None or not re.search(rf"fn {re.escape(name)}\s*[(<]", source):
                missing.append(f"{current} → {name}")
    for item in missing:
        print("missing:", item)
    print(f"{cited} cited tests, {len(missing)} missing")
    return 1 if missing else 0


sys.exit(main())
