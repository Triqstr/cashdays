"""The last check before a page goes online. Opens web/index.html in Chrome at phone size with
made-up data, and stops the upload if anything fails. page_test.py tries far more.
python3 web/tests/before_publishing.py"""
import re, asyncio, functools, http.server, json, pathlib, sys, threading
from playwright.async_api import async_playwright
WEB = pathlib.Path(__file__).resolve().parent.parent
DATA = {"version": 2, "anchor_date": "2026-12-01", "low_balance_threshold": 5000, "days_ahead": 60,
    "accounts": [{"id": "main", "name": "Main", "starting_balance": 100000}, {"id": "savings", "name": "Savings", "starting_balance": 50000}],
    "fixed_payments": [{"account_id": "main", "name": "Electric", "amount": 8000, "day_of_month": 17}],
    "one_off_items": [{"account_id": "main", "name": "Groceries", "amount": -2500, "date": "2026-12-12"},
                      {"account_id": "main", "name": "Rebate check", "amount": 4000, "date": "2026-12-14"}],
    "transfers": [{"name": "Transfer", "from_account": "main", "to_account": "savings", "amount": 10000, "date": "2026-12-16"}],
    "deposits_wait_since": "2026-12-01", "cleared_transactions": []}
class Site(http.server.SimpleHTTPRequestHandler):
    """The five files as they are on the web, where the page is called balances.html."""
    def log_message(self, *a): pass
    def translate_path(self, path): return super().translate_path(path.replace("/balances.html", "/index.html"))
bad = 0
def ok(name, passed, extra=""):
    global bad; bad += not passed; print("PASS " if passed else "FAIL ", name, "" if passed else f"({extra})", flush=True)
