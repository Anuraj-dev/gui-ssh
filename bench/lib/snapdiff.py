#!/usr/bin/env python3
"""Show which snapshot records differ between two snapshot files (paths decoded, contents elided)."""
import base64
import sys


def label(line):
    parts = line.split("|")
    out = [parts[0]]
    for p in parts[1:3]:
        try:
            out.append(base64.b64decode(p, validate=True).decode("utf-8", "replace"))
        except Exception:
            out.append(p)
    return " ".join(out)


def main():
    a, b = ([l.rstrip("\n") for l in open(f)] for f in sys.argv[1:3])
    for line in sorted(set(a) - set(b)):
        print("  original only:", label(line))
    for line in sorted(set(b) - set(a)):
        print("  now only:     ", label(line))


if __name__ == "__main__":
    main()
