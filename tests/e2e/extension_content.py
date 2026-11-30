"""The extension's content script, in a harness page with chrome.* stubbed.

The stub routes core calls to quibble-server (/rpc) and fakes the AI replies, so this
exercises the real content.js and content.css without packaging the extension.
"""
import os
from common import BASE, ROOT, page, check, finish

HTML = """<!doctype html><meta charset=utf-8><body style="font:16px sans-serif;padding:30px">
<textarea id=ta style="width:520px;height:120px;font:15px/1.5 Georgia;padding:10px"></textarea><br><br>
<input id=inp type=text style="width:420px;font:14px Arial;padding:6px"><br><br>
<div id=ce contenteditable style="width:520px;min-height:80px;border:1px solid #999;padding:10px;font:15px/1.6 Arial"><p>Hello</p></div>
<input id=pw type=password><input id=card name=cardnumber type=text style="width:300px">
</body>"""

STUB = """
window.chrome = {
  runtime: { id: 'test', lastError: null, getURL: () => '/assets/quibble.svg',
    sendMessage(msg, cb) {
      (async () => {
        if (msg.type === 'core') return (await fetch('/rpc', { method: 'POST', body: JSON.stringify({ method: msg.method, params: msg.params }) })).json();
        if (msg.type === 'ai') {
          window.__ai = msg;
          if (msg.task === 'rewrite') return { ok: { text: 'I would be grateful if you could send the report.' } };
          if (msg.task === 'proofread') return { ok: { issues: [{ start: 0, end: 5, kind: 'grammar', rule: 'ai', message: 'Greeting', replacements: ['Hi'], text: msg.params.text.slice(0, 5), source: 'ai' }] } };
        }
        (window.__msgs ||= []).push(msg.type);
        return { ok: null };
      })().then((r) => cb && cb(r));
    } },
  storage: { local: { get: (k, cb) => cb({ settings: window.__settings || {} }), set: (v) => { window.__settings = v.settings; } }, onChanged: { addListener() {} } },
};
"""

HL = "[...CSS.highlights.entries()].map(([k, h]) => k + ':' + h.size).sort().join(' ')"
UI = "document.querySelector('quibble-ui').shadowRoot"

