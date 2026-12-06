"""Exercise the installed browser through its Deck and a local website."""

import http.server
import json
import os
from pathlib import Path
import re
import signal
import socket
import socketserver
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request

import websocket


class TestSite(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.request_paths.add(self.path)
        if self.path == "/file":
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="nikbrowse-smoke.txt"')
            self.end_headers()
            self.wfile.write(b"NikBrowse smoke test\n")
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("X-Frame-Options", "DENY")
        self.end_headers()
        page = "<title>Second</title>Second page" if self.path == "/second" else (
            '<title>First</title><a id="next" href="/second">Next page</a> '
            '<a id="file" href="/file">Download</a> '
            '<a id="new" href="/second" target="_blank">Open new tab</a>'
        )
        self.wfile.write(page.encode())


class SocksFixture(socketserver.StreamRequestHandler):
    """Answer browser SOCKS requests locally and record where Chromium sent them."""

    def handle(self):
        self.connection.settimeout(5)
        try:
            self.answer_request()
        except (OSError, ValueError):
            return

    def answer_request(self):
        version, count = self.rfile.read(2)
        if version != 5 or 0 not in self.rfile.read(count):
            return
        self.wfile.write(b"\x05\x00")
        version, command, _, kind = self.rfile.read(4)
        if version != 5 or command != 1:
            return
        if kind == 3:
            length = self.rfile.read(1)[0]
            host = self.rfile.read(length).decode("ascii")
        elif kind == 1:
            host = socket.inet_ntoa(self.rfile.read(4))
        else:
            return
        port = int.from_bytes(self.rfile.read(2), "big")
        self.wfile.write(b"\x05\x00\x00\x01\x7f\x00\x00\x01\x00\x00")
        request = self.rfile.readline(8192).split()
        if len(request) != 3:
            return
        while self.rfile.readline(8192) not in (b"", b"\r\n"):
            pass
        self.server.request_targets.add((host, port, request[1]))
        page = b"<title>Private proxy fixture</title>Request arrived through SOCKS5."
        self.wfile.write(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n"
                         + f"Content-Length: {len(page)}\r\n\r\n".encode() + page)


def verify_private_proxy(deck, browser, site, base):
    with socketserver.ThreadingTCPServer(("127.0.0.1", 0), SocksFixture) as proxy:
        proxy.daemon_threads = True
        proxy.request_targets = set()
        thread = threading.Thread(target=proxy.serve_forever, daemon=True)
        thread.start()
        try:
            endpoint = f"socks5://127.0.0.1:{proxy.server_address[1]}"
            deck.api("tab.navigate", {"url": "nimrod://settings"})
            eventually("private proxy settings", lambda: deck.evaluate(
                "document.querySelector('#privateProxyForm fieldset')?.disabled === false"
            ))
            deck.evaluate(
                "document.querySelector('#privateProxyEnabled').checked = true; "
                f"document.querySelector('#privateProxyEndpoint').value = '{endpoint}'; "
                "document.querySelector('#privateProxyForm').requestSubmit()"
            )
            eventually("proxy enabled from Settings", lambda: deck.api("private_proxy.get").get("enabled"))
            proxied_id = deck.api("tab.new", {"private": True})["id"]
            proxy_url = "http://proxy-only.invalid/through-proxy"
            deck.api("tab.navigate", {"url": proxy_url})
            def proxy_view():
                current = next(tab for tab in deck.api("tab.list")["tabs"] if tab["id"] == proxied_id)
                assert current["error"] is None, current["error"]
                return current["viewReady"]

            eventually("initialized private proxy context", proxy_view)
            proxied = browser.open_target(proxy_url)
            eventually("proxied document", lambda: proxied.evaluate("document.title === 'Private proxy fixture'"))
            assert ("proxy-only.invalid", 80, b"/through-proxy") in proxy.request_targets, "Proxy must resolve the destination hostname"
            proxied.close()
            assert "Proxy on" in deck.evaluate("document.querySelector('#netChip').textContent")
            error = deck.evaluate(
                "NativeBridge.invoke('private_proxy.set', {enabled:false, endpoint:''})"
                ".then(() => null, error => error.message)"
            )
            assert error and "Close all private tabs" in error

            direct_url = base + "/regular-with-proxy"
            deck.api("tab.new", {"url": direct_url})
            regular = browser.open_target(direct_url)
            eventually("regular tab direct connection", lambda: "/regular-with-proxy" in site.request_paths)
            assert not any(target[2] == b"/regular-with-proxy" for target in proxy.request_targets)
            regular.close()
            deck.api("tab.activate", {"id": proxied_id})
        finally:
            proxy.shutdown()

    blocked_path = "/private-proxy-no-fallback"
    deck.api("tab.navigate", {"url": base + blocked_path})
    eventually("proxy failure surfaced in the browser", lambda: deck.evaluate(
        "!document.querySelector('#nativeMessage').hidden && "
        "document.querySelector('#nativeMessageText').textContent.includes('proxy')"
    ))
    assert blocked_path not in site.request_paths, "Private traffic must not fall back to the direct origin"
    deck.api("tab.close", {"id": proxied_id})
    assert deck.api("private_proxy.set", {"enabled": False, "endpoint": endpoint})["enabled"] is False
    direct_private = deck.api("tab.new", {"url": base + "/private-proxy-off", "private": True})["id"]
    eventually("direct private connection with proxy off", lambda: "/private-proxy-off" in site.request_paths)
    deck.api("tab.close", {"id": direct_private})
    history = deck.api("records.list", {"kind": "history"})["records"]
    assert not any(record["url"] in {proxy_url, base + "/private-proxy-off"} for record in history)
    print("Verified: private SOCKS5 routing, proxy-side destination lookup, and no direct fallback", flush=True)


def eventually(description, check, seconds=35):
    deadline = time.monotonic() + seconds
    last_error = None
    while time.monotonic() < deadline:
        try:
            result = check()
            if result:
                return result
        except (OSError, urllib.error.URLError, websocket.WebSocketException, RuntimeError) as exc:
            last_error = exc
        time.sleep(0.15)
    raise RuntimeError(f"Timed out waiting for {description}: {last_error}")


def verify_desktop_identity(pid):
    tree = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True, timeout=5)
    found = []
    for window_id in re.findall(r"^\s+(0x[\da-f]+)\s", tree, flags=re.MULTILINE):
        window = subprocess.run(
            ["xprop", "-notype", "-id", window_id, "_NET_WM_PID", "WM_CLASS", "_NET_WM_ICON"],
            capture_output=True, text=True, timeout=5,
        ).stdout
        if f"_NET_WM_PID = {pid}\n" not in window:
            continue
        if 'WM_CLASS = "rustbrowser", "rustbrowser"' in window and "(128 x 128)" in window:
            return True
        found.append(window[:170])
    raise RuntimeError(f"No window with the NikBrowse desktop ID and icon in process {pid}. {found}")


