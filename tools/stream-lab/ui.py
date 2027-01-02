#!/usr/bin/env python3
"""Emulator UI over adb.

ui.py <serial> dump [REGEX]
ui.py <serial> tap REGEX
ui.py <serial> wait REGEX [--timeout SECONDS]
ui.py <serial> text STRING

REGEX matches "CLASS text='…' desc='…' click=…" lines from a fresh uiautomator
dump. Exit status: 0 matched or done, 1 no match or timeout, 2 usage, 3 the
dump itself failed. adb comes from $ADB or
$ANDROID_HOME/platform-tools/adb.
"""
import os
import pathlib
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

REMOTE = "/sdcard/leftcar-ui.xml"
DUMP_ATTEMPTS = 6


class DumpError(Exception):
    pass


def adb(serial, *args, timeout=20):
    binary = os.environ.get("ADB") or str(pathlib.Path(os.environ.get("ANDROID_HOME", str(pathlib.Path.home() / "Android/Sdk"))) / "platform-tools/adb")
    return subprocess.run([binary, "-s", serial, *args], capture_output=True, timeout=timeout, check=False)


def dump_root(serial, deadline):
    for _ in range(DUMP_ATTEMPTS):
        adb(serial, "shell", "rm", "-f", REMOTE)
        if b"dumped to" in adb(serial, "shell", "uiautomator", "dump", REMOTE).stdout:
            try:
                return ET.fromstring(adb(serial, "exec-out", "cat", REMOTE).stdout)
            except ET.ParseError:
                pass
        if deadline is not None and time.monotonic() >= deadline:
            break
        time.sleep(0.5)
    raise DumpError("uiautomator did not produce a fresh dump")


def nodes(serial, pattern, deadline=None):
    regex = re.compile(pattern) if pattern else None
    found = []
    for node in dump_root(serial, deadline).iter():
        text, desc = node.get("text") or "", node.get("content-desc") or ""
        label = f"{node.get('class', '').split('.')[-1]} text={text!r} desc={desc!r} click={node.get('clickable')}"
        if regex and not regex.search(label):
            continue
        x1, y1, x2, y2 = map(int, re.findall(r"-?\d+", node.get("bounds", "[0,0][0,0]")))
        found.append((label, (x1 + x2) // 2, (y1 + y2) // 2))
    return found


def report_dump_error(error):
    print(str(error), file=sys.stderr)
    return 3


def main():
    if len(sys.argv) < 3:
        print(__doc__, file=sys.stderr)
        return 2
    serial, command, *rest = sys.argv[1:]
    if command == "dump":
        try:
            found = nodes(serial, rest[0] if rest else None)
        except DumpError as error:
            return report_dump_error(error)
        for label, x, y in found:
            print(f"{label} center=({x},{y})")
        return 0
    if command == "tap":
        try:
            found = nodes(serial, rest[0])
        except DumpError as error:
            return report_dump_error(error)
        if not found:
            print(f"not found: {rest[0]}", file=sys.stderr)
            return 1
        adb(serial, "shell", "input", "tap", str(found[0][1]), str(found[0][2]))
        print(f"tap {found[0][0]} at ({found[0][1]},{found[0][2]})")
        return 0
    if command == "wait":
        timeout = 20.0
        if "--timeout" in rest:
            index = rest.index("--timeout")
            timeout = float(rest[index + 1])
            rest = rest[:index] + rest[index + 2:]
        deadline = time.monotonic() + timeout
        while True:
            try:
                found = nodes(serial, rest[0], deadline)
            except DumpError:
                if time.monotonic() >= deadline:
                    print(f"dump failed while waiting for: {rest[0]}", file=sys.stderr)
                    return 3
                time.sleep(0.5)
                continue
            if found:
                print(f"found {found[0][0]} at ({found[0][1]},{found[0][2]})")
                return 0
            if time.monotonic() >= deadline:
                print(f"timeout waiting for: {rest[0]}", file=sys.stderr)
                return 1
            time.sleep(0.5)
    if command == "text":
        adb(serial, "shell", "input", "text", rest[0])
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
