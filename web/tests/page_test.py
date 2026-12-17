"""Opens web/index.html in Chrome at phone size and tries it. Run from the main folder:
python3 web/tests/page_test.py DATA_FILE [SCREENSHOT_FOLDER]"""
import asyncio, functools, http.server, json, os, pathlib, subprocess, sys, tempfile, threading, time
from playwright.async_api import async_playwright
WEB = pathlib.Path(__file__).resolve().parent.parent
EXE = os.environ.get("CASHDAYS")  # the desktop program, to compare with
if EXE: EXE = str(pathlib.Path(EXE).resolve())
DATA = sys.argv[1]; SHOTS = sys.argv[2] if len(sys.argv) > 2 else None
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        # On the web the page is called balances.html. `page` and `slow` can stand in for a newer page or a bad network.
        if not self.path.startswith("/balances.html"): return super().do_GET()
        Quiet.asked += 1; time.sleep(Quiet.slow)
        body = Quiet.page if Quiet.page is not None else (WEB / "index.html").read_bytes()
        try: self.send_response(200); self.send_header("Content-Type", "text/html"); self.send_header("Content-Length", str(len(body))); self.send_header("Cache-Control", "max-age=600"); self.end_headers(); self.wfile.write(body)
        except OSError: pass
    asked, slow, page = 0, 0, None
srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(WEB)))
threading.Thread(target=srv.serve_forever, daemon=True).start()
bad = 0
def ok(name, passed, extra=""):
    global bad; bad += not passed; print("PASS " if passed else "FAIL ", name, "" if passed else extra)
async def main():
    tmp = pathlib.Path(tempfile.mkdtemp()); (tmp / "other.json").write_text('{"appointments":[]}'); (tmp / "broken.json").write_text('{"accounts": [')
    newer = json.load(open(DATA)); newer["version"] = 99; (tmp / "newer.json").write_text(json.dumps(newer))
    async with async_playwright() as p:
        b = await p.chromium.launch(executable_path="/usr/bin/google-chrome")
        c = await b.new_context(viewport={"width": 390, "height": 800}, has_touch=True, is_mobile=True, color_scheme="dark", timezone_id="America/Chicago", device_scale_factor=2)
        g = await c.new_page(); errs, sent = [], []
        g.on("pageerror", lambda e: errs.append(str(e))); g.on("console", lambda m: errs.append(m.text) if m.type == "error" and "favicon" not in m.location.get("url", "") else None)
        await g.clock.set_fixed_time("2026-12-15T09:00:00-06:00")
        await g.goto(f"http://127.0.0.1:{srv.server_port}/balances.html")
        g.on("request", lambda r: sent.append(r.url))
        pick = lambda f: g.locator("#pick").set_input_files(str(f))
        for f, want in (("other.json", "isn't a Cashdays"), ("broken.json", "damaged"), ("newer.json", "newer")):
            await pick(tmp / f); await g.wait_for_timeout(300)
            m = await g.inner_text("#msg"); ok(f"{f}: refused with a message", want in m and not await g.is_visible("#app"), m)
        if SHOTS: await g.screenshot(path=SHOTS + "/start.png")
        # The button must use Chrome's file picker, not the file box that offers the camera.
        await g.evaluate("""text => { window.asked = 0; delete window.showDirectoryPicker; window.showOpenFilePicker = async () => { asked++;
            if (asked === 1) throw new DOMException("cancelled", "AbortError");
            return [{ name: "finance_config.json", getFile: async () => new File([text], "finance_config.json") }]; }; }""", open(DATA).read())
        boxes = []; g.on("filechooser", lambda f: boxes.append(1))
        await g.click("#start .choose"); await g.wait_for_timeout(200)
        ok("backing out of the picker changes nothing", await g.is_visible("#start") and not await g.is_visible("#app"))
        await g.click("#start .choose"); await g.wait_for_selector(".r")
        ok("the button opens Chrome's file picker, not camera or photos", await g.evaluate("asked") == 2 and not boxes)
        ok("opens on the first account", await g.eval_on_selector("#acct", "e=>e.selectedOptions[0].text") == "Main")
        rows = await g.eval_on_selector_all(".r", "r=>r.map(e=>e.innerText.replace(/\\s+/g,' '))")
        print("\n".join("        " + r for r in rows[:6]))
        ok("starts at today", rows[0].startswith("Tue 15"), rows[0])
        ok("no sideways scrolling", await g.evaluate("document.documentElement.scrollWidth<=innerWidth"))
        ok("bill reminder shown", await g.locator(".bill").count() == 1)
        if SHOTS: await g.screenshot(path=SHOTS + "/dark.png")
        await g.click("#more"); await g.check("#past")
        ok("past dates can be shown", (await g.inner_text(".r >> nth=0")).startswith("Tue 1"))
        ok("a deposit not cleared says so", "waiting to clear" in await g.inner_text("#rows"))
        await g.fill("#days", "5"); await g.press("#days", "Enter"); await g.wait_for_timeout(100)
        last = await g.eval_on_selector_all(".r", "r=>r.at(-1).dataset.date"); ok("Days ahead works", last <= "2026-12-20", last)
        await g.fill("#days", "3650"); t = await g.evaluate("()=>{const t=performance.now();document.getElementById('days').onchange();return performance.now()-t}")
        ok(f"10 years ahead is drawn in {t:.0f} ms", t < 4000)
        await g.fill("#days", "200"); await g.press("#days", "Enter"); await g.uncheck("#past")
        for _ in range(15): await g.click("#big")
        ok("largest text still fits the screen", await g.evaluate("document.documentElement.scrollWidth<=innerWidth"))
        if SHOTS: await g.screenshot(path=SHOTS + "/big.png")
        for _ in range(15): await g.click("#small")
        await g.click("#more"); await g.select_option("#acct", label="Savings"); s = await g.inner_text(".r >> nth=0")
        ok("another account", "Transfer from Main" in s, s)
        await g.select_option("#acct", ""); s = await g.inner_text(".r >> nth=0")
        ok("all accounts: a transfer doesn't change the total", "Transfer Main to Savings" in s, s)
        await g.click("#more"); await g.click("#opts .choose"); await g.wait_for_timeout(200)
        ok("Open another file works and stays on the same account", await g.evaluate("asked") == 3 and await g.input_value("#acct") == "")
        await g.click("#more")
        await g.emulate_media(color_scheme="light"); await g.select_option("#acct", label="Main")
        if SHOTS: await g.screenshot(path=SHOTS + "/light.png")
        await g.clock.set_fixed_time("2026-12-16T00:05:00-06:00"); await g.evaluate("document.dispatchEvent(new Event('visibilitychange'))")
        ok("moves to the new day after midnight", (await g.inner_text(".now")).startswith("Wed 16"))
        kept = await g.evaluate("JSON.stringify(localStorage)"); ok("keeps only text size and view choices", "Mortgage" not in kept and "accounts" not in kept, kept)
        own = f"http://127.0.0.1:{srv.server_port}/"; ok("asks only for its own page and icon, and sends nothing", all(u.startswith(own) and u[len(own):] in ("sw.js", "balances.html", "manifest.webmanifest", "icon-192.png", "icon-512.png", "favicon.ico") for u in sent), str(sent)); ok("no page errors", not errs, str(errs))
        await saving(b); await offline(b); await b.close()

def same(old, new):
    """Equal, except that Cashdays may fill in a field that was left out, with its blank value."""
    if isinstance(old, dict):
        return isinstance(new, dict) and all(k in new and same(v, new[k]) for k, v in old.items()) and all(new[k] in (None, [], 0, False) for k in new.keys() - old.keys())
    if isinstance(old, list): return isinstance(new, list) and len(old) == len(new) and all(map(same, old, new))
    return abs(old - new) < 1e-6 if isinstance(old, float) else old == new

