"""Write / Check / Ideas / Settings in the shared UI, against quibble-server."""
from common import BASE, page, check, finish

with page() as (pg, errors):
    pg.goto(BASE + "/#check", wait_until="domcontentloaded")
    pg.wait_for_selector("#c-editor")
    pg.click("#c-editor")
    pg.keyboard.type("i think you should of recieve teh the package , in order to be happy. Thanks so much!")
    pg.wait_for_function("document.querySelectorAll('#c-issues .issue').length > 0", timeout=8000)
    pg.wait_for_timeout(600)
    check("issues are listed", pg.locator("#c-issues .issue").count() == 6, pg.inner_text("#c-counts"))
    kinds = pg.evaluate("[...CSS.highlights.keys()].length")
    check("underlines are painted", kinds >= 3, str(kinds))

    pg.locator("#c-issues .issue").first.click()
    pg.wait_for_timeout(300)
    check("suggestion card opens", "always capitalised" in pg.inner_text(".q-card"))
    pg.locator(".q-card .fix").first.click()
    pg.wait_for_timeout(900)
    check("single fix applies", pg.inner_text("#c-editor").startswith("I think"))

    pg.click("#c-fix-all")
    pg.wait_for_timeout(2500)
    fixed = pg.inner_text("#c-editor")
    check("fix all", fixed == "I think you should have receive the package, to be happy. Thanks so much!", fixed)
    check("score recovers", pg.inner_text("#c-score") == "100", pg.inner_text("#c-score"))
    pg.keyboard.press("Control+z")
    pg.wait_for_timeout(600)
    check("undo restores text", pg.inner_text("#c-editor") != fixed)

    pg.click('.tabs [data-tab="ideas"]')
    pg.fill("#i-topic", "beekeeping")
    pg.click("#i-go")
    pg.wait_for_timeout(600)
    check("offline ideas appear without a model", pg.locator("#i-list .card").count() == 6)

    pg.click('.tabs [data-tab="settings"]')
    pg.fill("#s-ram", "16")
    pg.click("#s-recommend")
    pg.wait_for_timeout(1500)
    check("model recommendation", "gemma4:12b" in pg.inner_text("#s-reco"), pg.inner_text("#s-reco")[:200])

    pg.click('.tabs [data-tab="help"]')
    pg.wait_for_timeout(400)
    check("help topics", pg.locator("details.help").count() >= 8)
    finish(errors)