async def main():
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Site, directory=str(WEB)))
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{srv.server_port}/balances.html"
    page = (WEB / "index.html").read_text()
    ok("the page is whole", "<title>Cashdays</title>" in page and page.rstrip().endswith("</html>") and "@@" not in page)
    async with async_playwright() as p:
        b = await p.chromium.launch(channel="chrome")
        c = await b.new_context(viewport={"width": 390, "height": 800}, has_touch=True, is_mobile=True, timezone_id="America/Chicago")
        # A private browser folder stands in for the synced one.
        await c.add_init_script("""
          const dir = () => navigator.storage.getDirectory(), NAME = "finance_config.json";
          window.showDirectoryPicker = dir;
          window.diskSet = async t => { const w = await (await (await dir()).getFileHandle(NAME, { create: true })).createWritable(); await w.write(t); await w.close(); };
          window.disk = async () => (await (await (await dir()).getFileHandle(NAME)).getFile()).text();""")
        g = await c.new_page(); errs = []; g.on("pageerror", lambda e: errs.append(str(e)))
        await g.clock.set_fixed_time("2026-12-15T09:00:00-06:00"); await g.goto(url)
        before = json.dumps(DATA, indent=2); await g.evaluate("t => diskSet(t)", before)
        await g.click("#start .choose"); await g.wait_for_selector(".now")
        balance = lambda: g.inner_text(".now .b")
        ok("opens the data and shows today's balance, 975.00", await balance() == "975.00", await balance())
        ahead = lambda: g.evaluate("[...document.querySelectorAll('#ahead div')].map(e => [e.textContent, e.className])")
        # Main: 1000.00 - 25.00 on the 12th, then 100.00 out on the 16th and 80.00 on the 17th; January takes 80.00 more.
        # The 40.00 check still waits to be cleared. All accounts have 500.00 more, and the 100.00 only moves.
        wide = lambda: g.evaluate("document.documentElement.scrollWidth <= innerWidth")
        await g.select_option("#acct", "main"); v = await ahead()
        ok("the lowest this month, with the last balance next month under it", v == [["Lowest balance this month: $795.00 on Dec 17", ""], ["Last balance next month: $715.00 on Jan 31, 2027", ""]] and await wide(), v)
        await g.select_option("#acct", ""); v = await ahead()
        ok("the same for all accounts", v == [["Lowest total this month: $1395.00 on Dec 17", ""], ["Last total next month: $1315.00 on Jan 31, 2027", ""]], v)
        await g.select_option("#acct", "main")
        ok("only looking changes nothing in the file", await g.evaluate("disk()") == before)
        await g.click("#tabT"); await g.locator(".t", has_text="Rebate check").first.click()
        async def saved(want):
            d = DATA
            for _ in range(50):
                # The file can be missing or empty for an instant while the page saves it.
                d = json.loads(await g.evaluate("disk().catch(() => '')") or "null") or d
                if d["cleared_transactions"] == want: break
                await g.wait_for_timeout(100)
            return d
        mark = ["2026-12-14|main|[One-Off Deposit] Rebate check|4000"]; d = await saved(mark)
        ok("a tap saves the cleared mark", d["cleared_transactions"] == mark, d["cleared_transactions"])
        left = [k for k in DATA if k != "cleared_transactions" and k != "fixed_payments" and d.get(k) != DATA[k]]
        bill = d["fixed_payments"][0] if len(d["fixed_payments"]) == 1 else {}
        ok("everything else in the file stays as it was", not left and DATA["fixed_payments"][0].items() <= bill.items(), left or bill)
        await g.click("#tabB"); ok("the deposit now counts: 1015.00", await balance() == "1015.00", await balance())
        for name, tab in (("Calendar", "#tabC"), ("Agenda", "#tabA")):
            await g.click(tab); await g.wait_for_timeout(200); ok(f"{name} opens", not errs, errs)
        await g.click("#tabT"); await g.click("#bankGo"); await g.select_option("#acct", "main"); await g.fill("#bankAmt", "1.00")
        first = await g.inner_text("#bankSays"); ok("the bank check says how far off it is", "Off by" in first and "bank has less" in first, first)
        want = re.search(r"adds up to (\S+?)\. ", first).group(1); await g.fill("#bankAmt", want)
        ok("the right balance matches", (await g.inner_text("#bankSays")).startswith("Matches"), await g.inner_text("#bankSays"))
        await g.click("#bankX")
        box = g.locator("#rows label.t", has_text="Transfer to").first; await box.click()
        for _ in range(50):
            d = json.loads(await g.evaluate("disk().catch(() => '')") or "null") or d
            if any("[Transfer out]" in k for k in d["cleared_transactions"]): break
            await g.wait_for_timeout(100)
        ok("a transfer can be ticked, and it is saved", any("[Transfer out]" in k for k in d["cleared_transactions"]), d["cleared_transactions"])
        # One purchase split into parts.
        async def one_off(test):
            """The Walmart one-off in the file, once `test` is true for it."""
            i = {}
            for _ in range(50):
                f = json.loads(await g.evaluate("disk().catch(() => '')") or "null") or {}
                i = next((i for i in f.get("one_off_items", []) if i["name"] == "Walmart"), i)
                if test(i): break
                await g.wait_for_timeout(100)
            return i
        async def add_part(name, amount):
            row = g.locator(".part").last
            if await row.locator("input").first.input_value(): await g.click("#fPart"); row = g.locator(".part").last
            await row.locator("input").nth(0).fill(name); await row.locator("input").nth(1).fill(amount)
        fit = lambda: g.evaluate("document.documentElement.scrollWidth <= innerWidth && document.querySelector('#form').scrollWidth <= document.querySelector('#form').clientWidth")
        await g.click("#tabA"); await g.click("#add"); await g.fill("#fAmount", "100"); await g.fill("#fName", "Walmart"); await g.click("#fSplit summary")
        await add_part("Groceries", "62.10"); await add_part("Household", "25.40"); left = await g.inner_text("#fLeft")
        ok("Split: 62.10 and 25.40 of 100.00 leaves 12.50", left == "Not split: 12.50", left)
        await add_part("Toys", "20"); left = await g.inner_text("#fLeft"); await g.click("#fSave"); said = await g.inner_text("#fMsg")
        ok("Split: parts that are too big are refused", left == "7.50 too much" and "$7.50 more than the amount" in said, [left, said])
        await g.locator(".part").last.locator("button").click(); ok("Split: the form fits the screen", await fit())
        await g.click("#fSave"); want = [{"name": "Groceries", "amount": 6210}, {"name": "Household", "amount": 2540}]
        i = await one_off(lambda i: i); ok("Split: saved as one payment with two parts", i.get("amount") == -10000 and i.get("parts") == want, i)
        note = "Groceries $62.10, Household $25.40, Not split $12.50"
        await g.click("#tabT"); await g.click("#seekGo"); sums = {}
        for word in ("groceries", "household", "walmart"):
            await g.fill("#find", word); await g.wait_for_function("w => [...document.querySelectorAll('#rows .t')].some(l => l.textContent.includes('Walmart')) && document.querySelector('#sumText').textContent.includes('found')", arg=word); await g.wait_for_timeout(400)
            sums[word] = await g.inner_text("#sumText b")
        # The made-up file also has "Groceries" for 25.00.
        ok("Split: a search counts only the matching part", sums == {"groceries": "2 found: -87.10", "household": "1 found: -25.40", "walmart": "1 found: -100.00"}, sums)
        await g.fill("#find", "groceries"); await g.wait_for_timeout(400)
        out = await g.evaluate("[...document.querySelectorAll('#rows .t *')].filter(e => e.getBoundingClientRect().right > innerWidth).map(e => e.textContent)")
        ok("Split: 'of 100.00' under the part's amount stays on the screen", not out and "of 100.00" in await g.locator("#rows .t", has_text="Walmart").inner_text(), out)
        ok("Split: the parts are listed under the name", note in await g.locator("#rows .t", has_text="Walmart").inner_text())
        await g.fill("#find", "household"); await g.wait_for_timeout(400); await g.click("#addUp"); await g.locator("#rows .t", has_text="Walmart").click(); a = await g.inner_text("#sumText b")
        await g.click("#seekX"); await g.wait_for_timeout(400); z = await g.inner_text("#sumText b"); await g.click("#sumDone")
        ok("Split: Add up counts what the row shows, 25.40, then 100.00", a == "1 selected: -25.40" and z == "1 selected: -100.00", [a, z])
        await g.locator("#rows label.t", has_text="Walmart").first.click()
        for _ in range(50):
            f = json.loads(await g.evaluate("disk().catch(() => '')") or "null") or {}
            if any("Walmart" in k for k in f.get("cleared_transactions", [])): break
            await g.wait_for_timeout(100)
        i = await one_off(lambda i: i); ok("Split: ticking it keeps the parts", i.get("parts") == want and any("Walmart" in k for k in f["cleared_transactions"]), i)
        await g.click("#tabA"); row = g.locator("#rows .o", has_text="Walmart"); ok("Split: Agenda lists the parts too", note in await row.inner_text(), await row.inner_text())
        await row.click(); await g.fill("#fName", "Walmart"); await g.locator(".part").first.locator("input").nth(1).fill("60"); await g.click("#fSave")
        i = await one_off(lambda i: i.get("parts", [{}])[0].get("amount") == 6000)
        f = json.loads(await g.evaluate("disk()")); ok("Split: changing a part keeps the tick and the other part", i.get("parts") == [{"name": "Groceries", "amount": 6000}, want[1]] and any("Walmart" in k for k in f["cleared_transactions"]), i)
        await g.click("#tabT")
        # End of Cleared, in a list far longer than the screen.
        shop = [{"account_id": "main", "name": f"Shop {n:03}", "amount": -1000, "date": f"2026-12-{8 + n // 6:02}"} for n in range(120)]
        async def cleared(which):
            """Puts a file with these cleared in place, as syncing would, and waits until it shows."""
            keys = [f"{shop[n]['date']}|main|[One-Off Withdrawal] {shop[n]['name']}|-1000" for n in which]
            t = json.dumps({**DATA, "one_off_items": shop, "cleared_transactions": keys}); await g.evaluate("t => diskSet(t)", t)
            await g.wait_for_function("([n, last]) => document.querySelectorAll('.t.done').length === n && document.querySelector('#rows').textContent.includes(last)", arg=[len(which), "Shop 119"], timeout=30000)
            return t
        async def go():
            """Taps the button, and says which rows are then in sight between the two bars."""
            await g.click("#toCleared"); at = None
            while at != (at := await g.evaluate("scrollY")): await g.wait_for_timeout(250)
            return await g.evaluate("""() => { const top = document.querySelector("header").getBoundingClientRect().bottom, end = document.querySelector("footer").getBoundingClientRect().top;
              return [...document.querySelectorAll(".t")].filter(l => { const r = l.getBoundingClientRect(); return r.top >= top && r.bottom <= end; }).map(l => (l.textContent.match(/Shop \\d+/) || [""])[0]).filter(Boolean); }""")
        span = lambda v: f"{v[0]} to {v[-1]}" if v else "nothing"
        await g.select_option("#acct", ""); await cleared([]); await g.evaluate("scrollTo(0, 0)"); v = await go()
        ok(f"End of Cleared, nothing cleared: stays at {span(v)} and says so", "Shop 000" in v and "Nothing in this list is cleared" in await g.inner_text("#status"), await g.inner_text("#status"))
        file = await cleared([0, 1, 40, 70]); v = await go()
        ok(f"End of Cleared, 000 001 040 070 cleared: shows {span(v)}", "Shop 070" in v and "Shop 071" in v and "Shop 000" not in v, v)
        ok("End of Cleared changes nothing in the file", await g.evaluate("disk()") == file)
        await cleared([0, 1]); v = await go()
        ok(f"End of Cleared, 000 001 cleared: goes back up to {span(v)}", "Shop 001" in v, v)
        await cleared([0, 1, 119]); v = await go()
        ok(f"End of Cleared, the last one cleared: shows {span(v)}", "Shop 119" in v, v)
        await g.click("#addUp"); await g.evaluate("scrollTo(0, 0)"); v = await go(); await g.click("#sumDone")
        ok(f"End of Cleared while adding up: shows {span(v)}", "Shop 119" in v, v)
        await g.click("#more"); await g.check("#hide"); await g.click("#more"); await go()
        ok("End of Cleared with Hide cleared on says why it can't", "Untick Hide cleared" in await g.inner_text("#status"), await g.inner_text("#status"))
        wide = await g.evaluate("document.documentElement.scrollWidth <= innerWidth"); ok("nothing sticks out sideways", wide)
        await g.click("#tabB"); ok("End of Cleared is only on Transactions", await g.locator("#toCleared").is_hidden())
        await g.evaluate("navigator.serviceWorker.ready"); await c.set_offline(True)
        await g.reload(); ok("opens without internet", await g.title() == "Cashdays" and await g.locator("#start h1").count() == 1)
        ok("no errors in the page", not errs, errs)
        await b.close()
asyncio.run(main()); print("failures:", bad); sys.exit(bad > 0)
