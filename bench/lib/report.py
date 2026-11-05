#!/usr/bin/env python3
"""Turn a bench results .jsonl into a markdown summary table."""
import json
import sys


def _tools(by_name):
    items = sorted(by_name.items(), key=lambda kv: -kv[1])
    return ", ".join(f"{n.replace('mcp__gui-ssh__', '')} {c}" for n, c in items) or "-"


def render(records):
    agent = [r for r in records if r.get("mode") == "agent"]
    dry = [r for r in records if r.get("mode") == "dry-run"]
    out = []
    if agent:
        first = agent[0]
        passed = sum(1 for r in agent if r["passed"])
        out.append(f"## Run {first['run_id']} ({first.get('label') or 'unlabelled'})")
        out.append("")
        out.append(f"Model `{first['model']}`, SSH shell {'allowed' if first['ssh_shell'] else 'not allowed'}, "
                   f"host `{first['host']}`. Pass rate {passed}/{len(agent)}.")
        out.append("")
        out.append("| Task | Result | Wall s | Tool calls | Tools | Turns | Cost USD | Notes |")
        out.append("|---|---|---|---|---|---|---|---|")
        for r in agent:
            notes = []
            if r.get("timed_out"):
                notes.append("timed out")
            if r.get("tool_errors"):
                notes.append(f"{r['tool_errors']} tool errors")
            if r.get("restore_drift"):
                notes.append("restore drift")
            if not r.get("restore_ok", True):
                notes.append("RESTORE FAILED")
            cost = r.get("cost_usd")
            out.append(f"| {r['task']} | {'pass' if r['passed'] else 'FAIL'} | {r['wall_s']:.0f} | "
                       f"{r.get('tool_calls', 0)} | {_tools(r.get('tool_calls_by_name', {}))} | "
                       f"{r.get('turns') if r.get('turns') is not None else '-'} | "
                       f"{'-' if cost is None else format(cost, '.2f')} | {', '.join(notes) or '-'} |")
        out.append("")
    if dry:
        out.append(f"## Dry run {dry[0]['run_id']}")
        out.append("")
        out.append("| Task | Reset | Check before | Solve | Check after | Restore | Drift | OK |")
        out.append("|---|---|---|---|---|---|---|---|")
        for r in dry:
            yn = lambda b: "yes" if b else "NO"
            out.append(f"| {r['task']} | {yn(r['reset_ok'])} | {r['pre_check']} | {r['solve']} | "
                       f"{r['post_check']} | {yn(r['restore_ok'])} | {'DRIFT' if r['restore_drift'] else 'none'} | "
                       f"{'ok' if r['ok'] else 'FAIL'} |")
        out.append("")
    return "\n".join(out)


def main():
    records = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]
    print(render(records))


if __name__ == "__main__":
    main()
