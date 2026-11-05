#!/usr/bin/env python3
"""Summarise a `claude -p --output-format stream-json --verbose` transcript.

Reads the stream on stdin, writes a sanitized copy (token redacted, image data dropped) to --out,
and prints one JSON object on stdout: tool calls by name, turns, cost, and the final result.
"""
import argparse
import json
import os
import sys


def _strip_images(node):
    """Replace base64 image payloads with a size marker so transcripts stay readable."""
    if isinstance(node, dict):
        if node.get("type") == "image" and isinstance(node.get("source"), dict):
            data = node["source"].get("data")
            if isinstance(data, str):
                node = {**node, "source": {**node["source"], "data": f"<omitted {len(data)} chars>"}}
        return {k: _strip_images(v) for k, v in node.items()}
    if isinstance(node, list):
        return [_strip_images(v) for v in node]
    return node


def _blocks(event):
    content = (event.get("message") or {}).get("content")
    return content if isinstance(content, list) else []


def summarize(events):
    """events: iterable of decoded stream-json objects -> summary dict."""
    calls = {}  # tool_use id -> name, in order of first sight
    errors = 0
    result = None
    model = None
    for ev in events:
        kind = ev.get("type")
        if kind == "system" and ev.get("subtype") == "init":
            model = ev.get("model")
        elif kind == "assistant":
            for block in _blocks(ev):
                if block.get("type") == "tool_use" and block.get("id") not in calls:
                    calls[block["id"]] = block.get("name", "?")
        elif kind == "user":
            for block in _blocks(ev):
                if block.get("type") == "tool_result" and block.get("is_error"):
                    errors += 1
        elif kind == "result":
            result = ev
    by_name = {}
    for name in calls.values():
        by_name[name] = by_name.get(name, 0) + 1
    usage = (result or {}).get("usage") or {}
    return {
        "model": model,
        "tool_calls": len(calls),
        "tool_calls_by_name": dict(sorted(by_name.items())),
        "tool_errors": errors,
        "result_present": result is not None,
        "result_subtype": (result or {}).get("subtype"),
        "is_error": (result or {}).get("is_error"),
        "turns": (result or {}).get("num_turns"),
        "cost_usd": (result or {}).get("total_cost_usd"),
        "agent_duration_ms": (result or {}).get("duration_ms"),
        "input_tokens": usage.get("input_tokens"),
        "output_tokens": usage.get("output_tokens"),
        "final_text": ((result or {}).get("result") or "")[:500],
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", help="write the sanitized transcript here")
    args = ap.parse_args()
    secret = os.environ.get("GUI_SSH_TOKEN") or None
    out = open(args.out, "w") if args.out else None
    events = []
    for raw in sys.stdin:
        if secret:
            raw = raw.replace(secret, "<redacted>")
        try:
            ev = json.loads(raw)
        except json.JSONDecodeError:
            continue
        events.append(ev)
        if out:
            out.write(json.dumps(_strip_images(ev)) + "\n")
    if out:
        out.close()
    json.dump(summarize(events), sys.stdout)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
