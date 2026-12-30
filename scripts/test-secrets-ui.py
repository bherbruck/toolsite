"""Offline browser checks. Run with Python Playwright and a Chromium installation."""
import html
import json
import re
from pathlib import Path
from shutil import which

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[1]
CSS = (ROOT / "src/ui.rs").read_text().split('pub const STYLE: &str = r#"', 1)[1].split('"#;', 1)[0]
TEMPLATE = (ROOT / "templates/secrets.html").read_text()
URL = "https://tools.example.test/admin/apps/sample/secrets"


def exercise(page):
    data = {"API": 'a=b#c \n"quoted"\\', "OLD": "kept", "EMPTY": "", "__proto__": "ok",
            "LINES": "line\r\nline\n", "SPACES": " a\tb ", "SECRET": "</textarea>🔑"}
    calls, errors = [], []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("console", lambda msg: errors.append(msg.text) if msg.type != "error" else None)

    def serve(route):
        request = route.request
        assert request.url == URL
        if request.method == "GET":
            names = html.escape(json.dumps(sorted(data)))
            return route.fulfill(content_type="text/html; charset=utf-8", body=f"""<!doctype html>
            <meta name="viewport" content="width=device-width,initial-scale=1"><style>{CSS}</style>
            <main class="main"><div id="secrets" data-app="sample" data-revision="0"
              data-token="example" data-names="{names}">{TEMPLATE}</div></main>""")
        assert request.method == "POST" and request.headers["x-toolsite-form"] == "example"
        payload = request.post_data_json
        assert payload["revision"] == str(sum(c["action"] == "save" for c in calls))
        calls.append(payload)
        if payload["action"] == "reveal_all":
            return route.fulfill(json={"values": data, "revision": payload["revision"], "names": sorted(data)})
        if payload["action"] == "reveal":
            name = payload["name"]
            return route.fulfill(json={"values": {name: data[name]}, "revision": payload["revision"], "names": sorted(data)})
        assert payload["action"] == "save"
        if "STALE" in payload["changes"]:
            return route.fulfill(status=409, json={"error": "redacted"})
        for name, value in payload["changes"].items():
            if value is None:
                del data[name]
            else:
                data[name] = value
        return route.fulfill(json={"revision": str(sum(c["action"] == "save" for c in calls)), "names": sorted(data)})

    page.route("**/*", serve)
    page.set_default_timeout(7000)
    page.goto(URL)
    expect(page.locator(".mask").first).to_have_text("••••••")

    def click(name):
        page.get_by_role("button", name=name, exact=True).click()

    def fits():
        assert page.evaluate("""() => [document.documentElement,...document.querySelectorAll('dialog[open]')]
            .every(node => node.scrollWidth <= node.clientWidth)""")

    def save():
        click("Review changes")
        click("Save changes")
        expect(page.get_by_role("dialog")).not_to_be_visible()
        expect(editor).to_have_value("")

    editor = page.locator("textarea")
    fmt = page.get_by_role("combobox")
    status = page.locator("#secret-status")
    fits()
    assert not calls and data["API"] not in page.content()
    click("Reveal LINES")
    expect(editor).to_have_value(json.dumps(data["LINES"]))
    page.keyboard.press("Escape")
    expect(editor).to_have_value("")
    click("Add secret")
    page.locator("#secret-name").fill("NEW")
    editor.fill("value")
    save()
    click("Replace NEW")
    expect(editor).to_have_value("")
    editor.fill("new value")
    save()
    assert data["NEW"] == "new value"
    click("Delete NEW")
    click("Cancel")
    assert "NEW" in data
    click("Delete NEW")
    click("Delete secret")
    expect(page.get_by_role("dialog")).not_to_be_visible()
    assert "NEW" not in data

    click("Bulk edit")
    fits()
    click("Reveal all")
    expect(editor).to_have_value(re.compile("API="))
    fmt.select_option("json")
    assert json.loads(editor.input_value()) == data
    fmt.select_option("env")
    fmt.select_option("json")
    assert json.loads(editor.input_value()) == data
    editor.fill('{"API":"a","\\u0041PI":"b"}')
    click("Review changes")
    expect(status).to_contain_text("more than once")
    editor.fill('{"API": "x"}')
    click("Review changes")
    expect(page.locator("#secret-diff li")).to_have_count(1)
    click("Back")
    save()
    assert data["API"] == "x" and "OLD" in data

    click("Bulk edit")
    editor.fill("X=x\nX=y")
    click("Review changes")
    expect(status).to_contain_text("Duplicate")
    editor.fill('A="private text')
    fmt.select_option("json")
    expect(fmt).to_have_value("env")
    expect(status).to_contain_text("Unclosed quote")
    expect(status).not_to_contain_text("private text")
    editor.fill("export A='literal\\n'\nB=\"line\nline\"\nC=a=b#c # test\nD=\n")
    page.get_by_role("checkbox").check()
    click("Review changes")
    fits()
    click("Save and delete " + str(len(data)))
    expect(page.get_by_role("dialog")).not_to_be_visible()
    assert data == {"A": "literal\\n", "B": "line\nline", "C": "a=b#c", "D": ""}
    click("Bulk edit")
    editor.fill("STALE=x")
    click("Review changes")
    click("Save changes")
    expect(status).to_contain_text("Reload")
    click("Cancel")
    expect(editor).to_have_value("")
    assert not errors, errors


with sync_playwright() as playwright:
    browser = playwright.chromium.launch(executable_path=which("chromium"))
    for width, theme in [(1280, "light"), (320, "dark")]:
        tab = browser.new_page(viewport={"width": width, "height": 760}, color_scheme=theme)
        exercise(tab)
        tab.close()
        print(f"Secrets editor passed at {width}px ({theme}).")
    browser.close()