async def saving(b):
    """Transactions and saving, with a real (private) browser file standing in for the synced one."""
    print("\nTransactions and saving")
    c = await b.new_context(viewport={"width": 390, "height": 800}, has_touch=True, is_mobile=True, color_scheme="dark", timezone_id="America/Chicago", device_scale_factor=2)
    await c.add_init_script("""
      const dir = () => navigator.storage.getDirectory(), NAME = "finance_config.json";
      window.showOpenFilePicker = async () => [await (await dir()).getFileHandle(NAME, { create: true })];
      window.diskSet = async t => { const w = await (await (await dir()).getFileHandle(NAME, { create: true })).createWritable(); await w.write(t); await w.close(); };
      window.disk = async () => (await (await (await dir()).getFileHandle(NAME)).getFile()).text();
      window.showDirectoryPicker = async () => dir();
      // As Syncthing does it: a new file takes the place of the old one, with no file in between.
      window.swap = async (t, gap = 0) => { const d = await dir(); await d.removeEntry(NAME); await new Promise(r => setTimeout(r, gap)); if (t !== null) await diskSet(t); };
      window.gone = async () => (await dir()).removeEntry(NAME);
      window.bdir = async () => (await dir()).getDirectoryHandle("backups", { create: true });
      window.backupsNow = async () => { const o = {}; for await (const [n, h] of (await bdir()).entries()) o[n] = await (await h.getFile()).text(); return o; };
      window.backupPut = async (n, t) => { const w = await (await (await bdir()).getFileHandle(n, { create: true })).createWritable(); await w.write(t); await w.close(); };
      window.stranger = async n => { await (await dir()).getFileHandle(n, { create: true }); };
      const real = FileSystemFileHandle.prototype.createWritable; window.writes = 0; window.breakSaves = false;
      FileSystemFileHandle.prototype.createWritable = function (...a) { if (window.breakSaves) throw new DOMException("storage is full", "QuotaExceededError"); window.writes++; return real.apply(this, a); };""")
    g = await c.new_page(); errs = []; g.on("pageerror", lambda e: errs.append(str(e)))
    await g.clock.set_fixed_time("2026-12-15T09:00:00-06:00")
    await g.goto(f"http://127.0.0.1:{srv.server_port}/balances.html")
    start = json.load(open(DATA)); put = lambda d: g.evaluate("t => diskSet(t)", d if isinstance(d, str) else json.dumps(d, indent=2))
    disk = lambda: g.evaluate("disk()"); wait = g.wait_for_timeout; said = lambda: g.inner_text("#said")
    row = lambda name, n=0: g.locator(".t", has_text=name).nth(n)
    ticked = lambda name, n=0: row(name, n).locator("input").is_checked()
    today_balance = lambda: g.inner_text(".now .b")
    # "O" is the Agenda with only its One-offs open, "A" is the rest of it, "all" is everything.
    async def tab(t):
        closed = {"O": ["Bills", "Income", "Transfers", "Accounts"], "A": ["One-offs"], "all": []}.get(t)
        if closed is not None: await g.evaluate("c => { view.closed = c; keep(); draw(); }", closed)
        await g.click("#tab" + (t if closed is None else "A")); await wait(60)
    await put(start); await g.evaluate("writes = 0"); await g.click("#start .choose"); await g.wait_for_selector(".r")
    before = await today_balance(); await tab("T")
    if SHOTS: await g.screenshot(path=SHOTS + "/trans.png")
    ok("starts 7 days back, like the desktop", (await g.inner_text(".t >> nth=0")).split("\n")[0].strip() == "Thu 10", await g.inner_text(".t >> nth=0"))
    ok("only looking writes nothing", await g.evaluate("writes") == 0)
    await row("Rebate check").click(); await wait(300); d = json.loads(await disk())
    key = "2026-12-14|main|[One-Off Deposit] Rebate check|4000"
    ok("a tap saves the right mark", d["cleared_transactions"] == start["cleared_transactions"] + [key], str(d["cleared_transactions"]))
    ok("nothing else in the file changes", same({**start, "cleared_transactions": 0}, {**d, "cleared_transactions": 0}))
    ok("says it was saved", (await said()).startswith("Saved on this phone"), await said())
    await tab("B"); after = await today_balance()
    ok(f"the waiting deposit now counts: {before} to {after}", round(float(after) - float(before), 2) == 40)
    if EXE:
        with tempfile.TemporaryDirectory() as t:
            f = pathlib.Path(t) / "cashdays"; f.mkdir(); (f / "finance_config.json").write_text(await disk())
            out = subprocess.run([EXE, "balance", "--today", "2026-12-15", "--days", "14"], cwd=f, env={"XDG_DATA_HOME": t}, capture_output=True, text=True).stdout
            line = next(l for l in out.splitlines() if l.startswith("2026-12-15"))
        all_ = (await g.select_option("#acct", ""), await today_balance())[1]; await g.select_option("#acct", label="Main")
        ok(f"the desktop program opens the saved file and shows the same total, {all_}", line.split("|")[3].strip() == all_, line)
    await tab("T"); await row("Rebate check").click(); await wait(300)
    ok("tapping again takes the mark off", json.loads(await disk())["cleared_transactions"] == start["cleared_transactions"])
    n = await g.locator(".t").count(); n = min(n, 12)
    for i in range(n): await g.locator(".t").nth(i).click(delay=0)
    await wait(1200); d = json.loads(await disk())
    ok(f"{n} quick taps are all saved", len(d["cleared_transactions"]) == len(start["cleared_transactions"]) + n, str(len(d["cleared_transactions"])))
    # The desktop changes the file just before a tap.
    await put(start); await wait(5600); other = json.loads(json.dumps(start))
    other["one_off_items"].append(dict(account_id="main", name="Added on desktop", amount=-1234, date="2026-12-17")); await put(other)
    await row("Electric").click(); await wait(400); d = json.loads(await disk())
    ok("a desktop change and a tap at the same time are both kept", any(o["name"] == "Added on desktop" for o in d["one_off_items"]) and any("Electric" in k for k in d["cleared_transactions"]))
    ok("the desktop's change shows up", await row("Added on desktop").count() == 1 and "changes from the desktop" in await said(), await said())
    other["one_off_items"].pop(); other["one_off_items"] = [o for o in other["one_off_items"] if o["name"] != "Refund"]; await put(other)
    await row("Refund").click(); await wait(400); d = json.loads(await disk())
    ok("an item the desktop deleted isn't marked, and it says so", not any("Refund" in k for k in d["cleared_transactions"]) and "Not changed" in await said(), await said())
    await put(start); await wait(5600)
    ok("desktop changes appear by themselves", await row("Refund").count() == 1 and "Updated" in await said(), await said())
    # Syncthing replacing the file instead of changing it.
    other = json.loads(json.dumps(start)); other["one_off_items"].append(dict(account_id="main", name="Swapped in", amount=-500, date="2026-12-19"))
    await g.evaluate("t => swap(t, 900)", json.dumps(other, indent=2)); await wait(6500)
    ok("a file replaced by Syncthing is picked up", await row("Swapped in").count() == 1, await said())
    await g.evaluate("t => { swap(t, 900); }", json.dumps(start, indent=2)); await row("Electric").click(); await wait(2500); d = json.loads(await disk())
    ok("a tap while it is being replaced is saved in the new file", any("Electric" in k for k in d["cleared_transactions"]) and same(start["one_off_items"], d["one_off_items"]), await said())
    await g.evaluate("swap(null)"); await wait(8500)
    ok("a missing file: says so, and doesn't make a new one", "isn't in the folder" in await said() and await g.evaluate("disk().then(() => 0, e => e.name)") == "NotFoundError", await said())
    await put(start); await wait(6000)
    ok("carries on when the file is back", not await ticked("Electric") and "isn't" not in await said(), await said())
    await g.evaluate("stranger('finance_config.sync-conflict-20261215-093000-ABC.json')"); await put(other); await wait(5600)
    ok("points out a Syncthing conflict copy", "second copy" in await g.inner_text("#notes")); await put(start); await wait(5600)
    # Saves that fail.
    await g.evaluate("breakSaves = true"); await row("Mortgage").click(); await wait(300)
    ok("a failed save says so and keeps the tap", "Not saved" in await said() and await ticked("Mortgage") and await disk() == json.dumps(start, indent=2), await said())
    if SHOTS: await g.screenshot(path=SHOTS + "/fail.png")
    await g.evaluate("breakSaves = false"); await g.click("#retry"); await wait(300)
    ok("Try again saves it", any("Mortgage" in k for k in json.loads(await disk())["cleared_transactions"]), await said())
    whole = await disk(); await put(whole[:400]); await row("Phone").click(); await wait(300)
    ok("never saves over a file it can't read", await disk() == whole[:400] and "Not saved" in await said(), await said())
    await put(whole); await wait(5600)
    ok("and saves the tap once the file is readable", any("Phone" in k for k in json.loads(await disk())["cleared_transactions"]), await said())
    whole = await disk(); await put(""); g.on("dialog", lambda d: d.accept()); await g.reload(); await wait(500)
    if await g.is_visible("#reopen"): await g.click("#reopen"); await wait(400)
    ok("a file cut short by a save: offers the safety copy", await g.is_visible("#restore"), await g.inner_text("#msg"))
    await g.click("#restore"); await wait(400)
    ok("and puts it back whole", await disk() == whole and await g.is_visible("#app"))
    await g.reload(); await wait(500)
    if await g.is_visible("#reopen"): await g.click("#reopen"); await wait(400)
    ok("remembers which file to open", await g.is_visible("#app"))
    # Finding things.
    await tab("T"); await g.click("#more"); await g.check("#hide"); seen = await g.locator(".t").count()
    ok("Hide cleared hides them", await g.locator(".t.done").count() == 0 and seen > 0)
    await row("Electric").click(); await wait(300)
    ok("a row cleared just now stays until Hide cleared is changed", await g.locator(".t.done").count() == 1)
    await g.uncheck("#hide"); await g.click("#seekGo"); await g.fill("#find", "phone"); await wait(100)
    names = await g.locator(".t .n").all_inner_texts()
    ok("search, with totals", names and set(names) == {"Phone", "Phone Counts Dec 15"} and f"{len(names)} found" in await g.inner_text("#sumText"), str(names))
    await g.fill("#find", ""); await g.select_option("#range", "all"); ok("All goes back to the Anchor Date", (await g.inner_text(".t >> nth=0 >> .d")) == "Tue 1")
    await g.select_option("#range", "month"); last = await g.locator("h2").all_inner_texts(); ok("This month", last == ["December 2026"], str(last))
    h = await g.eval_on_selector_all(".t", "r=>Math.min(...r.map(e=>e.offsetHeight))"); ok(f"rows are {h} px high: tight, but easy to tap", 36 <= h <= 44)
    for _ in range(15): await g.click("#big")
    ok("largest text still fits", await g.evaluate("document.documentElement.scrollWidth<=innerWidth"))
    for _ in range(15): await g.click("#small")
    print("\nOne-offs")
    await g.select_option("#range", ""); await g.click("#more"); await put(start); await wait(5600); await tab("O")
    names = lambda: g.locator(".o .n").all_inner_texts()
    ones = lambda d: [(o["name"], o["amount"], o["date"], o["account_id"]) for o in d["one_off_items"]]
    ok("newest first, like Agenda", await names() == [o["name"] for o in reversed(start["one_off_items"]) if o["account_id"] == "main"], str(await names()))
    if SHOTS: await g.screenshot(path=SHOTS + "/ones.png")
    async def fill(amount=None, name=None, date=None, acct=None, deposit=None):
        if deposit is not None: await g.locator(".two label").nth(1 if deposit else 0).click()
        if amount is not None: await g.fill("#fAmount", amount)
        if name is not None: await g.fill("#fName", name)
        if date is not None: await g.fill("#fDate", date)
        if acct is not None: await g.select_option("#fAcct", label=acct)
    async def save_(): await g.click("#fSave"); await wait(350)
    await g.click("#add"); ok("the form starts as a withdrawal, today, in this account", await g.is_checked("#fOut") and await g.input_value("#fDate") == "2026-12-15" and await g.input_value("#fAcct") == "main")
    await save_(); ok("no amount: asks for one", "Enter an amount" in await g.inner_text("#fMsg") and await g.is_visible("#form"))
    for bad_ in ("abc", "1.234", "12.3.4"): await fill(bad_); await save_(); ok(f"{bad_!r} isn't taken as an amount", "isn't an amount" in await g.inner_text("#fMsg"))
    await fill("0.00"); await save_(); ok("zero is refused", "Enter an amount" in await g.inner_text("#fMsg"))
    await fill("$1,234.56", "Tires", "2026-12-17"); ok("the message goes away once something is typed", await g.inner_text("#fMsg") == "")
    if SHOTS: await g.screenshot(path=SHOTS + "/form.png")
    await save_(); d = json.loads(await disk())
    ok("adds a withdrawal, typed without a minus", ones(d) == ones(start) + [("Tires", -123456, "2026-12-17", "main")], str(ones(d)[-1]))
    ok("nothing else in the file changes", same({**start, "one_off_items": 0}, {**d, "one_off_items": 0}) and (await said()).startswith("Saved on this phone"), await said())
    if EXE:
        with tempfile.TemporaryDirectory() as t:
            f = pathlib.Path(t) / "cashdays"; f.mkdir(); (f / "finance_config.json").write_text(await disk())
            out = subprocess.run([EXE, "balance", "--today", "2026-12-15", "--days", "30"], cwd=f, env={"XDG_DATA_HOME": t}, capture_output=True, text=True).stdout
            line = next(l for l in out.splitlines() if l.startswith("2026-12-17"))
        await tab("B"); await g.select_option("#acct", ""); mine = await g.inner_text('[data-date="2026-12-17"] .b'); await g.select_option("#acct", label="Main"); await tab("O")
        ok(f"the desktop program shows it with the same balance, {mine}", line.split("|")[3].strip() == mine and "Tires" in line, line)
    await g.locator(".o", has_text="Tires").click()
    ok("tapping it opens it, without a minus sign", await g.input_value("#fAmount") == "1234.56" and await g.is_checked("#fOut"))
    await fill("-1300"); await save_(); ok("a typed minus doesn't matter: still a withdrawal", ones(json.loads(await disk()))[-1][1] == -130000)
    await g.locator(".o", has_text="Tires").click(); await fill("60"); await save_(); ok("changing 1300 to 60 stays a withdrawal", ones(json.loads(await disk()))[-1][1] == -6000)
    await g.locator(".o", has_text="Tires").click(); await fill(deposit=True, acct="Savings", name="Tire refund"); await save_(); d = json.loads(await disk())
    ok("direction, account and name can be changed", ones(d)[-1] == ("Tire refund", 6000, "2026-12-17", "savings"), str(ones(d)[-1]))
    ok("and it moves to the other account's list", "Tire refund" not in await names())
    # A cleared one keeps its mark when edited.
    await tab("T"); await row("Rebate check").click(); await wait(300); await tab("O"); await g.locator(".o", has_text="Rebate check").click(); await fill("45"); await save_(); d = json.loads(await disk())
    ok("a cleared one stays cleared when its amount is fixed", "2026-12-14|main|[One-Off Deposit] Rebate check|4500" in d["cleared_transactions"] and key not in d["cleared_transactions"], str(d["cleared_transactions"]))
    await g.locator(".o", has_text="Rebate check").click(); n = len(d["one_off_items"]); await g.click("#fDelete"); await g.click("#fNo")
    ok("Delete asks first", len(json.loads(await disk())["one_off_items"]) == n and await g.is_visible("#fDelete"))
    if SHOTS: await g.click("#fDelete"); await g.screenshot(path=SHOTS + "/del.png"); await g.click("#fNo")
    await g.click("#fDelete"); await g.click("#fYes"); await wait(350); d = json.loads(await disk())
    ok("Yes deletes it, and its mark", len(d["one_off_items"]) == n - 1 and not any("Rebate" in k for k in d["cleared_transactions"]))
    await g.click("#add"); await fill("5", "Never mind"); await g.click("#fCancel"); ok("Cancel adds nothing", await disk() == json.dumps(d, indent=2, ensure_ascii=False) or len(json.loads(await disk())["one_off_items"]) == n - 1)
    # Both devices at once.
    await g.click("#add"); await fill("12", "Phone lunch"); other = json.loads(await disk()); other["one_off_items"].append(dict(account_id="main", name="Desktop lunch", amount=-900, date="2026-12-15")); await put(other)
    await save_(); d = json.loads(await disk()); ok("one added on each device at once: both are kept", {"Phone lunch", "Desktop lunch"} <= {o["name"] for o in d["one_off_items"]})
    await g.locator(".o", has_text="Phone lunch").click(); await fill("13"); d["one_off_items"] = [o for o in d["one_off_items"] if o["name"] != "Phone lunch"]; await put(d); await save_()
    ok("editing one the desktop just deleted: says so, adds nothing", "Not changed" in await said() and "Phone lunch" not in await disk(), await said())
    # Saved, but the check after it failed: trying again must not add it twice.
    await g.evaluate("""() => { const real = FileSystemFileHandle.prototype.getFile; let n = 0, armed = true;
        FileSystemFileHandle.prototype.getFile = function () { if (armed && ++n === 2) { armed = false; throw new DOMException("gone", "NotAllowedError"); } return real.call(this); }; }""")
    await g.click("#add"); await fill("7", "Only once"); await save_(); first = await said(); await wait(5600)
    ok("a save that can't be checked isn't added twice", sum(o["name"] == "Only once" for o in json.loads(await disk())["one_off_items"]) == 1 and "Saved" in await said(), first + " / " + await said())
    d = json.loads(await disk()); await g.evaluate("breakSaves = true"); await g.click("#add"); await fill("8", "To savings", acct="Savings"); await save_()
    d["accounts"] = [a for a in d["accounts"] if a["id"] != "savings"]; await g.evaluate("breakSaves = false"); await put(d); await g.click("#retry"); await wait(400)
    ok("adding to an account the desktop just removed: says so and carries on", "Not saved: That account" in await said(), await said())
    await g.click("#add"); await fill("3", "After that"); await save_(); ok("and the next one is saved", "After that" in await disk(), await said())
    print("\nAgenda: bills and income")
    await put(start); await wait(5600); await tab("A")
    async def desktop_agrees(what):
        """The desktop program reads what is on disk: the same totals on every day with something."""
        if not EXE: return
        with tempfile.TemporaryDirectory() as t:
            f = pathlib.Path(t) / "cashdays"; f.mkdir(); (f / "finance_config.json").write_text(await disk())
            out = subprocess.run([EXE, "balance", "--today", "2026-12-15", "--days", "214"], cwd=f, env={"XDG_DATA_HOME": t}, capture_output=True, text=True).stdout
        desk = {l.split("|")[0].strip(): l.split("|")[3].strip() for l in out.splitlines() if l[:2] == "20"}
        await tab("B"); await g.select_option("#acct", ""); mine = await g.eval_on_selector_all(".r", "r=>r.map(e=>[e.dataset.date,e.querySelector('.b').innerText])"); await g.select_option("#acct", label="Main"); await tab("A")
        wrong = [(d, b, desk.get(d)) for d, b in mine if d in desk and desk[d] != b]
        ok(f"{what}: the desktop program agrees on {len(mine)} days", len(mine) > 20 and not wrong, str(wrong[:3]))
    rl = lambda name, n=0: g.locator(".o", has_text=name).nth(n)
    async def rsave(): await g.click("#rSave"); await wait(350)
    async def j(): return json.loads(await disk())
    if SHOTS: await g.screenshot(path=SHOTS + "/agenda.png")
    txt = await rl("Mortgage").inner_text(); ok("says when a bill falls and when it's next", "Monthly, the 15th. Next Dec 15" in txt, txt)
    ok("income is listed apart from bills", "Pension" in await g.inner_text("#rows") and (await g.locator("h2").all_inner_texts())[1:3] == ["Bills\n(7)\n+ Add a bill", "Income\n(1)\n+ Add income"], str(await g.locator("h2").all_inner_texts()))
    # A change that only touches dates to come is saved right away.
    await rl("Phone").click(); ok("opens with a plain amount", await g.input_value("#rAmount") == "45.00" and await g.is_disabled("#rKind"))
    if SHOTS: await g.screenshot(path=SHOTS + "/rform.png")
    await g.fill("#rAmount", "-50"); await rsave(); d = await j(); ph = [x for x in d["fixed_payments"] if x["name"] == "Phone"]
    ok("a future bill is changed without questions, minus or not", len(ph) == 1 and ph[0]["amount"] == 5000 and not await g.is_visible("#rform"), str(ph))
    ok("nothing else in the file changes", same({**start, "fixed_payments": 0}, {**d, "fixed_payments": 0}) and len(d["fixed_payments"]) == len(start["fixed_payments"]))
    await desktop_agrees("after a change")
    # One with past dates: shows today's balance and offers to keep the past.
    await tab("B"); bal = await today_balance(); await tab("A"); await rl("Electric").click(); await g.fill("#rAmount", "200"); await g.click("#rSave"); await wait(150)
    ask_ = await g.inner_text("#rSure"); ok("a bill with past dates: asks, and shows today's balance before and after", f"{bal} becomes {float(bal) - 55:.2f}" in ask_ and await disk() == json.dumps(d, indent=2, ensure_ascii=False), ask_)
    if SHOTS: await g.screenshot(path=SHOTS + "/rask.png")
    await g.click("#rBack"); ok("Back returns to the form with what was typed", await g.input_value("#rAmount") == "200" and await g.is_visible("#rSave"))
    await g.click("#rSave"); await g.click("#rKeep"); await wait(350); d = await j(); el_ = [(x["amount"], x["from_date"], x["to_date"]) for x in d["fixed_payments"] if x["name"] == "Electric"]
    ok("Keep the past: the old one ends today, the new one starts tomorrow", el_ == [(14500, None, "2026-12-15"), (20000, "2026-12-16", None)], str(el_))
    await tab("B"); ok("and today's balance hasn't moved", await today_balance() == bal); await tab("A")
    ok("the old one is at the end of the list, marked ended later on", await g.locator(".o", has_text="Electric").count() == 2)
    await desktop_agrees("after keeping the past")
    await put(start); await wait(5600); await rl("Electric").click(); await g.fill("#rAmount", "200"); await g.click("#rSave"); await g.click("#rAll"); await wait(350); d = await j()
    ok("Change the past too: one rule, new amount", [x["amount"] for x in d["fixed_payments"] if x["name"] == "Electric"] == [20000])
    await tab("B"); ok("and today's balance changes as shown", f"{float(await today_balance()):.2f}" == f"{float(bal) - 55:.2f}"); await tab("A")
    # A cleared paycheck keeps counting.
    await put(start); await wait(5600); await rl("Pension").click(); await g.fill("#rName", "Teacher pension"); await rsave(); d = await j()
    ok("renaming a paycheck: past ones stay cleared, so nothing is asked", not await g.is_visible("#rform") and "2026-12-01|main|[Monthly Income] Teacher pension|185000" in d["cleared_transactions"], str(d["cleared_transactions"]))
    # Adding.
    for kind, fill_, when in [
        ("quarterly_payments", {"#rDay2": "20", "select#rStartMonth": "2"}, "Feb, May, Aug, Nov, the 20th. Next Feb 20, 2027"),
        ("yearly_payments", {"#rDay2": "2", "select#rMonth": "3"}, "Yearly, Mar 2. Next Mar 2, 2027"),
        ("semiannual_payments", {"#rDay2": "11", "select#rStartMonth": "1"}, "Jan, Jul, the 11th. Next Jan 11, 2027"),
        ("biweekly_payments", {"#rStart": "2026-12-18"}, "Every 2 weeks, Fri. Next Dec 18"),
        ("weekly_incomes", {"#rStart": "2026-12-17"}, "Every week, Thu. Next Dec 17"),
        ("semimonthly_incomes", {"#rDayA": "18", "#rDayB": "31"}, "Monthly, the 18th and 31st. Next Dec 18"),
        ("biweekly_incomes", {"#rStart": "2026-12-24"}, "Every 2 weeks, Thu. Next Dec 24"),
        ("social_security_incomes", {"#rBirth": "25"}, "Social Security, 4th Wednesday. Next Dec 23"),
    ]:
        await g.click("#addBill" if "payments" in kind else "#addPay"); await g.select_option("#rKind", kind); await g.fill("#rAmount", "12.34"); await g.fill("#rName", "New " + kind)
        for k, v in fill_.items(): await (g.select_option(k, v) if k.startswith("select") else g.fill(k, v))
        if SHOTS and kind == "social_security_incomes": await g.screenshot(path=SHOTS + "/ss.png")
        await rsave(); got = await rl("New " + kind).inner_text() if await rl("New " + kind).count() else await g.inner_text("#rform"); ok(f"adds {kind.replace('_', ' ')}", when in got and len((await j())[kind]) == 1, got)
    await desktop_agrees("after adding 8 kinds")
    await g.click("#addBill"); await g.fill("#rAmount", "30"); await g.fill("#rName", "Gym"); await g.fill("#rDay", "4"); await g.click("#rSave"); await wait(150)
    ok("a new bill with a past date asks too", await g.inner_text("#rKeep") == "Start it tomorrow"); await g.click("#rKeep"); await wait(350)
    ok("and can start tomorrow", [x["from_date"] for x in (await j())["fixed_payments"] if x["name"] == "Gym"] == ["2026-12-16"])
    for box_, v, want in [("#rDay", "32", "1 to 31"), ("#rDay", "", "1 to 31"), ("#rName", " ", "Enter a name"), ("#rAmount", "x", "isn't an amount"), ("#rAmount", "0", "Enter an amount")]:
        await g.click("#addBill"); await g.fill("#rAmount", "5"); await g.fill("#rName", "Z"); await g.fill("#rDay", "28"); await g.fill(box_, v); await rsave()
        ok(f"{box_[2:]} {v!r} is refused", want in await g.inner_text("#rMsg"), await g.inner_text("#rMsg")); await g.click("#rCancel")
    # Skipping payments of every kind of bill.
    before = await j(); chip = lambda d: g.locator(f'#rSkips button[data-date="{d}"]')
    await rl("Mortgage").click(); await g.click("#rSkipBox summary"); await wait(80); dates = await g.locator("#rSkips button").evaluate_all("l => l.map(b => b.dataset.date)")
    ok("Skip a payment offers the next six due dates", len(dates) == 6 and "2027-01-15" in dates, str(dates)); await chip("2027-01-15").click(); ok("a tap marks it skipped", await chip("2027-01-15").get_attribute("aria-pressed") == "true" and "(1 skipped)" in await g.inner_text("#rSkipCount"))
    if SHOTS: await g.evaluate("document.getElementById('rSkipBox').scrollIntoView()"); await g.screenshot(path=SHOTS + "/skip.png")
    await g.fill("#rSkip", "2027-05-16"); await g.click("#rSkipAdd"); ok("another date must be a due date", "isn't due on May 16" in await g.inner_text("#rMsg")); await g.fill("#rSkip", "2027-10-15"); await g.click("#rSkipAdd"); await rsave()
    got = [x["skip_dates"] for x in (await j())["fixed_payments"] if x["name"] == "Mortgage"]; ok("both are saved", got == [["2027-01-15", "2027-10-15"]], str(got)); ok("the list says what is skipped", "Skipping Jan 15, 2027 and Oct 15, 2027" in await rl("Mortgage").inner_text(), await rl("Mortgage").inner_text())
    await rl("Mortgage").click(); await g.click("#rSkipBox summary"); await wait(80); await chip("2027-01-15").click(); await chip("2027-10-15").click(); await rsave(); ok("and can be put back", same(await j(), before))
    plan = json.loads(json.dumps(before)); plan["yearly_payments"] = [dict(account_id="main", name="SkY", amount=1100, month=2, day=10)]; plan["semiannual_payments"] = [dict(account_id="main", name="SkS", amount=2200, start_month=2, day=10)]; plan["quarterly_payments"] = [dict(account_id="main", name="SkQ", amount=3300, start_month=1, day=10)]; plan["biweekly_payments"] = [dict(account_id="main", name="SkB", amount=4400, start_date="2026-12-30")]; await put(plan); await wait(5600)
    for name, kind, d in (("SkY", "yearly_payments", "2027-02-10"), ("SkS", "semiannual_payments", "2027-02-10"), ("SkQ", "quarterly_payments", "2027-01-10"), ("SkB", "biweekly_payments", "2027-01-13")):
        await rl(name).click(); await g.click("#rSkipBox summary"); await wait(80); await chip(d).click(); await rsave(); ok(f"{kind.replace('_', ' ')}: {d} is skipped", [x.get("skip_dates") for x in (await j())[kind]] == [[d]] and "Skipping" in await rl(name).inner_text(), str((await j())[kind]))
    ok("long descriptions wrap and stay clear of the amount", await g.evaluate("innerWidth === 390 && [...document.querySelectorAll('.o')].every(o => { const d = o.querySelector('.d'), a = o.querySelector('.a'); return !d || d.scrollWidth <= d.clientWidth + 1 && d.getBoundingClientRect().right <= a.getBoundingClientRect().left; })"))
    await desktop_agrees("with a payment of every kind skipped"); n = await g.evaluate("ask({ op: 'transactions', text, today: today(), account: 'main', range: '2027-01-01..2027-02-28', search: 'sk' }).rows.map(r => r.date + ' ' + r.name)")
    ok("only the skipped ones are gone", "2027-02-10 SkY" not in n and "2027-01-10 SkQ" not in n and "2027-01-13 SkB" not in n and "2027-01-27 SkB" in n, str(n)); await put(before); await wait(5600)
    await g.click("#addPay"); ok("income has no skips", not await g.is_visible("#rSkipBox")); await g.click("#rCancel")
    # Deleting.
    await rl("New weekly").click(); await g.click("#rDelete"); ok("Delete asks first", await g.inner_text("#rAll") == "Yes, delete it" and not await g.is_visible("#rKeep")); await g.click("#rAll"); await wait(350)
    ok("and deletes it", (await j())["weekly_incomes"] == [])
    await rl("Electric").click(); await g.click("#rDelete"); ok("one with past dates can be stopped instead", "keep the past" in await g.inner_text("#rKeep")); await g.click("#rKeep"); await wait(350)
    ok("stopped after today", [x["to_date"] for x in (await j())["fixed_payments"] if x["name"] == "Electric"] == ["2026-12-15"])
    await desktop_agrees("after deleting and stopping")
    # One that has already ended.
    d = json.loads(json.dumps(start)); next(x for x in d["fixed_payments"] if x["name"] == "Electric")["to_date"] = "2026-12-12"; await put(d); await wait(5600)
    txt = await rl("Electric").inner_text(); ok("an ended bill says so in the list", "Ended Dec 12" in txt, txt)
    await rl("Electric").click(); ok("and in its form, with the To date showing", "ended Dec 12" in await g.inner_text("#rOver2") and await g.input_value("#rTo") == "2026-12-12")
    await g.fill("#rAmount", "200"); await g.click("#rSave"); await wait(150)
    ok("changing it explains, and doesn't offer tomorrow", "no dates after today" in await g.inner_text("#rAsk") and not await g.is_visible("#rKeep") and await g.inner_text("#rMsg") == "", await g.inner_text("#rSure"))
    if SHOTS: await g.screenshot(path=SHOTS + "/ended.png")
    await g.click("#rBack"); await g.fill("#rTo", ""); await g.click("#rSave"); await wait(150); ok("with the To date cleared it can start again tomorrow", await g.is_visible("#rKeep")); await g.click("#rKeep"); await wait(350)
    got = [(x["amount"], x["from_date"], x["to_date"]) for x in (await j())["fixed_payments"] if x["name"] == "Electric"]
    ok("and its past stays as it was", got == [(14500, None, "2026-12-12"), (20000, "2026-12-16", None)], str(got))
    await g.locator(".o.over", has_text="Electric").click(); await g.click("#rDelete"); ok("deleting an ended one doesn't offer to stop it", not await g.is_visible("#rKeep") and "already ended" in await g.inner_text("#rAsk")); await g.click("#rBack"); await g.click("#rCancel")
    # Both devices, and a bad date.
    await rl("Phone").click(); await g.fill("#rAmount", "77"); d = await j(); next(x for x in d["fixed_payments"] if x["name"] == "Phone")["amount"] = 6600; await put(d); await rsave()
    ok("a bill the desktop changed meanwhile isn't overwritten, and it says so", [x["amount"] for x in (await j())["fixed_payments"] if x["name"] == "Phone"] == [6600] and "Not changed" in await said(), await said())
    d = json.loads(json.dumps(start)); next(x for x in d["fixed_payments"] if x["name"] == "Phone")["from_date"] = "2026-13-01"; await put(d); await wait(5600)
    ok("a bad date from the desktop: says so and Agenda still works", "can't be worked out" in await g.inner_text("#notes") and "not valid" in await rl("Phone").inner_text(), await g.inner_text("#notes"))
    await rl("Phone").click(); await g.evaluate("document.querySelector('#rform details').open = true"); await g.fill("#rFrom", "2026-12-01"); await rsave()
    if await g.is_visible("#rAll"): await g.click("#rAll"); await wait(350)
    ok("and it can be fixed on the phone", "can't be worked out" not in await g.inner_text("#notes") and [x["from_date"] for x in (await j())["fixed_payments"] if x["name"] == "Phone"] == ["2026-12-01"], await g.inner_text("#notes"))
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    await rl("Phone").click(); ok("largest text: the form fits", await g.evaluate("(() => { const f = document.getElementById('rform'), b = f.getBoundingClientRect(); return b.left >= 0 && b.right <= innerWidth && b.bottom <= innerHeight + 1 && f.scrollWidth <= f.clientWidth + 1; })()")); await g.click("#rCancel")
    ok("and the list and four tabs do too", await g.evaluate("document.documentElement.scrollWidth<=innerWidth && [...document.querySelectorAll('nav button')].every(b => b.scrollWidth <= b.clientWidth && b.getBoundingClientRect().right <= innerWidth)"))
    for _ in range(15): await g.evaluate("size(view.size - 1)")
    print("\nTransfers and accounts")
    await put(start); await wait(5600); await tab("A")
    async def msave(): await g.click("#mSave"); await wait(350)
    async def asave(): await g.click("#aSave"); await wait(350)
    acct = lambda name: g.locator(".o", has_text=name).last
    heads = [" ".join(h.split("\n")[:2]) for h in await g.locator("h2").all_inner_texts()]; ok("Agenda goes on with transfers and accounts", heads[1:] == ["Bills (7)", "Income (1)", "Transfers (1)", "Accounts (2)"], str(heads))
    txt = await rl("Save").inner_text(); ok("a transfer shows its date, both accounts and the direction", "Tue, Dec 15. Main to Savings" in txt and "-200.00" in txt, txt)
    await tab("B"); bal = await today_balance(); await tab("A"); txt = await acct("Main").inner_text(); ok(f"an account shows the same balance as Balances, {bal}", bal in txt, txt)
    if SHOTS: await g.locator("#addAcct").scroll_into_view_if_needed(); await g.screenshot(path=SHOTS + "/moves.png")
    await g.click("#addMove"); ok("a new transfer starts from this account, today", await g.input_value("#mFrom") == "main" and await g.input_value("#mTo") == "savings" and await g.input_value("#mDate") == "2026-12-15")
    await msave(); ok("no amount: asks for one", "Enter an amount" in await g.inner_text("#mMsg"))
    await g.fill("#mAmount", "-75.5"); await g.fill("#mDate", "2026-12-20")
    if SHOTS: await g.screenshot(path=SHOTS + "/mform.png")
    await msave(); d = await j()
    ok("adds it; without a name it's called Transfer", d["transfers"][-1] == dict(name="Transfer", from_account="main", to_account="savings", amount=7550, date="2026-12-20"), str(d["transfers"][-1]))
    ok("nothing else in the file changes", same({**start, "transfers": 0}, {**d, "transfers": 0}) and len(d["transfers"]) == len(start["transfers"]) + 1)
    await rl("Dec 20. Main to Savings").click(); await g.focus("#mFrom"); await g.select_option("#mFrom", "savings"); ok("picking the same account twice swaps them", await g.input_value("#mTo") == "main")
    await g.fill("#mName", "Back again"); await g.fill("#mDate", "2026-12-14"); await msave(); d = await j(); ok("can be changed", d["transfers"][-1] == dict(name="Back again", from_account="savings", to_account="main", amount=7550, date="2026-12-14"), str(d["transfers"][-1]))
    await tab("B"); ok("one with a past date moves today's balance", round(float(await today_balance()) - float(bal), 2) == 75.5); await tab("A")
    await desktop_agrees("after transfers")
    await g.select_option("#acct", label="Savings"); ok("the other account sees it the other way round", "-75.50" in await rl("Back again").inner_text()); await g.select_option("#acct", label="Main")
    await rl("Back again").click(); await g.fill("#mDate", "2026-11-20"); ok("before the Anchor Date: says it won't count", "won't count" in await g.inner_text("#mNote")); await g.click("#mCancel")
    await rl("Back again").click(); await g.click("#mDelete"); ok("Delete asks first", len((await j())["transfers"]) == 2 and await g.is_visible("#mSure")); await g.click("#mYes"); await wait(350); ok("and deletes it", (await j())["transfers"] == start["transfers"])
    # Accounts.
    await g.click("#addAcct"); await asave(); ok("an account needs a name", "Enter a name" in await g.inner_text("#aMsg"))
    await g.fill("#aName", "savings"); await asave(); ok("and not one that's taken", "already have an account" in await g.inner_text("#aMsg"))
    await g.fill("#aName", "Credit card"); await g.fill("#aStart", "-$120.25")
    if SHOTS: await g.screenshot(path=SHOTS + "/aform.png")
    await asave(); d = await j(); ok("adds one that is owed on", d["accounts"] == start["accounts"] + [dict(id="creditcard", name="Credit card", starting_balance=-12025)] and same({**start, "accounts": 0}, {**d, "accounts": 0}), str(d["accounts"]))
    ok("it's in the account list at once", "Credit card" in await g.eval_on_selector_all("#acct option", "o=>o.map(e=>e.text)") and "-120.25" in await acct("Credit card").inner_text())
    await g.select_option("#acct", label="Credit card"); await g.click("#addBill"); ok("and bills can go in it", await g.input_value("#rAcct") == "creditcard"); await g.fill("#rAmount", "10"); await g.fill("#rName", "Card fee"); await g.fill("#rDay", "28"); await rsave()
    await g.click("#addMove"); ok("transfers too", await g.input_value("#mFrom") == "creditcard"); await g.select_option("#mFrom", "main"); await g.select_option("#mTo", "creditcard"); await g.fill("#mAmount", "120.25"); await msave()
    ok("paying it off from Main", "0.00" in await acct("Credit card").inner_text(), await acct("Credit card").inner_text())
    await desktop_agrees("with a third account")
    await acct("Credit card").click(); ok("an account in use isn't removed on the phone", not await g.is_visible("#aDelete") and "use the desktop" in await g.inner_text("#aNote")); await g.fill("#aName", "Visa"); await asave(); d = await j()
    ok("renaming keeps everything in it", d["accounts"][2] == dict(id="creditcard", name="Visa", starting_balance=-12025) and any(x["account_id"] == "creditcard" for x in d["fixed_payments"]))
    await g.click("#addAcct"); await g.fill("#aName", "Oops"); await g.fill("#aStart", "5"); await asave(); await acct("Oops").click(); await g.click("#aDelete"); ok("an unused one can be removed, after asking", "Its 5.00 goes with it" in await g.inner_text("#aAsk")); await g.click("#aYes"); await wait(350); ok("and is gone", [a["name"] for a in (await j())["accounts"]] == ["Main", "Savings", "Visa"])
    # Used by the desktop while the question is open.
    await g.click("#addAcct"); await g.fill("#aName", "Spare"); await asave(); await acct("Spare").click(); await g.click("#aDelete"); d = await j(); d["one_off_items"].append(dict(account_id="spare", name="In Spare", amount=-100, date="2026-12-16")); await put(d); await g.click("#aYes"); await wait(400)
    ok("not if the desktop just put something in it", any(a["id"] == "spare" for a in (await j())["accounts"]) and "uses that account" in await said(), await said())
    one = json.loads(json.dumps(start)); one["accounts"] = one["accounts"][:1]; one["transfers"] = []; await put(one); await wait(5600)
    ok("with one account: explains, and offers no transfer", "Add a second account" in await g.inner_text("#rows") and await g.locator("#addMove").count() == 0)
    await put(start); await wait(5600)
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    fits = "(id => { const f = document.getElementById(id), b = f.getBoundingClientRect(); return b.left >= 0 && b.right <= innerWidth && b.bottom <= innerHeight + 1 && f.scrollWidth <= f.clientWidth + 1; })"
    await g.click("#addMove"); a_ = await g.evaluate(fits + "('mform')"); await g.click("#mCancel"); await g.click("#addAcct"); b_ = await g.evaluate(fits + "('aform')"); await g.click("#aCancel")
    ok("largest text: both forms and the list fit", a_ and b_ and await g.evaluate("document.documentElement.scrollWidth<=innerWidth"))
    for _ in range(15): await g.evaluate("size(view.size - 1)")
    print("\nBill reminder")
    await put(start); await wait(5600); await tab("B")
    if SHOTS: await g.screenshot(path=SHOTS + "/bill.png")
    await g.click("#billsSee"); ok("its Transactions button goes there", await g.get_attribute("#tabT", "aria-current") == "page" and not await g.is_visible("#billsSee")); await tab("B")
    other = json.loads(json.dumps(start)); other["one_off_items"].append(dict(account_id="main", name="Just came due", amount=-100, date="2026-12-15")); await put(other)
    await g.click("#billsNo"); await wait(400); d = json.loads(await disk()); rem = d["dismissed_reminders"]
    ok("Dismiss saves the same marks as the desktop", "2026-12-15|main|[Fixed Payment] Mortgage|-95000" in rem and same({**other, "dismissed_reminders": 0}, {**d, "dismissed_reminders": 0}), str(rem))
    ok("a bill the desktop added meanwhile still gets its reminder", "Just came due" in await g.inner_text(".bill") and "Mortgage" not in await g.inner_text(".bill"))
    await g.click("#billsNo"); await wait(400); ok("the banner goes away", await g.locator(".bill").count() == 0)
    await tab("T"); ok("the bills themselves stay, not cleared", not await ticked("Mortgage")); await tab("O")
    await put(start); await wait(5600); ok("it's back when the file says so", await g.locator(".bill").count() == 1)
    await put({**start, "bill_banner_enabled": False}); await wait(5600); ok("no banner when it's switched off in the desktop's Settings", await g.locator(".bill").count() == 0)
    await put(start); await wait(5600)
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    await g.click("#add"); ok("largest text: the form fits the screen", await g.evaluate("(() => { const b = document.getElementById('form').getBoundingClientRect(); return b.left >= 0 && b.right <= innerWidth && b.bottom <= innerHeight + 1 && document.getElementById('form').scrollWidth <= document.getElementById('form').clientWidth + 1; })()"))
    if SHOTS: await g.screenshot(path=SHOTS + "/formbig.png")
    await g.click("#fCancel"); ok("and so do the tabs", await g.evaluate("document.documentElement.scrollWidth<=innerWidth && [...document.querySelectorAll('nav button')].every(b => b.scrollWidth <= b.clientWidth && b.getBoundingClientRect().right <= innerWidth)"))
    for _ in range(15): await g.evaluate("size(view.size - 1)")

    print("\nAdd up")
    await put(start); await wait(5600); await g.select_option("#acct", label="Main"); await tab("B"); ok("the button is only on Transactions", not await g.is_visible("#addUp")); await tab("T"); await g.evaluate("view.range = 'all'; view.hide = false; draw()")
    here = await disk(); say_ = lambda: g.inner_text("#sumText"); n = await g.locator(".t").count()
    await g.click("#addUp"); ok("Add up shows the same list without the cleared boxes", await g.locator(".t").count() == n and await g.locator("#rows input").count() == 0 and "Tap what you want" in await say_())
    sel = lambda: g.locator(".t.sel").count()
    await row("Car insurance").click(); await row("Internet").click(); await row("Pension").click(); txt = await say_()
    ok("three taps: count, net, withdrawals and deposits", txt == "3 selected: +1652.50\nWithdrawals -197.50, deposits +1850.00" and await sel() == 3, txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/addup.png")
    await row("Pension").click(); txt = await say_(); ok("a second tap takes one out again", txt.startswith("2 selected: -197.50"), txt)
    ok("nothing is marked cleared and the file isn't touched", await disk() == here)
    await g.click("#sumClear"); ok("Clear starts over", await sel() == 0 and "Tap what you want" in await say_() and await g.is_visible("#sum"))
    async def hold(loc, ms=700, move=0):
        await loc.scroll_into_view_if_needed(); q = await loc.bounding_box(); x, y = q["x"] + 150, q["y"] + q["height"] / 2; await g.mouse.move(x, y); await g.mouse.down()
        if move: await g.mouse.move(x, y + move, steps=4)
        await wait(ms); await g.mouse.up(); await wait(50)
    await g.locator(".t").nth(1).click(); await hold(g.locator(".t").nth(5)); want = await g.evaluate("[...document.querySelectorAll('.t')].slice(1, 6).reduce((n, l) => n + l.item.amount, 0)"); txt = await say_()
    ok("press and hold takes everything from the last pick to there", await sel() == 5 and txt.startswith(f"5 selected: {want/100:+.2f}"), txt)
    await hold(g.locator(".t").nth(0)); ok("upwards too", await sel() == 6); await hold(g.locator(".t").nth(8), move=30); ok("moving the finger (scrolling) isn't a press and hold", await sel() == 6, str(await sel()))
    # A real touch, as on the phone.
    cdp = await g.context.new_cdp_session(g); q = await g.locator(".t").nth(7).bounding_box(); pt = [dict(x=q["x"] + 150, y=q["y"] + 15)]
    await cdp.send("Input.dispatchTouchEvent", dict(type="touchStart", touchPoints=pt)); await wait(900); await cdp.send("Input.dispatchTouchEvent", dict(type="touchEnd", touchPoints=[])); await wait(400); ok("with a finger too, and lifting it doesn't undo the row", await sel() == 8, str(await sel()))
    # Picks across searches, accounts and calendar days.
    await g.click("#sumClear"); await row("Internet").click(); await g.evaluate("document.getElementById('find').value = 'plumber'; draw()"); await row("Plumber").click(); txt = await say_(); ok("picks stay through a search, and say they're not shown", txt.startswith("2 selected: -1185.00") and "(1 not shown here)" in txt, txt)
    await g.evaluate("document.getElementById('find').value = ''; draw()"); await tab("C"); ok("the bar is out of the way on other tabs", not await g.is_visible("#sum")); await g.locator('.sq[data-day="2026-12-14"]').click(); await row("Rebate check").click(); txt = await say_(); ok("and can be added to from a Calendar day", txt.startswith("3 selected: -1145.00"), txt); await g.click("#dayAll")
    d = await j(); d["one_off_items"] = [x for x in d["one_off_items"] if x["name"] != "Plumber"]; await put(d); await wait(5600); txt = await say_(); ok("one the desktop deletes meanwhile stops counting", txt.startswith("2 selected: -25.00"), txt)
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    ok("largest text fits, and the last row can be scrolled clear of the bar", await g.evaluate("(() => { scrollTo(0, 1e6); const l = [...document.querySelectorAll('.t')].pop().getBoundingClientRect(), f = document.querySelector('footer').getBoundingClientRect(); return document.documentElement.scrollWidth <= innerWidth && l.bottom <= f.top + 1; })()"))
    if SHOTS: await g.screenshot(path=SHOTS + "/addbig.png")
    for _ in range(15): await g.evaluate("size(view.size - 1)")
    await g.click("#sumDone"); ok("Done brings the cleared boxes back", await g.locator("#rows input").count() > 0 and await g.is_visible("#addUp") and not await g.is_visible("#sum") and await sel() == 0)
    await row("Internet").click(); await wait(400); ok("and a tap marks cleared again", await ticked("Internet") != ("Internet" in str(start["cleared_transactions"])))
    await g.click("#addUp"); ok("the next time starts empty", "Tap what you want" in await say_()); await g.click("#sumDone"); await g.evaluate("view.range = ''; draw()")

    print("\nClearing early")
    soon = json.loads(json.dumps(start)); soon["one_off_items"] += [dict(account_id="main", name="Early pay", amount=50000, date="2026-12-18"), dict(account_id="main", name="Early rent", amount=-30000, date="2026-12-19")]
    await put(soon); await wait(5600); await g.select_option("#acct", label="Main"); await tab("B"); bal0 = float(await today_balance()); at_ = lambda d: g.locator(f'.r[data-date="{d}"] .b').inner_text(); d19 = await at_("2026-12-19")
    await tab("T"); await row("Early pay").click(); await wait(400); d = await j(); ok("a deposit ticked before its date: the file keeps the day", d["cleared_early"] == {"2026-12-18|main|[One-Off Deposit] Early pay|50000": "2026-12-15"}, str(d.get("cleared_early"))); txt = await row("Early pay").inner_text(); ok("the row says when it counts", "Counts Dec 15" in txt, txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/early.png")
    await tab("B"); ok("it counts today", float(await today_balance()) == bal0 + 500); txt = await g.inner_text(".r.now"); ok("and is listed today, with its own date", "Early pay (early, due Dec 18)" in txt, txt)
    await tab("T"); await row("Early rent").click(); await wait(400); await tab("B"); ok("a bill the same way", float(await today_balance()) == bal0 + 200); ok("from its own date on, nothing is different", await at_("2026-12-20") is not None and float(await at_("2026-12-20")) == float(d19) - 45, await at_("2026-12-20"))
    if SHOTS: await g.screenshot(path=SHOTS + "/earlyb.png")
    await desktop_agrees("with a deposit and a bill cleared early")
    await tab("C"); txt = await g.locator('.j[data-day="2026-12-15"]').inner_text(); ok("the Calendar has them today", "Early rent (early, due Dec 19)" in txt and await g.locator('.j[data-day="2026-12-19"]').count() == 0, txt); await g.locator('.sq[data-day="2026-12-15"]').click(); ok("and the day's list too", "Early pay" in await g.inner_text("#rows") and "Mortgage" in await g.inner_text("#rows")); await g.click("#dayAll")
    await row("Early pay").click(); await wait(300); await row("Early rent").click(); await wait(400); ok("unticked: the file is as it was", same(await j(), soon)); await tab("B"); ok("and so is the balance", float(await today_balance()) == bal0)
    await put(start); await wait(5600)

    print("\nSearch, and swiping off what isn't wanted")
    many = json.loads(json.dumps(start)); many["one_off_items"] += [dict(account_id="main", name=n, amount=a, date=d) for n, a, d in (("Walmart groceries", -8123, "2026-12-02"), ("WALMART oil change", -4500, "2026-12-05"), ("Walmart groceries", -6010, "2026-12-16"), ("Refund from Walmart", 2000, "2026-12-13"), ("Walmart groceries", -9900, "2027-01-20"), ("Grocery outlet", -3000, "2026-12-13"))]
    await put(many); await wait(5600); await g.select_option("#acct", label="Main"); await tab("T"); await g.evaluate("view.range = ''; view.hide = true; draw()")
    names = lambda: g.locator(".t .n").all_inner_texts(); bar = lambda: g.inner_text("#sumText"); here = await disk()
    ok("a search button on Transactions", await g.is_visible("#seekGo") and not await g.is_visible("#find")); await g.click("#seekGo"); await g.fill("#find", "walm"); await wait(80)
    ok("finds any part of the name on all dates, not only the last 7 days on", len(await names()) == 5 and (await g.locator(".t .d").first.inner_text()) == "Wed 2", str(await names())); txt = await bar(); ok("with the total at the bottom", txt == "5 found: -265.33\nWithdrawals -285.33, deposits +20.00", txt)
    ok("and says which account and dates", "Main, Dec 1" in await g.inner_text("#notes"), await g.inner_text("#notes"))
    await g.fill("#find", "groc wal"); ok("words in any order", len(await names()) == 3, str(await names())); await g.fill("#find", "pension"); ok("cleared ones show too, even with Hide cleared on", await g.locator(".t.done").count() > 0); await g.fill("#find", "zzz"); ok("nothing found: says so", "Nothing matches" in await g.inner_text("#rows") and "0 found" in await bar()); await g.fill("#find", "walm"); await wait(80)
    cdp = await g.context.new_cdp_session(g)
    async def finger(loc, dx, dy=0, ms=12):
        q = await loc.bounding_box(); x, y = q["x"] + q["width"] / 2, q["y"] + q["height"] / 2; f = lambda t, p: cdp.send("Input.dispatchTouchEvent", dict(type=t, touchPoints=p))
        await f("touchStart", [dict(x=x, y=y)])
        for k in range(1, 11): await f("touchMove", [dict(x=x + dx * k / 10, y=y + dy * k / 10)]); await wait(ms)
        await f("touchEnd", []); await wait(450)
    at = lambda n: g.locator(".t").nth(n)
    await finger(at(1), 170); txt = await bar(); ok("a swipe takes one off, and the total follows", "WALMART oil change" not in await names() and txt.startswith("4 found: -220.33") and "(1 swiped off)" in txt, txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/seek.png")
    await finger(at(1), -170); ok("to the left works too", "Refund from Walmart" not in await names() and (await bar()).startswith("3 found: -240.33"), await bar())
    await finger(at(0), 30, ms=60); ok("a small nudge doesn't", len(await names()) == 3 and await at(0).evaluate("e => e.style.transform") == ""); await finger(at(0), 8, -60); ok("nor does scrolling", len(await names()) == 3)
    ok("nothing is marked cleared, and the file isn't touched", await disk() == here)
    await g.click("#offUndo"); ok("Undo puts the last one back", (await bar()).startswith("4 found: -220.33")); await finger(at(1), 170)
    await g.click("#addUp"); await at(0).click(); await finger(at(1), 170); txt = await bar(); ok("works together with Add up", txt.startswith("1 selected: -81.23") and len(await names()) == 2, txt); await finger(at(0), 170); ok("a picked one that is swiped off stops counting", "Tap what you want" in await bar()); await g.click("#sumDone")
    await at(0).click(); await wait(400); ok("a plain tap still marks cleared", "2027-01-20|main" in str(json.loads(await disk())["cleared_transactions"])); ok("every item is still in the data", same(json.loads(await disk())["one_off_items"], many["one_off_items"]))
    await wait(5600); ok("what was swiped off stays off when the page looks for changes", len(await names()) == 1)
    await g.fill("#find", "walma"); ok("typing something else starts over", len(await names()) == 5); await g.click("#seekX"); ok("Close brings the normal list back", not await g.is_visible("#find") and not await g.is_visible("#sum") and "Mortgage" in str(await names()))
    await finger(row("Mortgage"), 170); ok("no swiping without a search", "Mortgage" in str(await names()) and await at(0).evaluate("e => e.style.transform") == "")
    # By month and by dates.
    await g.click("#seekGo"); ok("search starts with all dates", await g.input_value("#whenKind") == "" and not await g.is_visible("#whenMonth") and not await g.is_visible("#whenFrom"))
    await g.select_option("#whenKind", "month"); await wait(80); days = await g.locator(".t").evaluate_all("l => l.map(e => e.dataset.key.slice(0, 7))"); every = await g.evaluate("ask({ op: 'transactions', text, today: today(), account: 'main', range: '2026-12' }).rows.length")
    ok("One month, with no words: everything in this month", set(days) == {"2026-12"} and len(days) == every and "Dec 1 to Dec 31" in await g.inner_text("#notes"), f"{len(days)} of {every} " + await g.inner_text("#notes")); tot = await bar()
    if SHOTS: await g.screenshot(path=SHOTS + "/month.png")
    await g.fill("#find", "walm"); await wait(80); txt = await bar(); ok("with words: only those, in that month", txt.startswith("4 found: -166.33"), txt)
    await g.fill("#whenMonth", "2027-01"); await wait(80); txt = await bar(); ok("another month", txt.startswith("1 found: -99.00"), txt); await g.fill("#whenMonth", "2028-07"); await g.fill("#find", "pension"); await wait(80); ok("even one past Days ahead", (await bar()).startswith("1 found: +1850.00"), await bar())
    await g.select_option("#whenKind", "dates"); ok("Dates I enter starts with this month so far", await g.input_value("#whenFrom") == "2026-12-01" and await g.input_value("#whenTo") == "2026-12-15"); await g.fill("#find", "walm"); await g.fill("#whenFrom", "2026-12-05"); await g.fill("#whenTo", "2026-12-16"); await wait(80); txt = await bar(); ok("both dates count", txt.startswith("3 found: -85.10"), txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/dates.png")
    await finger(at(0), 170); txt = await bar(); ok("swiping works here too", txt.startswith("2 found: -40.10") and "(1 swiped off)" in txt, txt)
    await g.fill("#whenTo", "2026-12-01"); await wait(80); ok("dates the wrong way round: says so", "From date is after" in await g.inner_text("#rows"), await g.inner_text("#rows")); await g.fill("#whenTo", ""); await wait(80); ok("a blank To goes on to the end", (await bar()).startswith("4 found: -184.10"), await bar())
    await g.fill("#whenFrom", "0202-12-05"); await wait(80); ok("a mistyped year: says so, and the page stays open", "Check the dates" in await g.inner_text("#rows") and await g.is_visible("#app"), await g.inner_text("#rows")); await g.fill("#whenFrom", "2026-12-05")
    await tab("A"); ok("no dates on the Agenda's search", await g.is_visible("#find") and not await g.is_visible("#whenKind")); await tab("T")
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    ok("largest text: the dates fit", await g.evaluate("[...document.querySelectorAll('#when select, #when input')].filter(e => e.offsetParent).every(e => e.getBoundingClientRect().right <= document.documentElement.clientWidth)"))
    if SHOTS: await g.screenshot(path=SHOTS + "/datesbig.png")
    for _ in range(15): await g.evaluate("size(view.size - 1)")
    await g.click("#seekX"); await g.click("#seekGo"); ok("Close resets the dates", await g.input_value("#whenKind") == "" and not await g.is_visible("#whenFrom")); await g.click("#seekX")
    await g.select_option("#acct", ""); await g.click("#seekGo"); await g.fill("#find", "walm"); await wait(80); ok("All accounts names them", "All accounts, " in await g.inner_text("#notes"))
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    ok("largest text fits", await g.evaluate("document.documentElement.scrollWidth<=innerWidth"))
    ok("and Close is in reach, with no bill banner in the way", await g.evaluate("document.getElementById('seekX').getBoundingClientRect().right <= document.documentElement.clientWidth") and "Bill reminder" not in await g.inner_text("#notes"))
    if SHOTS: await g.screenshot(path=SHOTS + "/seekbig.png")
    for _ in range(15): await g.evaluate("size(view.size - 1)")
    await g.click("#seekX"); await g.select_option("#acct", label="Main"); await g.evaluate("view.hide = false; draw()"); await put(start); await wait(5600)

    print("\nSettings, New year reminder, and matches in other accounts")
    two_ = json.loads(json.dumps(start)); two_["one_off_items"] += [dict(account_id="main", name="Vet visit", amount=-8000, date="2026-12-10"), dict(account_id="savings", name="Vet fund", amount=-5000, date="2026-12-11")]; two_["reminder_dismissed_year"] = 2025; await put(two_); await wait(5600)
    await g.select_option("#acct", label="Main"); await tab("T"); await g.click("#seekGo"); await g.fill("#find", "vet"); await wait(80); txt = await g.inner_text("#notes")
    ok("a search in one account says there is one more elsewhere", "1 more in other accounts" in txt and (await bar()).startswith("1 found"), txt); ok("the reminders are out of the way of a search", "New year" not in txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/more.png")
    look = "e => { const s = getComputedStyle(e); return [s.backgroundColor, s.color]; }"
    plain = await g.eval_on_selector("body", look); red = await g.evaluate("() => { const e = document.createElement('div'); e.className = 'note bill'; document.body.append(e); const s = getComputedStyle(e), c = [s.backgroundColor, s.color]; e.remove(); return c; }")
    mine = await g.eval_on_selector("#notes .note:has(#seekAll)", look); ok("that line has the colors of the bill reminder", mine == red and mine[0] != plain[0], f"{mine} {red}")
    await g.click("#seekAll"); await wait(80); ok("Show all shows them both", (await bar()).startswith("2 found: -130.00") and "more in other" not in await g.inner_text("#notes") and await g.input_value("#acct") == ""); await g.click("#seekX"); await g.select_option("#acct", label="Main")
    await tab("B"); txt = await g.inner_text("#notes"); ok("the New year reminder shows until it's dismissed", "New year reminder (2026): check your" in txt, txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/year.png")
    await g.click("#yearSee"); ok("its Agenda button goes there", await g.get_attribute("#tabA", "aria-current") == "page" and not await g.is_visible("#yearSee")); await g.click("#yearNo"); await wait(400); d = await j(); ok("Dismiss is saved for this year, so the desktop's is gone too", d["reminder_dismissed_year"] == 2026 and "New year" not in await g.inner_text("#notes") and same({**two_, "reminder_dismissed_year": 0}, {**d, "reminder_dismissed_year": 0}))
    await tab("B"); await g.click("#more"); await g.click("#settings"); ok("Settings shows what the file has", await g.input_value("#sWarn") == f"{start['low_balance_threshold']/100:.2f}" and await g.is_checked("#sBanner") == start["bill_banner_enabled"] and not await g.is_checked("#sEvery"), await g.input_value("#sWarn"))
    if SHOTS: await g.screenshot(path=SHOTS + "/settings.png")
    low = await g.locator(".r .b.out").count(); await g.fill("#sWarn", "abc"); await g.click("#sSave"); ok("not an amount: says so", "isn't an amount" in await g.inner_text("#sMsg")); await g.fill("#sWarn", "99999"); await g.uncheck("#sBanner"); await g.check("#sEvery"); await g.click("#sSave"); await wait(400); d2 = await j()
    ok("Warn below and the banner are saved to the file, nothing else", d2["low_balance_threshold"] == 9999900 and d2["bill_banner_enabled"] is False and same({**d, "low_balance_threshold": 0, "bill_banner_enabled": 0}, {**d2, "low_balance_threshold": 0, "bill_banner_enabled": 0}))
    ok("more balances are red, and the banner is gone", await g.locator(".r .b.out").count() > low and "Bill reminder" not in await g.inner_text("#notes")); days = await g.locator(".r").evaluate_all("l => l.slice(0, 20).map(e => e.dataset.date)"); import datetime as dt
    ok("every day is listed on Balances", all((dt.date.fromisoformat(b_) - dt.date.fromisoformat(a_)).days == 1 for a_, b_ in zip(days, days[1:])), str(days[:5])); await tab("C"); ok("and on the Calendar", await g.locator(".j").count() == 31)
    await g.click("#settings"); await g.uncheck("#sEvery"); here = await disk(); await g.click("#sSave"); await wait(300); ok("Show every day is only this phone's: the file isn't touched", await disk() == here and await g.locator(".j").count() < 31); await desktop_agrees("after changing settings")
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    await g.click("#settings"); ok("largest text: Settings fits", await g.evaluate("(() => { const f = document.getElementById('sform'), b = f.getBoundingClientRect(); return b.left >= 0 && b.right <= document.documentElement.clientWidth && f.scrollWidth <= f.clientWidth + 1; })()")); await g.click("#sCancel")
    for _ in range(15): await g.evaluate("size(view.size - 1)")
    await g.click("#more"); await put(start); await wait(5600)

    print("\nCalendar")
    await put(start); await wait(5600); await g.select_option("#acct", label="Main"); await tab("C")
    sq = lambda d: g.locator(f'.sq[data-day="{d}"]'); jr = lambda d: g.locator(f'.j[data-day="{d}"]')
    ok("opens on this month, with a square for every day", await g.input_value("#calMonth") == "2026-12" and await g.locator(".sq").count() == 31 and "now" in await sq("2026-12-15").get_attribute("class"))
    at = lambda d: g.evaluate("d => { const b = document.querySelector(`.sq[data-day='${d}']`).getBoundingClientRect(), w = [...document.querySelectorAll('.w7')].map(e => e.getBoundingClientRect()); return w.findIndex(x => b.left + b.width / 2 > x.left && b.left + b.width / 2 < x.right); }", d)
    ok("December 1, 2026 is under Tuesday", await at("2026-12-01") == 2)
    txt = await jr("2026-12-15").inner_text(); ok("today lists its bill, its transfer and the end of the day", "Mortgage" in txt and "Transfer: Save (Main to Savings)" in txt and "-200.00" in txt and "End of day" in txt, txt)
    await tab("B"); bal = await today_balance(); ok(f"with the same balance as Balances, {bal}", txt.split("\n")[-1] == bal, txt); await tab("C")
    ok("days with something have a mark, empty ones don't", await sq("2026-12-15").locator(".dot.out").count() == 1 and await sq("2026-12-02").locator(".dot").count() == 0 and await sq("2026-12-14").locator(".dot.in").count() == 1)
    ok("a deposit that hasn't cleared says so", "(waiting to clear)" in await jr("2026-12-14").inner_text())
    if SHOTS: await g.evaluate("document.getElementById('notes').hidden = true"); await g.evaluate("scrollTo(0,0)"); await g.screenshot(path=SHOTS + "/cal.png"); await g.evaluate("document.getElementById('notes').hidden = false")
    wrong = await g.evaluate("""() => { const t = today(), bad = []; let n = 0; const ids = ask({ op: "accounts", text, today: t });
      for (const a of ids) { const b = new Map(ask({ op: "balances", text, today: t, account: a.id, days: 900 }).rows.map(r => [r.date, r.balance]));
        for (let k = 0; k < 28; k++) { const y = 2026 + Math.floor((11 + k) / 12), m = (11 + k) % 12 + 1;
          for (const d of ask({ op: "month", text, today: t, account: a.id, range: y + "-" + two(m) }).days) for (const e of d.ends) { n++; if (b.get(d.date) !== e.balance) bad.push(d.date); }
          for (const d of ask({ op: "month", text, today: t, account: null, range: y + "-" + two(m) }).days) for (const e of d.ends) if (e.account === a.name) { n++; if (b.get(d.date) !== e.balance) bad.push(d.date); } } }
      return [n, bad]; }"""); ok(f"{wrong[0]} end-of-day balances over 28 months are the same as on Balances", wrong[0] > 100 and not wrong[1], str(wrong[1][:5]))
    await g.select_option("#acct", ""); txt = await jr("2026-12-15").inner_text(); ok("All accounts: names them, with a balance for each one that changed", "End of day, Main" in txt and "End of day, Savings" in txt and "Mortgage [Main]" in txt, txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/calall.png")
    await g.select_option("#acct", label="Main"); await sq("2026-12-14").click(); await wait(100)
    ok("a tap on a day opens Transactions with that day only", await g.locator(".t").count() == 1 and "Rebate check" in await g.inner_text(".t") and "Mon, Dec 14" in await g.inner_text("#notes") and await g.get_attribute("#tabT", "aria-current") == "page")
    if SHOTS: await g.screenshot(path=SHOTS + "/calday.png")
    await row("Rebate check").click(); await wait(400); ok("where it can be marked cleared", "Rebate check" in str(json.loads(await disk())["cleared_transactions"]))
    await g.click("#dayBack"); ok("and back on the Calendar it isn't waiting any more", "waiting" not in await jr("2026-12-14").inner_text())
    await jr("2026-12-15").click(); ok("a day in the list opens too", "Mortgage" in await g.inner_text(".t")); await g.click("#dayAll"); ok("All dates goes back to the whole list", await g.locator(".t").count() > 3 and not await g.locator("#dayBack").count()); await tab("C")
    await sq("2026-12-02").click(); ok("an empty day says so", "No bills or deposits" in await g.inner_text("#rows")); await g.click("#tabT"); ok("as does tapping Transactions", await g.locator(".t").count() > 3); await tab("C")
    await g.click("#calNext"); ok("the next month", await g.input_value("#calMonth") == "2027-01" and await g.locator(".j").count() > 0 and await at("2027-01-01") == 5); await g.click("#calBack"); await g.click("#calBack"); ok("and the one before", await g.input_value("#calMonth") == "2026-11" and await g.locator(".sq").count() == 30)
    await tab("B"); await tab("C"); ok("it stays on that month when you look elsewhere", await g.input_value("#calMonth") == "2026-11"); await g.click("#calNow"); ok("Today comes back", await g.input_value("#calMonth") == "2026-12")
    await g.fill("#calMonth", "2028-02"); ok("any month can be picked; February 2028 has 29 days, from a Tuesday", await g.locator(".sq").count() == 29 and await at("2028-02-01") == 2)
    t = await g.evaluate("()=>{const t=performance.now(); month='2036-11'; draw(); return performance.now()-t}"); ok(f"ten years ahead takes {t:.0f} ms", t < 1500 and "End of day" in await g.inner_text("#rows"))
    await g.fill("#calMonth", "2040-01"); ok("further on: the days, and a note about the balances", "up to 10 years ahead" in await g.inner_text("#rows") and "End of day\n" not in await g.inner_text("#rows"))
    await g.click("#calNow"); await sq("2026-12-14").click(); await put(start); await wait(5600); ok("a desktop change shows up while a day is open", not await ticked("Rebate check") and await g.locator(".t").count() == 1); await g.click("#dayBack")
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    ok("largest text fits", await g.evaluate("document.documentElement.scrollWidth<=innerWidth && [...document.querySelectorAll('nav button')].every(b => b.scrollWidth <= b.clientWidth)"))
    if SHOTS: await g.evaluate("scrollTo(0, document.querySelector('.cal').offsetTop - 60)"); await g.screenshot(path=SHOTS + "/calbig.png")
    for _ in range(15): await g.evaluate("size(view.size - 1)")

    print("\nOpening and closing the Agenda's sections")
    await put(start); await wait(5600); await tab("all")
    ok("four tabs, and One-offs comes first on the Agenda", await g.locator("nav button").all_inner_texts() == ["Balances", "Transactions", "Calendar", "Agenda"] and (await g.locator("h2").first.inner_text()).startswith("One-offs"))
    if SHOTS: await g.screenshot(path=SHOTS + "/agenda-all.png")
    await g.click("#foldOne-offs"); await g.click("#add"); ok("+ Add a one-off opens the closed section and the form", await g.is_visible("#form") and await g.get_attribute("#foldOne-offs", "aria-expanded") == "true"); await g.click("#fCancel")
    tops = lambda: g.locator(".o").count(); full = await tops()
    await g.click("#foldBills"); ok("a tap on Bills closes it and leaves the rest", await tops() == full - 7 and await g.get_attribute("#foldBills", "aria-expanded") == "false" and await rl("Pension").count() == 1)
    for t in ("One-offs", "Income", "Transfers", "Accounts"): await g.click("#fold" + t)
    ok("all five can be closed", await tops() == 0 and await g.locator("h2").count() == 5)
    if SHOTS: await g.screenshot(path=SHOTS + "/folded.png")
    await tab("B"); await g.click("#tabA"); ok("they stay closed on another tab and back", await tops() == 0)
    await g.reload(); await wait(1000); await g.evaluate("text === null && document.getElementById('reopen').click()"); await g.wait_for_selector("#app:not([hidden])"); await g.click("#tabA"); ok("and after closing the page", await tops() == 0)
    await g.click("#seekGo"); await g.fill("#find", "mortg"); ok("a search looks inside closed ones", await rl("Mortgage").count() == 1); await g.fill("#find", ""); ok("and they close again after it", await tops() == 0)
    await g.click("#seekX"); await g.click("#addBill"); ok("+ Add opens its section", await g.is_visible("#rform") and await tops() == 7); await g.click("#rCancel")
    for t in ("One-offs", "Income", "Transfers", "Accounts"): await g.click("#fold" + t)
    ok("and they open again", await tops() == full); kept = await g.evaluate("localStorage.getItem('cashdays.web.view')"); ok("nothing but names of sections is remembered", "Mortgage" not in kept, kept)

    print("\nBackups")
    backs = lambda: g.evaluate("backupsNow()"); told = lambda: g.inner_text("#bMsg")
    async def opened(): (await g.click("#more")) if not await g.is_visible("#opts") else None; await g.click("#backups"); await wait(300)
    async def b(sel): await g.click(sel); await wait(700)
    was = await disk(); await opened()
    ok("says where they are kept, and none yet", "/backups" in await g.inner_text("#bNote") and await g.locator("#bList .o").count() == 0, await g.inner_text("#bNote"))
    await b("#bNow"); d = await backs(); ok("Back up now makes an exact copy, named as on the desktop", d == {"finance_config-2026-12-15_0900.json": was}, str(list(d)))
    await b("#bNow"); d = await backs(); ok("a second in the same minute gets -2, never overwriting", sorted(d) == ["finance_config-2026-12-15_0900-2.json", "finance_config-2026-12-15_0900.json"], str(list(d)))
    ok("the data file itself isn't touched", await disk() == was); ok("the list says when", "Tue, Dec 15, 9:00 AM" in await g.inner_text("#bList"), await g.inner_text("#bList"))
    async with g.expect_download() as dl: await g.click("#bSave")
    f = await dl.value; ok("a copy can go to Downloads", f.suggested_filename == "finance_config-2026-12-15_0900.json" and json.load(open(await f.path())) == json.loads(was), f.suggested_filename)
    await g.click("#bClose"); await tab("B"); bal = await today_balance(); await g.clock.set_fixed_time("2026-12-15T09:30:00-06:00")
    await tab("O"); await g.click("#add"); await g.fill("#fAmount", "60"); await g.fill("#fName", "A mistake"); await g.click("#fSave"); await wait(400); changed = await disk(); await tab("B"); low = await today_balance()
    ok(f"then a mistake takes {bal} to {low}", round(float(bal) - float(low), 2) == 60)
    await opened(); await g.locator("#bList .o").last.click(); await wait(300); txt = await g.inner_text("#bSure")
    ok("Restore asks first, with each account's balance now and after", f"Main: {low} now, {bal} after" in txt and await disk() == changed, txt)
    if SHOTS: await g.screenshot(path=SHOTS + "/restore.png")
    await b("#bNo"); ok("Back changes nothing", await disk() == changed and await g.is_visible("#bMain"))
    await g.locator("#bList .o").last.click(); await wait(300); await b("#bYes"); d = await backs(); safe = "finance_config-2026-12-15_0930-before-restore.json"
    ok("puts the data back", same(json.loads(was), json.loads(await disk())), await told()); ok("the data from before is kept exactly", d.get(safe) == changed, str(list(d)))
    if SHOTS: await g.screenshot(path=SHOTS + "/backups.png")
    ok("says so", "Restored" in await told() and "just before a restore" in await g.inner_text("#bList"), await told())
    await g.click("#bClose"); ok("the screen shows it at once", await today_balance() == bal); await desktop_agrees("after a restore")
    await opened(); await g.locator("#bList .o", has_text="before a restore").click(); await wait(300); await b("#bYes"); ok("a restore can be undone", same(json.loads(changed), json.loads(await disk()))); await g.click("#bClose")
    # Files that can't be used, and an old one.
    await g.evaluate("t => backupPut('broken.json', t)", '{"accounts": ['); await g.evaluate("t => backupPut('newer.json', t)", json.dumps({**start, "version": 99})); await g.evaluate("t => backupPut('old dollars.json', t)", json.dumps({"accounts": [{"id": "main", "name": "Main", "starting_balance": 250.5}]}))
    here = await disk(); n = len(await backs()); await opened()
    for name, why in (("broken", "damaged"), ("newer", "newer")):
        await g.locator("#bList .o", has_text=name + ".json").click(); await wait(300); ok(f"a {name} file is refused", "can't be restored" in await told() and why in await told() and await g.is_visible("#bMain"), await told())
    ok("with nothing changed", await disk() == here and len(await backs()) == n)
    await g.locator("#bList .o", has_text="old dollars").click(); await wait(300); txt = await g.inner_text("#bRows"); ok("one from an old Cashdays is understood, and lost accounts are named", "250.50 after" in txt and "Savings: isn't in this backup" in txt, txt); await b("#bNo")
    # The desktop changes the file while the question is open.
    await g.locator("#bList .o", has_text="9:00 AM").last.click(); await wait(300); d = json.loads(here); d["one_off_items"].append(dict(account_id="main", name="From the desktop", amount=-500, date="2026-12-15")); await put(d); n = set(await backs()); await b("#bYes"); e = await backs(); new = set(e) - n
    ok("a desktop change made meanwhile is in the kept copy", len(new) == 1 and "From the desktop" in e[new.pop()], str(new))
    # No room to save.
    here = await disk(); n = len(await backs()); await g.evaluate("breakSaves = true"); await b("#bNow"); ok("no room: says so and leaves no empty backup", "storage is full" in await told() and len(await backs()) == n, await told())
    await g.locator("#bList .o", has_text="before a restore").first.click(); await wait(300); await b("#bYes"); ok("no room: no restore either", "didn't work" in await told() and await disk() == here, await told()); await g.evaluate("breakSaves = false"); await g.click("#bClose")
    # From somewhere else on the phone.
    await g.evaluate("t => { window.showOpenFilePicker = async () => [{ name: 'copy from email.json', getFile: async () => new File([t], 'x') }]; }", was); await opened(); await b("#bFile"); ok("a file from elsewhere can be restored", "copy from email.json" in await g.inner_text("#bTitle")); await b("#bYes"); ok("and is", same(json.loads(was), json.loads(await disk()))); await g.click("#bClose")
    # The data file is damaged, then gone.
    for what in ("damaged", "gone"):
        (await put('{"accounts": [')) if what == "damaged" else (await g.evaluate("gone()"))
        await g.reload(); await wait(800); await wait(2500); (await g.click("#reopen")) if not await g.is_visible("#rescue") else None; await wait(2800)
        ok(f"file {what}: offers a backup", await g.is_visible("#rescueGo"), await g.inner_text("#start")); 
        if SHOTS: await g.screenshot(path=SHOTS + f"/rescue-{what}.png")
        n = set(await backs()); await g.click("#rescueGo"); await wait(400); await g.locator("#bList .o", has_text="9:00 AM").last.click(); await wait(300); await b("#bYes"); new = set(await backs()) - n
        ok("which puts everything back", same(json.loads(was), json.loads(await disk())) and await g.is_visible("#app"), await told()); ok("keeping the damaged file" if what == "damaged" else "with nothing to keep", len(new) == (what == "damaged"), str(new)); await g.click("#bClose")
    for i in range(20): await g.evaluate("i => backupPut('extra' + i + '.json', '{}')", i)
    for _ in range(15): await g.evaluate("size(view.size + 1)")
    await opened(); fit = "(() => { const f = document.getElementById('bform'), q = f.getBoundingClientRect(); return q.left >= 0 && q.right <= innerWidth && q.bottom <= innerHeight + 1 && f.scrollWidth <= f.clientWidth + 1; })()"; ok("largest text and 30 backups: still fits, showing 15", await g.evaluate(fit) and await g.locator("#bList .o").count() == 15 and "older not shown" in await g.inner_text("#bList")); await g.click("#bClose")
    await tab("all"); ok("largest text: the section headings fit", await g.evaluate("document.documentElement.scrollWidth<=innerWidth"))
    if SHOTS: await g.screenshot(path=SHOTS + "/foldbig.png")
    ok("no page errors while saving", not errs, str(errs))

async def offline(b):
    print("\nWithout internet")
    c = await b.new_context(viewport={"width": 390, "height": 800}, has_touch=True, is_mobile=True, color_scheme="dark", timezone_id="America/Chicago")
    await c.add_init_script("""window.showDirectoryPicker = async () => navigator.storage.getDirectory();
      window.diskSet = async t => { const w = await (await (await navigator.storage.getDirectory()).getFileHandle("finance_config.json", { create: true })).createWritable(); await w.write(t); await w.close(); };
      window.disk = async () => (await (await (await navigator.storage.getDirectory()).getFileHandle("finance_config.json")).getFile()).text();""")
    g = await c.new_page(); url = f"http://127.0.0.1:{srv.server_port}/balances.html"; errs = []; g.on("pageerror", lambda e: errs.append(str(e)))
    async def go(u=url):
        t = time.time(); await g.goto(u); await g.wait_for_timeout(700); return time.time() - t - .7
    ver = lambda: g.evaluate("document.getElementById('version').textContent")
    await go(); await g.wait_for_function("document.getElementById('version').textContent.includes('without internet')"); ok("after one visit it says it opens without internet, and which page it is", "Page from " in await ver(), await ver())
    await g.evaluate("t => diskSet(t)", open(DATA).read()); await g.click("#start .choose"); await g.wait_for_selector(".r"); rows = await g.inner_text("#rows")
    await c.set_offline(True); n = Quiet.asked; await go(); await g.wait_for_selector("#app:not([hidden])"); ok("with no internet it opens, with the data and the same balances", await g.inner_text("#rows") == rows and Quiet.asked == n)
    await g.click("#tabA"); await g.click("#add"); await g.fill("#fAmount", "5"); await g.fill("#fName", "Offline coffee"); await g.click("#fSave"); await g.wait_for_timeout(500); ok("and saves", "Offline coffee" in await g.evaluate("disk()"))
    await go(url + "?v=11"); ok("an old link with ?v= works too", await g.locator("#tabA").count() == 1)
    await g.close(); g = await c.new_page(); await go(); ok("and after closing the tab", await g.is_visible("#app"))
    await c.set_offline(False); real = (WEB / "index.html").read_bytes(); Quiet.page = real.replace(b"<h1>Cashdays</h1>", b"<h1>Cashdays, newer</h1>")
    title = lambda: g.evaluate("document.querySelector('#start h1').textContent")
    await go(); ok("a newer page shows on the first try, without ?v=", await title() == "Cashdays, newer")
    for what, page in (("a Wi-Fi sign-in page", b"<html><title>Guest Wi-Fi</title>Sign in</html>"), ("a page cut short", real[:400000])):
        Quiet.page = page; await go(); ok(f"{what} doesn't take its place", await title() == "Cashdays, newer")
    Quiet.page = real.replace(b"<h1>Cashdays</h1>", b"<h1>Cashdays, newest</h1>"); Quiet.slow = 6; t = await go(); ok(f"slow internet: opens the kept page after {t:.1f} s", await title() == "Cashdays, newer" and t < 4.5)
    await g.wait_for_timeout(5000); Quiet.slow = 0; await c.set_offline(True); await go(); ok("and keeps the newest for next time", await title() == "Cashdays, newest"); await c.set_offline(False); Quiet.page = None
    await g.goto(url.replace("balances.html", "README.md")); ok("other files on the site are left alone", await g.evaluate("caches.open('cashdays-page').then(c => c.keys()).then(k => k.length)") == 4)
    await go(); s = await c.new_cdp_session(g); r = await s.send("Page.getInstallabilityErrors"); ok("Chrome finds nothing against putting it on the home screen", not [e for e in r["installabilityErrors"] if e["errorId"] != "in-incognito"], str(r))
    m = await s.send("Page.getAppManifest"); ok("no mistakes in the icon's settings", not m["errors"], str(m["errors"])); ok("no page errors", not errs, str(errs))

asyncio.run(main()); print("failures:", bad); sys.exit(bad > 0)