def verify_tab_closing(deck, browser, base):
    anchor = deck.api("tab.new", {"url": base + "/keeper"})["id"]
    keeper = browser.open_target(base + "/keeper")
    try:
        eventually("keeper view is drawn", lambda: deck.api("stats")["websiteVisible"])
        for index in range(6):
            url = base + f"/close-tab-{index}"
            closing = deck.api("tab.new", {"url": url})["id"]
            if index % 2 == 0:
                target = browser.open_target(url)
                eventually("closable tab is drawn", lambda: deck.api("stats")["websiteVisible"])
                target.close()
                deck.api("tab.activate", {"id": anchor})
            assert deck.click(f'[data-id="{closing}"] [data-tab-action="close"]')
            eventually("browser survives closing a website tab", lambda: (
                (state := deck.api("tab.list"))["active"] == anchor
                and all(tab["id"] != closing for tab in state["tabs"])
                and deck.api("stats")["websiteVisible"]
            ))
        eventually("keeper tab still responds", lambda: keeper.evaluate("document.title === 'First'"))
    finally:
        keeper.close()
    print("Verified: closing loaded and loading tabs keeps the browser window open", flush=True)


class Target:
    def __init__(self, target):
        self.ws = websocket.create_connection(
            target["webSocketDebuggerUrl"], timeout=5, suppress_origin=True
        )
        self.counter = 0

    def request(self, method, params=None):
        self.counter += 1
        self.ws.send(json.dumps({
            "id": self.counter,
            "method": method,
            "params": params or {},
        }))
        while True:
            result = json.loads(self.ws.recv())
            if result.get("id") == self.counter:
                break
        if "error" in result:
            raise RuntimeError(result["error"])
        return result.get("result", {})

    def evaluate(self, expression):
        result = self.request("Runtime.evaluate", {
            "expression": expression, "returnByValue": True, "awaitPromise": True, "userGesture": True,
        })
        if "exceptionDetails" in result:
            raise RuntimeError(result["exceptionDetails"])
        return result.get("result", {}).get("value")

    def click(self, selector):
        return self.evaluate(
            f"(() => {{ const element = document.querySelector({json.dumps(selector)}); "
            "if (!element) return false; element.click(); return true; })()"
        )

    def api(self, command, args=None):
        return self.evaluate(f"NativeBridge.invoke({json.dumps(command)}, {json.dumps(args or {})})")

    def close(self):
        self.ws.close()


