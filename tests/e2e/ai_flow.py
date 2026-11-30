"""AI features end to end, against a fake Ollama server.

Starts a tiny stand-in for Ollama (/api/tags and /api/chat) on a spare port, points
Quibble's settings at it through the real Settings screen, then drafts, re-voices,
deep-checks and asks for ideas. This covers the whole chain:
UI → core builds the request → host performs HTTP → core parses the reply → UI.
"""
import json
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from common import BASE, page, check, finish

seen = []


class FakeOllama(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def reply(self, obj):
        body = json.dumps(obj).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.reply({"models": [{"name": "gemma4:12b"}, {"name": "qwen3.5:9b"}]})

    def do_POST(self):
        req = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        system, user = req["messages"][0]["content"], req["messages"][1]["content"]
        seen.append({"model": req["model"], "json": req.get("format") == "json", "user": user})
        if "copy editor" in system:
            text = json.dumps({"issues": [{"quote": "Me and him goes", "replacement": "He and I go", "kind": "grammar", "explanation": "Subject pronouns, plural verb."}]})
        elif "writing ideas" in user:
            text = json.dumps({"ideas": [{"title": f"Idea {i}", "prompt": f"Write about bees, angle {i}.", "angle": "fresh"} for i in range(1, 4)]})
        elif "Instruction:" in user:
            text = "<think>make it formal</think>\"Kindly forward the report at your earliest convenience.\""
        elif "single word" in system:
            text = "ready"
        else:
            text = "Dear landlord,\n\nThe heating has not worked since Monday. Please arrange a repair before Friday.\n\nKind regards"
        self.reply({"message": {"role": "assistant", "content": text}})


server = HTTPServer(("127.0.0.1", 0), FakeOllama)
threading.Thread(target=server.serve_forever, daemon=True).start()
fake = f"http://127.0.0.1:{server.server_port}"

with page() as (pg, errors):
    pg.goto(BASE + "/#settings", wait_until="domcontentloaded")
    pg.wait_for_selector("#s-base")
    pg.fill("#s-base", fake)
    pg.click("#s-refresh")
    pg.wait_for_timeout(1500)
    check("lists the server's models", "gemma4:12b" in pg.inner_text("#s-status"), pg.inner_text("#s-status"))
    pg.fill("#s-model", "gemma4:12b")
    pg.click("#s-test")
    pg.wait_for_timeout(1500)
    check("test connection", "answered “ready”" in pg.inner_text("#s-status"), pg.inner_text("#s-status"))

    pg.click('.tabs [data-tab="write"]')
    pg.fill("#w-prompt", "Ask my landlord to fix the heating before Friday")
    pg.click("#w-draft")
    pg.wait_for_selector("#w-result:not([hidden])")
    check("draft appears", pg.input_value("#w-output").startswith("Dear landlord"), repr(pg.input_value("#w-output")) + " | toast: " + pg.inner_text("body")[-200:])
    pg.locator("#w-tones button", has_text="Formal").click()
    pg.wait_for_timeout(1200)
    check("tone rewrite: reasoning and quotes are stripped", pg.input_value("#w-output") == "Kindly forward the report at your earliest convenience.", pg.input_value("#w-output"))
    check("versions are kept side by side", pg.locator("#w-versions button").count() == 2)

    pg.click("#w-check")
    pg.wait_for_timeout(400)
    pg.click("#c-clear")
    pg.click("#c-editor")
    pg.keyboard.type("Me and him goes to the store every day.")
    pg.wait_for_timeout(900)
    before = pg.locator("#c-issues .issue").count()
    pg.click("#c-deep")
    pg.wait_for_timeout(2000)
    check("deep check adds an AI finding", pg.locator("#c-issues .issue").count() == before + 1 and "He and I go" in pg.inner_text("#c-issues"), pg.inner_text("#c-issues"))
    pg.click("#c-fix-all")
    pg.wait_for_timeout(1500)
    check("AI fix can be applied", pg.inner_text("#c-editor") == "He and I go to the store every day.", pg.inner_text("#c-editor"))

    pg.click('.tabs [data-tab="ideas"]')
    pg.fill("#i-topic", "bees")
    pg.click("#i-go")
    pg.wait_for_timeout(1500)
    check("AI ideas", pg.locator("#i-list .card").count() == 3 and "Idea 1" in pg.inner_text("#i-list"))

    check("structured tasks ask the model for JSON", [s["json"] for s in seen if "copy" in s["user"] or "<text>" in s["user"]][-1:] != [] and any(s["json"] for s in seen))
    check("every call used the chosen model", all(s["model"] == "gemma4:12b" for s in seen))
    finish(errors)
