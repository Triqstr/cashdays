# Cashdays for the phone

A web page with the Cashdays engine inside it. Balances come from the same Rust code as the
desktop app. So far: Daily Balances, Transactions with
tap-to-clear, search and Add up, a Calendar with end-of-day balances, and the Agenda: one-offs, regular bills and income, transfers, and accounts
(add, rename, and remove one that nothing uses). Options > Backups makes and restores
copies in a `backups` folder next to the data file, named as on the desktop. Try a new version on a copy of your data first.

- `index.html`: the finished page. Don't edit it. On the web it is called `balances.html`.
- `sw.js`, `manifest.webmanifest`, `icon-192.png`, `icon-512.png`: go on the web next to it, so it
  opens without internet and can be added to the home screen. They rarely change.
- `page.html`: the page's source. `src/lib.rs`: the small layer between the page and the engine.
- `build.sh`: puts the two together into `index.html`.
- `tests/same_as_desktop.mjs`: compares balances with the desktop program, day by day.
- `tests/page_test.py`: tries the page in Chrome at phone size.

Building the desktop app or the Flatpak doesn't use this folder. Never put a real data file here.