class Browser:
    def __init__(self, port, profile_root):
        self.port = port
        self.profile_root = profile_root
        binary = os.environ.get("NIKBROWSE_TEST_BINARY", "/usr/bin/rustbrowser")
        self.binary = binary
        env = os.environ.copy()
        if binary == "/usr/bin/rustbrowser":
            env.pop("CEF_PATH", None)
            env.pop("LD_LIBRARY_PATH", None)
        env.update({
            "XDG_DATA_HOME": str(profile_root / "data"),
            "XDG_DOWNLOAD_DIR": str(profile_root / "downloads"),
        })
        self.env = env
        self.process = None

    def start(self, url=None):
        args = [self.binary, "--ozone-platform=x11", f"--remote-debugging-port={self.port}"]
        if url:
            args.append(url)
        self.process = subprocess.Popen(args, env=self.env, start_new_session=True)
        return self.open_target("nikbrowse://deck/index.html")

    def open_target(self, url):
        def lookup():
            if self.process.poll() is not None:
                raise RuntimeError(f"Browser exited with status {self.process.returncode}")
            with urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json/list", timeout=2) as response:
                return next((page for page in json.load(response) if page["url"] == url), None)
        return Target(eventually(url, lookup))

    def stop(self, abrupt=False):
        if not self.process:
            return
        sig = signal.SIGKILL if abrupt else signal.SIGTERM
        try:
            os.killpg(self.process.pid, sig)
            self.process.wait(timeout=8)
        except ProcessLookupError:
            pass
        except subprocess.TimeoutExpired:
            os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()

    def renderer_statuses(self):
        with urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json/version", timeout=2) as response:
            browser_target = Target(json.load(response))
        try:
            processes = browser_target.request("SystemInfo.getProcessInfo").get("processInfo", [])
        finally:
            browser_target.close()
        renderer_ids = [process["id"] for process in processes if process["type"].lower() == "renderer"]
        fields = {"NSpid", "NStgid", "NoNewPrivs", "Seccomp", "Seccomp_filters"}
        rows = []
        for pid in renderer_ids:
            try:
                status = (Path("/proc") / str(pid) / "status").read_text()
                row = {
                    key: value.strip()
                    for line in status.splitlines()
                    if ":" in line
                    for key, value in [line.split(":", 1)]
                    if key in fields
                }
            except OSError as error:
                row = {"error": str(error)}
            rows.append({"pid": pid, **row})
        return rows

    def renderer_sandboxed(self):
        return any(
            status.get("Seccomp") == "2" and status.get("NoNewPrivs") == "1"
            and len(status.get("NSpid", "").split()) > 1
            for status in self.renderer_statuses()
        )


