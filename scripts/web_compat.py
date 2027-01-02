"""Use the deployed shell, service worker and real local CBZ on loopback."""
import json
import shutil
import sys
import tempfile
import threading
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlsplit

from playwright.sync_api import expect, sync_playwright

OUT = Path("target/validation")


class Site(SimpleHTTPRequestHandler):
    def __init__(self, request, address, server):
        super().__init__(request, address, server, directory=server.site_root)

    def log_message(self, *args):
        pass

    def do_GET(self):
        if not self.server.offline:
            super().do_GET()

    def end_headers(self):
        self.send_header("Cache-Control", "max-age=0, must-revalidate")
        super().end_headers()


def ready(page, url):
    page.goto(url)
    page.wait_for_function("navigator.serviceWorker.controller?.state === 'activated'")
    page.wait_for_function("document.querySelector('#art img').naturalWidth > 0")


def open_book(page, book):
    page.locator("#file").set_input_files(book)
    expect(page.locator("#name")).to_have_text(book.name, timeout=20000)
    page.wait_for_function("document.querySelector('#art img').naturalWidth > 0")


def preview(page):
    page.keyboard.press("t")
    page.wait_for_function("""Array.from(document.querySelectorAll('#previewStrip img'))
        .some(img => img.naturalWidth > 0)""")
    page.keyboard.press("Escape")
    expect(page.locator("#previewBar")).to_be_hidden()


def exercise(page, book):
    open_book(page, book)
    preview(page)
    page.locator("#importEditsFile").set_input_files(OUT / "desktop.json")
    expect(page.locator("#notice")).to_contain_text("Imported panel edits")
    page.locator("#dismiss").click()
    page.locator("#guided").click()
    expect(page.locator("#count")).to_have_text("1 / 2")
    page.keyboard.press("e")
    page.locator("#editLater").click()
    page.locator("#editSave").click()
    page.locator("#direction").click()
    page.keyboard.press("ArrowLeft")
    expect(page.locator("#count")).to_have_text("2 / 2")
    page.keyboard.press("b")
    expect(page.locator("#bookmark")).to_have_attribute("aria-pressed", "true")
    page.keyboard.press("i")
    page.wait_for_function("document.body.classList.contains('invert')")
    page.locator("#settings").click()
    page.locator("#settingsDialog summary").filter(has_text="Export & import").click()
    with page.expect_download() as download:
        page.locator("#exportEdits").click()
    download.value.save_as(OUT / "web.json")


def restored(page, book):
    open_book(page, book)
    expect(page.locator("#direction")).to_have_text("RTL")
    expect(page.locator("#count")).to_have_text("2 / 2")
    expect(page.locator("#bookmark")).to_have_attribute("aria-pressed", "true")
    assert page.evaluate("JSON.parse(library.exportEditsJson())") == json.loads(
        (OUT / "web.json").read_text())
    preview(page)


def storage(browser, url, error):
    with browser.new_context() as context:
        page = context.new_page()
        if error == "SecurityError":
            page.add_init_script("""Object.defineProperty(window,'localStorage',
                {get(){throw new DOMException('disabled','SecurityError')}})""")
        else:
            page.add_init_script("""Storage.prototype.setItem = function(){
                throw new DOMException('full','QuotaExceededError')}""")
        page.goto(url)
        page.keyboard.press("b")
        expect(page.locator("#bookmark")).to_have_attribute("aria-pressed", "true")
        page.keyboard.press("Control+b")
        expect(page.locator("#marksDialog")).to_contain_text("only in this tab")


