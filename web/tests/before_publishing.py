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