def main():
    site = http.server.ThreadingHTTPServer(("127.0.0.1", 0), TestSite)
    site.request_paths = set()
    threading.Thread(target=site.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{site.server_port}"
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]

    with tempfile.TemporaryDirectory(prefix="nikbrowse-smoke-") as directory:
        browser = Browser(port, Path(directory))
        try:
            deck = browser.start()
            eventually("visible native Deck", lambda: deck.evaluate(
                "NativeBridge.available && document.querySelector('#homeSearch') !== null"
            ))
            assert deck.evaluate(
                "Promise.all([document.fonts.load('400 16px Atkinson'), "
                "document.fonts.load('600 32px Chakra')]).then(fonts => fonts.every(set => set.length))"
            ), "Bundled Deck fonts must load from the native origin"
            assert deck.evaluate(
                f"(() => {{ const input = document.querySelector('#commandInput'); input.value = '{base}/'; "
                "input.form.requestSubmit(); return true; })()"
            )
            first = browser.open_target(base + "/")
            assert first.evaluate("typeof window.__nikbrowseSend === 'undefined'"), "Website has Deck privileges"
            sandbox_report = browser.renderer_statuses()
            sandbox_verified = browser.renderer_sandboxed()
            print(f"Renderer status after opening test site: {sandbox_report}", flush=True)
            eventually("persistent browser controls and visible website view", lambda: (
                deck.evaluate("!document.querySelector('#titlebar').hidden")
                and deck.api("stats").get("websiteVisible")
            ))
            assert deck.click("#pageMenuBtn")
            eventually("browser menu above the website", lambda: not deck.api("stats")["websiteVisible"])
            escape = {"key": "Escape", "code": "Escape", "windowsVirtualKeyCode": 27}
            for event_type in ("keyDown", "keyUp"):
                deck.request("Input.dispatchKeyEvent", {"type": event_type, **escape})
            eventually("focus returned to the browser menu button", lambda: deck.evaluate(
                "document.querySelector('#pageMenu').hidden && document.activeElement.id === 'pageMenuBtn'"
            ))
            eventually("website view restored after dismissing the menu", lambda: deck.api("stats")["websiteVisible"])
            eventually("first page link", lambda: first.click("#next"))
            second = browser.open_target(base + "/second")
            second.close()
            eventually("native navigation controls", lambda: deck.evaluate(
                "document.querySelector('#commandInput').value.endsWith('/second') "
                "&& !document.querySelector('#backBtn').disabled"
            ))
            assert deck.click("#bookmarkBtn")
            eventually("real bookmark", lambda: deck.api("records.list", {"kind": "bookmarks"})["records"])
            assert deck.click("#backBtn")
            eventually("back navigation", lambda: deck.evaluate(
                f"document.querySelector('#commandInput').value === '{base}/'"
            ))
            eventually("download link", lambda: first.click("#file"))
            eventually("download saved", lambda: (Path(directory) / "downloads" / "nikbrowse-smoke.txt").is_file())
            eventually("download recorded", lambda: any(
                row.get("state") == "complete"
                for row in deck.api("records.list", {"kind": "downloads"})["records"]
            ))
            first.evaluate('document.cookie = "regular_profile=1; SameSite=Lax"')
            assert "regular_profile=1" in first.evaluate("document.cookie")
            assert first.click("#new")
            opened = browser.open_target(base + "/second")
            opened.close()
            eventually("new native tab", lambda: len(deck.api("tab.list")["tabs"]) == 2)
            tab = next(tab for tab in deck.api("tab.list")["tabs"] if tab["url"] == base + "/second")
            deck.api("tab.close", {"id": tab["id"]})
            first.close()
            assert deck.click("#pageMenuBtn")
            assert deck.click('[data-browser-action="private"]')
            eventually("private tab shown", lambda: deck.evaluate("document.body.classList.contains('private-tab')"))
            deck.api("tab.navigate", {"url": base + "/private"})
            private = browser.open_target(base + "/private")
            private_document = eventually("private document ready", lambda: private.evaluate(
                f"location.href === '{base}/private' && document.title === 'First' "
                "? {cookies: document.cookie} : null"
            ))
            assert "regular_profile" not in private_document["cookies"]
            private.close()
            deck.close()
            browser.stop(abrupt=True)
            deck = browser.start()
            eventually("restored regular tab", lambda: deck.api("tab.list")["tabs"][0]["url"] == base + "/")
            assert all(not tab["private"] for tab in deck.api("tab.list")["tabs"]), "A private tab was restored"
            local = Path(directory) / "local file.html"
            local.write_text("<title>Local file test</title><h1>Local file test</h1>")
            deck.api("tab.new", {"url": local.as_uri()})
            local_page = browser.open_target(local.as_uri())
            eventually("local document", lambda: local_page.evaluate(
                "document.querySelector('h1')?.textContent === 'Local file test' "
                "&& typeof window.__nikbrowseSend === 'undefined'"
            ))
            local_page.close()
            verify_tab_closing(deck, browser, base)
            verify_private_proxy(deck, browser, site, base)
            for tab in deck.api("tab.list")["tabs"]:
                deck.api("tab.close", {"id": tab["id"]})
            eventually("last tab closes to a new tab", lambda: deck.evaluate(
                "document.querySelector('#homeSearch') !== null"
            ) and deck.api("stats")["tabs"] == 1)
            eventually("NikBrowse window icon and desktop ID", lambda: verify_desktop_identity(browser.process.pid), seconds=10)
            if browser.binary == "/usr/bin/rustbrowser":
                desktop = Path("/usr/share/applications/rustbrowser.desktop").read_text()
                assert "StartupWMClass=rustbrowser" in desktop
                assert Path("/usr/share/icons/hicolor/128x128/apps/rustbrowser.png").is_file()
            deck.close()
            print("Verified: installed Deck, native navigation, bookmarks, downloads, private tabs, and session restore")
            if not sandbox_verified:
                try:
                    eventually("sandboxed renderer", browser.renderer_sandboxed, seconds=10)
                except RuntimeError as error:
                    raise RuntimeError(f"{error}. Renderer status: {browser.renderer_statuses()}") from error
            print("Verified: sandboxed renderer and separation from website scripts")
        finally:
            browser.stop()
            site.shutdown()


if __name__ == "__main__":
    main()
