#!/usr/bin/env python3
"""Summarize a tools/stream-lab run.

summarize.py <run-dir>

Prints host and viewer telemetry per clip phase and round, counter deltas,
pacing deltas and gate verdicts; writes <run-dir>/summary.json.
"""
import json
import math
import sys
from pathlib import Path

TIMINGS = {"captureToEncodeUs": ("capture ms", 1000), "encodeOutputUs": ("encode ms", 1000), "sendBlockUs": ("send ms", 1000)}
SIZES = {"lastAuBytes": ("AU KB", 1024)}
RATES = {"fps": "host fps", "renderedFps": "viewer fps", "kbps": "kbps"}
COLUMNS = ["host fps", "viewer fps", "kbps", "capture ms", "encode ms", "send ms", "AU KB"]
COUNTERS = ["receiverFrameGaps", "recoveryKeyframes", "receiverIncompleteAus", "udpSendRetries", "udpSendFailures", "bitrateFloorCollapseCount"]
PHASES = ("A", "B", "warm")


def number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and value >= 0


def distribution(values):
    values = sorted(values)
    if not values:
        return None
    rank = lambda q: values[max(0, math.ceil(q * len(values)) - 1)]
    return {"n": len(values), "p50": rank(0.5), "p95": rank(0.95), "max": values[-1]}


def phase_of(record, meta):
    if not meta:
        return "all"
    elapsed = record["time"] - meta["mpvStart"]
    if elapsed < 2:
        return "warm"
    return "A" if elapsed % meta["clipSeconds"] < meta["phaseSeconds"] else "B"


def load_json(path):
    try:
        return json.loads(Path(path).read_text())
    except (OSError, ValueError):
        return None


def view_of(record):
    sessions = record.get("sessions") or []
    return sessions[0] if len(sessions) == 1 else None


def summarize_views(views):
    row = {"samples": len(views), "notRunning": sum(view.get("state") != "running" for view in views)}
    for key, (label, scale) in {**TIMINGS, **SIZES}.items():
        row[label] = distribution([view[key] / scale for view in views if number(view.get(key))])
    for key, label in RATES.items():
        row[label] = distribution([view[key] for view in views if number(view.get(key))])
    return row


def counter_deltas(views):
    deltas = {}
    for key in COUNTERS:
        values = [view.get(key) for view in views if number(view.get(key))]
        steady = len(values) > 1 and all(b >= a for a, b in zip(values, values[1:]))
        deltas[key] = values[-1] - values[0] if steady else None
    return deltas


def pacing_delta(start, end):
    if not start or not end:
        return None
    elapsed = end["elapsed_us"] - start["elapsed_us"]
    if elapsed <= 0:
        return None
    first, last = start["metrics"], end["metrics"]
    seconds = elapsed / 1e6
    return {
        "ausPerSecond": (last["completed_aus"] - first["completed_aus"]) / seconds,
        "pacedShare": (last["paced_delay_us"] - first["paced_delay_us"]) / elapsed,
        "burstsPerSecond": (last["bursts"] - first["bursts"]) / seconds,
        "newMaxAuDrainMs": last["max_au_drain_us"] / 1000 if last["max_au_drain_us"] > first["max_au_drain_us"] else None,
        "submissionFailures": last["submission_failures"] - first["submission_failures"],
        "deadlineExtensions": last["deadline_extensions"] - first["deadline_extensions"],
    }


def summarize_round(stem):
    records = [json.loads(line) for line in Path(f"{stem}.status.jsonl").read_text().splitlines() if line.strip()]
    meta = load_json(f"{stem}.meta.json")
    views = [(record, view_of(record)) for record in records]
    present = [(record, view) for record, view in views if view]
    phases = {phase: summarize_views([view for record, view in present if phase_of(record, meta) == phase]) for phase in PHASES}
    return {
        "round": meta["round"] if meta else Path(stem).name,
        "phases": phases,
        "counterDeltas": counter_deltas([view for _, view in present]),
        "pacing": pacing_delta(load_json(f"{stem}.pacing.start.json"), load_json(f"{stem}.pacing.end.json")),
        "gate": load_json(f"{stem}.gate.json"),
        "pollErrors": sum("pollError" in record for record in records),
        "missingSession": sum(1 for _, view in views if view is None),
    }


def pairs(value):
    return f"{value['p50']:.1f}/{value['p95']:.1f}" if value else "-"


def print_row(label, row):
    cells = [pairs(row.get(column)) for column in COLUMNS]
    print(f"{label:10} {row['samples'] - row['notRunning']:4}/{row['samples']:<4} " + " ".join(f"{cell:>11}" for cell in cells))


def gate_names(gate, verdict):
    return ",".join(item["name"] for item in gate.get("gates", []) if item["verdict"] == verdict) or "-"


def main():
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    run_dir = Path(sys.argv[1])
    stems = sorted(str(path)[: -len(".status.jsonl")] for path in run_dir.glob("round-*.status.jsonl"))
    if not stems:
        print(f"no round-*.status.jsonl in {run_dir}", file=sys.stderr)
        return 1
    rounds = [summarize_round(stem) for stem in stems]
    print("phase       running     " + " ".join(f"{column:>11}" for column in COLUMNS) + "   (p50/p95 of 1 Hz snapshots)")
    pooled = {"A": [], "B": []}
    for result in rounds:
        for phase in ("A", "B"):
            if result["phases"][phase]["samples"]:
                print_row(f"r{result['round']} {phase}", result["phases"][phase])
        deltas, pacing, gate = result["counterDeltas"], result["pacing"] or {}, result["gate"] or {}
        share, drain, aus = pacing.get("pacedShare"), pacing.get("newMaxAuDrainMs"), pacing.get("ausPerSecond")
        print(f"   gaps={deltas['receiverFrameGaps']} idr={deltas['recoveryKeyframes']} incomplete={deltas['receiverIncompleteAus']} "
              f"nack={deltas['udpSendRetries']} sendFail={deltas['udpSendFailures']} floor={deltas['bitrateFloorCollapseCount']}"
              f" | au/s={f'{aus:.1f}' if aus is not None else '-'} pacedShare={f'{share:.1%}' if share is not None else '-'}"
              f" newMaxDrainMs={f'{drain:.1f}' if drain is not None else '-'}"
              f" | gate={gate.get('verdict', '-')} fail={gate_names(gate, 'FAIL')} unknown={gate_names(gate, 'UNKNOWN')}"
              f" | pollErrors={result['pollErrors']} missingSession={result['missingSession']}")
    print()
    for stem in stems:
        meta = load_json(f"{stem}.meta.json")
        for line in Path(f"{stem}.status.jsonl").read_text().splitlines():
            if not line.strip():
                continue
            record = json.loads(line)
            view = view_of(record)
            if view and phase_of(record, meta) in pooled:
                pooled[phase_of(record, meta)].append(view)
    for phase, views in pooled.items():
        if views:
            print_row(f"all {phase}", summarize_views(views))
    summary = {"schema": 1, "columns": COLUMNS, "rounds": rounds, "pooled": {phase: summarize_views(views) for phase, views in pooled.items() if views}}
    (run_dir / "summary.json").write_text(json.dumps(summary, indent=2, allow_nan=False) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