def run(engine, channel, server, tmp):
    url = f"http://127.0.0.1:{server.server_port}/"
    book = tmp / "Private-Canary-813.cbz"
    shutil.copyfile("assets/sample/Last Train to Orbit.cbz", book)
    unexpected = []
    errors = []

    def inspect(request):
        # Edge also reports its browser-internal Downloads UI after a JSON download.
        if urlsplit(request.url).scheme in {"data", "blob", "about", "chrome", "edge"}:
            return
        if (not request.url.startswith(url) or request.method != "GET" or request.post_data_buffer
                or "Private-Canary" in unquote(request.url + str(request.headers))):
            unexpected.append((request.method, urlsplit(request.url).hostname, request.resource_type))

    opts = dict(channel=channel, headless=True)
    profile = tmp / "profile"
    worker = server.site_root / "sw.js"
    reader = server.site_root / "reader.js"
    first, script = worker.read_bytes(), reader.read_bytes()
    try:
        worker.write_bytes(first.replace(b'const CACHE = "', b'const CACHE = "panelight-old-'))
        reader.write_bytes(script + b"\nwindow.previousBuild = true;\n")
        with engine.launch_persistent_context(profile, **opts) as context:
            context.on("request", inspect)
            page = context.new_page()
            page.on("pageerror", lambda e: errors.append(str(e)))
            ready(page, url)
            assert page.evaluate("window.previousBuild")
            installed = page.evaluate("""async () => {
                const keys = await caches.keys();
                const cache = await caches.open(keys[0]);
                return [keys, (await cache.keys()).length,
                        !!await cache.match('./index.html'), !!await cache.match('./')];
            }""")
            print("Installed", installed, flush=True)
            assert all(installed), "Reader cache did not retain the offline entry"
            page.reload()
            page.wait_for_function("document.querySelector('#art img').naturalWidth > 0")
            server.offline = True
            page.goto(url + "?offline=1")
            page.reload()
            exercise(page, book)
            server.offline = False
            worker.write_bytes(first)
            reader.write_bytes(script)
            page.evaluate("""async () => {
                const reg = await navigator.serviceWorker.ready;
                const changed = new Promise(resolve => navigator.serviceWorker
                    .addEventListener('controllerchange', () => resolve(true), {once:true}));
                await reg.update();
                return Promise.race([changed, new Promise((_, reject) =>
                    setTimeout(() => reject(Error('update timeout')), 30000))]);
            }""")
            server.offline = True
            page.reload()
            assert not page.evaluate("!!window.previousBuild")
            restored(page, book)
            server.offline = False
        with engine.launch_persistent_context(profile, **opts) as context:
            context.on("request", inspect)
            page = context.new_page()
            ready(page, url)
            restored(page, book)
            page.locator("#full").click()
            page.keyboard.press("s")
            expect(page.locator("#spread")).to_have_attribute("aria-pressed", "true")
            page.keyboard.press("v")
            expect(page.locator("#scrollMode")).to_have_attribute("aria-pressed", "true")
            expect(page.locator("#spread")).to_have_attribute("aria-pressed", "false")
        with engine.launch(**opts) as browser:
            for error in ("SecurityError", "QuotaExceededError"):
                storage(browser, url, error)
            with browser.new_context(has_touch=True, viewport={"width": 390, "height": 844}) as mobile:
                page = mobile.new_page()
                page.goto(url)
                page.locator("#guided").tap()
                box = page.locator("#stage").bounding_box()
                page.touchscreen.tap(box["x"] + box["width"] * .8, box["y"] + box["height"] * .5)
                expect(page.locator("#count")).to_have_text("2 / 5")
                page.set_viewport_size({"width": 844, "height": 390})
                expect(page.locator("#count")).to_have_text("2 / 5")
            if unexpected or errors:
                raise AssertionError((unexpected, errors))
            print(f"PASS {channel or engine.name} {browser.version} Linux desktop, simulated touch "
                  "390x844 and 844x390, offline CBZ, previews, RTL, keyboard, Spread, Scroll, "
                  "Night Ink, edits, bookmarks, restart, update, storage faults and local requests")
    finally:
        worker.write_bytes(first)
        reader.write_bytes(script)


if __name__ == "__main__":
    name = sys.argv[1]
    ThreadingHTTPServer.request_queue_size = 64
    with ThreadingHTTPServer(("127.0.0.1", 0), Site) as site, tempfile.TemporaryDirectory() as tmp:
        site.site_root = shutil.copytree("dist/web", Path(tmp) / "site")
        site.offline = False
        threading.Thread(target=site.serve_forever, daemon=True).start()
        print(f"Testing {name}", flush=True)
        with sync_playwright() as pw:
            channel = name if name in ("chrome", "msedge") else None
            run(pw.chromium if channel else getattr(pw, name), channel, site, Path(tmp))
