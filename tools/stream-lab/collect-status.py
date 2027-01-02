#!/usr/bin/env python3
"""1 Hz `leftcar-cli status` snapshots as stream-gate JSONL.

collect-status.py --cli PATH --token-file PATH --port-file PATH --log PATH
                  [--interval 1.0] [--duration SECONDS]
"""
import argparse
import json
import signal
import subprocess
import time


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--token-file", required=True)
    parser.add_argument("--port-file", required=True)
    parser.add_argument("--log", required=True)
    parser.add_argument("--interval", type=float, default=1.0)
    parser.add_argument("--duration", type=float)
    args = parser.parse_args()
    stopped = False

    def stop(_signal, _frame):
        nonlocal stopped
        stopped = True

    signal.signal(signal.SIGINT, stop)
    signal.signal(signal.SIGTERM, stop)
    deadline = time.monotonic() + args.duration if args.duration else None
    command = [args.cli, "--json", "--token-file", args.token_file, "--port-file", args.port_file, "status"]
    with open(args.log, "w") as log:
        while not stopped and (deadline is None or time.monotonic() < deadline):
            started = time.monotonic()
            record = {"time": time.time(), "monotonicTime": started, "sessions": []}
            try:
                result = subprocess.run(command, capture_output=True, text=True, timeout=3)
                if result.returncode != 0:
                    raise RuntimeError(result.stderr.strip()[:200] or f"exit {result.returncode}")
                status = json.loads(result.stdout)
                record["sessions"] = status.get("status", {}).get("sessions", [])
                record["controlPort"] = status.get("controlPort")
            except (OSError, RuntimeError, ValueError, subprocess.TimeoutExpired) as error:
                record["pollError"] = type(error).__name__
                record["pollErrorDetail"] = str(error)[:200]
            log.write(json.dumps(record, ensure_ascii=False) + "\n")
            log.flush()
            time.sleep(max(0.0, args.interval - (time.monotonic() - started)))


if __name__ == "__main__":
    main()
