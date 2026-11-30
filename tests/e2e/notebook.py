"""Notebook: ruled-paper alignment, drawing, stickies, stickers, maths, pages, persistence."""
from common import BASE, page, check, finish

# Measure where text baselines fall relative to the rules drawn behind them.
PROBE = """() => {
  const sheet = document.querySelector('#sheet'), ed = document.querySelector('#editor');
  const cs = getComputedStyle(sheet);
  const gap = parseFloat(cs.getPropertyValue('--gap')), pad = parseFloat(cs.getPropertyValue('--pad')), rule = parseFloat(cs.getPropertyValue('--rule'));
  const top = sheet.getBoundingClientRect().top;
  const rows = [...ed.querySelectorAll('p')].slice(0, 3).map((p) => {
    const s = document.createElement('span');
    s.style.cssText = 'display:inline-block;width:1px;height:0;vertical-align:baseline';
    p.prepend(s);
    const base = s.getBoundingClientRect().bottom - top;
    s.remove();
    const line = Math.round((base - pad) / gap - 0.5);
    return { below: pad + line * gap + rule - base, onGrid: p.getBoundingClientRect().height % gap };
  });
  return { gap, rows };
}"""

with page(1300, 950) as (pg, errors):
    pg.goto(BASE + "/notebook.html", wait_until="domcontentloaded")
    pg.wait_for_selector("#page-list li", timeout=10000)
    pg.wait_for_timeout(1500)
    check("starter notebook opens", pg.input_value("#page-title") == "Welcome")
    check("the deliberate typo is underlined", pg.evaluate("[...CSS.highlights.keys()].length") >= 1)

    for gap in (30, 22, 44):
        pg.evaluate("(g) => { const s = document.querySelector('#paper-gap'); s.value = g; s.dispatchEvent(new Event('input')); }", gap)
        pg.wait_for_timeout(500)
        m = pg.evaluate(PROBE)
        ok = m["gap"] == gap and all(0 <= r["below"] <= gap * 0.15 and r["onGrid"] == 0 for r in m["rows"])
        check(f"text sits on the rules at gap {gap}", ok, str(m))
    pg.evaluate("() => { const s = document.querySelector('#paper-gap'); s.value = 30; s.dispatchEvent(new Event('input')); }")
    pg.wait_for_timeout(400)

    pg.click('[data-mode="draw"]')
    box = pg.locator("#sheet").bounding_box()
    pg.mouse.move(box["x"] + 200, box["y"] + 500)
    pg.mouse.down()
    for i in range(30):
        pg.mouse.move(box["x"] + 200 + i * 10, box["y"] + 500 + (i % 6) * 8)
    pg.mouse.up()
    pg.click('[data-tool="highlighter"]')
    pg.mouse.move(box["x"] + 150, box["y"] + 150)
    pg.mouse.down()
    pg.mouse.move(box["x"] + 500, box["y"] + 150, steps=10)
    pg.mouse.up()

    pg.click('[data-mode="type"]')
    pg.click("#in-sticky")
    pg.keyboard.type("Buy more ink")
    pg.click("#in-sticker")
    pg.locator("dialog .grid-pick button").nth(2).click()
    pg.click("#editor p:last-child")
    pg.keyboard.press("End")
    pg.click("#in-math")
    pg.fill("dialog textarea", "\\frac{a}{b}=\\sqrt{x^2+y^2}")
    pg.click("dialog button.primary")
    pg.wait_for_timeout(300)
    check("sticky and sticker added", pg.locator(".item").count() == 2)
    check("maths rendered as MathML", pg.locator("#editor .q-math math").count() == 1)

    before = pg.locator(".item.sticky").bounding_box()
    pg.locator(".item.sticky .body").hover(position={"x": 6, "y": 6})
    grip = pg.locator(".item.sticky .grip").bounding_box()
    pg.mouse.move(grip["x"] + 20, grip["y"] + 10)
    pg.mouse.down()
    pg.mouse.move(grip["x"] + 220, grip["y"] + 160, steps=6)
    pg.mouse.up()
    after = pg.locator(".item.sticky").bounding_box()
    check("sticky note can be dragged", round(after["x"] - before["x"]) == 200 and round(after["y"] - before["y"]) == 150)

    pg.click("#page-add")
    pg.wait_for_timeout(500)
    pg.fill("#page-title", "Second page")
    pg.click("#editor")
    pg.keyboard.type("Their is alot to do, i think.")
    pg.wait_for_timeout(3000)
    check("second page is checked too", pg.evaluate("[...CSS.highlights.values()].reduce((n, h) => n + h.size, 0)") == 3)
    check("autosave ran", "✓" in pg.inner_text("#save-status"), pg.inner_text("#save-status"))

    pg.reload(wait_until="domcontentloaded")
    pg.wait_for_selector("#page-list li")
    pg.wait_for_timeout(1500)
    check("pages survive a reload", pg.locator("#page-list li").count() == 2)
    pg.locator("#page-list li button.entry").first.click()
    pg.wait_for_timeout(800)
    strokes = pg.evaluate("(async () => { const m = await import('/js/platform.js'); const idx = await m.kv.get('notebooks'); const nb = await m.kv.get('notebook:' + idx[0].id); return nb.sections[0].pages[0].strokes.map((s) => s.tool); })()")
    check("ink, items and maths survive a reload", strokes == ["pen", "highlighter"] and pg.locator(".item").count() == 2 and pg.locator("#editor .q-math math").count() == 1, str(strokes))

    md = pg.evaluate("(async () => { const m = await import('/js/platform.js'); const idx = await m.kv.get('notebooks'); const nb = await m.kv.get('notebook:' + idx[0].id); return m.core('notebook.to_markdown', { notebook: nb }); })()")
    check("markdown export", "## Chapter 1" in md and "### Second page" in md and "📌 Buy more ink" in md, md[:200])

    pg.set_viewport_size({"width": 380, "height": 760})
    pg.wait_for_timeout(600)
    check("narrow layout scales the ink layer", float(pg.evaluate("getComputedStyle(document.querySelector('#sheet')).getPropertyValue('--k')")) < 0.6)
    finish(errors)
