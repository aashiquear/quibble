"""Shared bits for the end-to-end checks.

    cargo run -p quibble-server &          # in another terminal
    pip install playwright && playwright install chromium
    python3 tests/e2e/studio.py

Set QUIBBLE_URL to test a different address and CHROME to use a specific browser binary.
"""
import os
from contextlib import contextmanager
from playwright.sync_api import sync_playwright

BASE = os.environ.get("QUIBBLE_URL", "http://127.0.0.1:4777")
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))


@contextmanager
def page(width=1200, height=900):
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=os.environ.get("CHROME") or None, args=["--no-sandbox"])
        pg = browser.new_page(viewport={"width": width, "height": height})
        errors = []
        # the UI probes for an optional WASM build of the core; a 404 for it is expected
        pg.on("console", lambda m: errors.append(m.text) if m.type == "error" and "404" not in m.text else None)
        pg.on("pageerror", lambda e: errors.append("PAGEERROR " + str(e)))
        yield pg, errors
        browser.close()


def check(name, condition, detail=""):
    print(("PASS  " if condition else "FAIL  ") + name + (f"  — {detail}" if detail and not condition else ""))
    if not condition:
        check.failed = True


check.failed = False


def finish(errors):
    check("no console errors", not errors, str(errors))
    raise SystemExit(1 if check.failed else 0)