with page(900, 800) as (pg, errors):
    pg.route("**/__harness.html", lambda r: r.fulfill(body=HTML, content_type="text/html"))
    pg.add_init_script(STUB)
    pg.goto(BASE + "/__harness.html", wait_until="domcontentloaded")
    pg.add_style_tag(path=os.path.join(ROOT, "extension", "content.css"))
    pg.add_script_tag(path=os.path.join(ROOT, "extension", "content.js"))

    # ── textarea
    pg.click("#ta")
    pg.keyboard.type("i recieve teh report , and its a mess. Send me the the file.")
    pg.wait_for_timeout(1200)
    check("textarea: issues found", pg.evaluate(HL) == "quibble-grammar:3 quibble-punctuation:1 quibble-spelling:2", pg.evaluate(HL))
    check("badge shows the count", pg.evaluate(f"{UI}.getElementById('badge').textContent") == "6")
    drift = pg.evaluate("(() => { const m = document.querySelector('quibble-mirror').getBoundingClientRect(), f = document.querySelector('#ta').getBoundingClientRect(); return [m.left - f.left, m.top - f.top, m.width - f.width, m.height - f.height]; })()")
    check("mirror sits exactly over the field", drift == [0, 0, 0, 0], str(drift))

    pg.evaluate("(() => { const t = document.querySelector('#ta'); t.setSelectionRange(4, 4); t.dispatchEvent(new MouseEvent('click', { bubbles: true })); })()")
    pg.wait_for_timeout(300)
    check("card for the word under the caret", "recieve" in pg.evaluate(f"{UI}.getElementById('card').innerText"))
    pg.evaluate(f"{UI}.querySelector('#card button.fix').click()")
    pg.wait_for_timeout(900)
    check("fix is applied", pg.input_value("#ta").startswith("i receive teh"))

    pg.evaluate(f"{UI}.getElementById('badge').click()")
    pg.wait_for_timeout(900)
    check("score panel opens", "suggestions" in pg.evaluate(f"{UI}.getElementById('panel').innerText"))
    pg.evaluate(f"[...{UI}.querySelectorAll('#panel button')].find((b) => b.textContent === 'Fix all').click()")
    pg.wait_for_timeout(2500)
    check("fix all", pg.input_value("#ta") == "I receive the report, and it's a mess. Send me the file.", pg.input_value("#ta"))

    # ── selection → rewrite
    pg.fill("#ta", "send me the report now. Thanks.")
    pg.evaluate("(() => { const t = document.querySelector('#ta'); t.focus(); t.setSelectionRange(0, 23); document.dispatchEvent(new Event('selectionchange')); })()")
    pg.wait_for_timeout(700)
    check("rewrite bubble appears on selection", pg.evaluate(f"!{UI}.getElementById('bubble').hidden"))
    pg.evaluate(f"{UI}.getElementById('bubble').click()")
    pg.wait_for_timeout(500)
    check("twelve tones offered", pg.evaluate(f"{UI}.querySelectorAll('#result .tones button').length") == 12)
    pg.evaluate(f"{UI}.querySelector('#result .tones button:nth-child(2)').click()")
    pg.wait_for_timeout(500)
    check("only the selection is sent to the model", pg.evaluate("window.__ai.params.text") == "send me the report now." and pg.evaluate("window.__ai.params.tone") == "formal")
    pg.evaluate(f"{UI}.querySelector('#result button.p').click()")
    pg.wait_for_timeout(500)
    check("rewrite replaces the selection only", pg.input_value("#ta") == "I would be grateful if you could send the report. Thanks.", pg.input_value("#ta"))

    # ── contenteditable
    pg.click("#ce")
    pg.keyboard.press("End")
    pg.keyboard.type(" wrold, their is alot to do.")
    pg.keyboard.press("Enter")
    pg.keyboard.type("Second paragraf here.")
    pg.wait_for_timeout(1200)
    check("contenteditable: issues across paragraphs", pg.evaluate(HL) == "quibble-grammar:1 quibble-spelling:3", pg.evaluate(HL))
    check("no mirror for contenteditable", pg.evaluate("!document.querySelector('quibble-mirror')"))
    check("page DOM is untouched", pg.evaluate("document.querySelector('#ce').querySelectorAll('span, mark, quibble-mirror').length") == 0)
    pg.evaluate("(() => { const t = document.querySelector('#ce p').firstChild; const r = document.createRange(); r.setStart(t, 8); r.collapse(true); const s = getSelection(); s.removeAllRanges(); s.addRange(r); document.querySelector('#ce').dispatchEvent(new MouseEvent('click', { bubbles: true })); })()")
    pg.wait_for_timeout(300)
    pg.evaluate(f"{UI}.querySelector('#card button.fix').click()")
    pg.wait_for_timeout(800)
    check("fix inside contenteditable", pg.inner_text("#ce").startswith("Hello world,"), pg.inner_text("#ce"))

    pg.evaluate(f"{UI}.getElementById('badge').click()")
    pg.wait_for_timeout(800)
    pg.evaluate(f"[...{UI}.querySelectorAll('#panel button')].find((b) => b.textContent.includes('Deep')).click()")
    pg.wait_for_timeout(1500)
    check("deep-check findings are merged in", "quibble-grammar:2" in pg.evaluate(HL), pg.evaluate(HL))

    # ── single-line input
    pg.click("#inp")
    pg.keyboard.type("Definately a typo")
    pg.wait_for_timeout(1000)
    check("input: checked", pg.evaluate(HL) == "quibble-spelling:1", pg.evaluate(HL))

    # ── things Quibble must never read
    for selector, label in (("#pw", "password field"), ("#card", "card-number field")):
        pg.click(selector)
        pg.keyboard.type("recieve")
        pg.wait_for_timeout(800)
        check(f"{label} is ignored", pg.evaluate(HL) == "" and pg.evaluate(f"{UI}.getElementById('badge').hidden"))
    finish(errors)
