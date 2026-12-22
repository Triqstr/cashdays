// Compares the engine inside web/index.html with the real desktop program, day by day.
//   cargo build --release --no-default-features      (in the main folder)
//   node web/tests/same_as_desktop.mjs target/release/finance_cal 300
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
const exe = resolve(process.argv[2]), N = Number(process.argv[3] || 100);
const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const w = (await WebAssembly.instantiate(Buffer.from(html.match(/const WASM = "([^"]+)"/)[1], "base64"), {})).instance.exports;
const ask = q => {
  const b = new TextEncoder().encode(JSON.stringify(q)), at = w.buffer(b.length);
  new Uint8Array(w.memory.buffer, at, b.length).set(b);
  const o = w.engine(at, b.length), n = new DataView(w.memory.buffer).getUint32(o, true);
  const a = JSON.parse(new TextDecoder().decode(new Uint8Array(w.memory.buffer, o + 4, n))); w.release(o);
  if (!a.ok) throw new Error(a.error); return a.result;
};
let seed = 20261215; const rnd = n => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return Math.floor((seed >>> 8) / 16777216 * n); };
const day = n => new Date(Date.UTC(2025, 10, 1) + n * 864e5).toISOString().slice(0, 10);
const dir = mkdtempSync(tmpdir() + "/cdweb-"); mkdirSync(dir + "/cashdays"); mkdirSync(dir + "/empty");
const desktop = (cfg, today, days) => {
  writeFileSync(dir + "/cashdays/finance_config.json", JSON.stringify(cfg));
  const t = execFileSync(exe, ["balance", "--all-days", "--today", today, "--days", String(days)], { cwd: dir + "/empty", env: { ...process.env, XDG_DATA_HOME: dir }, maxBuffer: 1 << 28 }).toString();
  return t.split("\n").filter(l => /^\d{4}-/.test(l)).map(l => { const c = l.split("|"); return [c[0].trim(), Math.round(Number(c[3]) * 100)]; });
};
const kinds = {
  monthly_incomes: () => ({ day_of_month: 1 + rnd(31) }), fixed_payments: () => ({ day_of_month: 1 + rnd(31), skip_dates: rnd(4) ? [] : [day(rnd(400))] }),
  semimonthly_incomes: () => ({ day_of_month_a: 1 + rnd(15), day_of_month_b: 16 + rnd(16) }),
  weekly_incomes: () => ({ start_date: day(rnd(60)) }), biweekly_incomes: () => ({ start_date: day(rnd(60)) }), biweekly_payments: () => ({ start_date: day(rnd(60)) }),
  yearly_payments: () => ({ month: 1 + rnd(12), day: 1 + rnd(28) }), semiannual_payments: () => ({ start_month: 1 + rnd(12), day: 1 + rnd(28) }), quarterly_payments: () => ({ start_month: 1 + rnd(12), day: 1 + rnd(28) }),
  social_security_incomes: () => ({ birth_day: 1 + rnd(31), payment_day_override: rnd(3) ? null : 1 + rnd(28) }),
};
let days = 0, waiting = 0, cleared = 0, early = 0, transfers = 0, bad = 0; const used = {};
const same = (what, a, b) => { if (JSON.stringify(a) !== JSON.stringify(b)) { bad++; const i = a.findIndex((x, i) => JSON.stringify(x) !== JSON.stringify(b[i])); console.log("DIFFERENT", what, "desktop", a[i], "browser", b[i], a.length, b.length); } else days += a.length; };
for (let k = 0; k < N; k++) {
  const ids = ["main", "savings", "bills"].slice(0, 1 + rnd(3)), pick = () => ids[rnd(ids.length)];
  const cfg = { version: 2, anchor_date: day(rnd(120)), low_balance_threshold: rnd(50000), days_ahead: 60, cleared_transactions: [], cleared_early: {}, transfers: [], one_off_items: [],
    accounts: ids.map(id => ({ id, name: id, starting_balance: rnd(500000) - 100000 })) };
  if (rnd(5)) cfg.deposits_wait_since = day(60 + rnd(250));
  for (const [kind, make] of Object.entries(kinds)) { cfg[kind] = []; for (let i = rnd(3); i > 0; i--) { used[kind] = (used[kind] || 0) + 1;
    cfg[kind].push({ account_id: pick(), name: kind + i, amount: 1 + rnd(200000), from_date: rnd(4) ? null : day(rnd(200)), to_date: rnd(4) ? null : day(200 + rnd(300)), ...make() }); } }
  for (let i = rnd(8); i > 0; i--) cfg.one_off_items.push({ account_id: pick(), name: "one" + rnd(3), amount: (rnd(2) ? 1 : -1) * (1 + rnd(3) * 5000), date: day(rnd(500)) });
  if (ids.length > 1) for (let i = rnd(5); i > 0; i--) { const a = rnd(ids.length); transfers++; cfg.transfers.push({ name: "t" + i, from_account: ids[a], to_account: ids[(a + 1) % ids.length], amount: 1 + rnd(90000), date: day(rnd(500)) }); }
  const today = day(130 + rnd(250)), ahead = 1 + rnd(400);
  // Mark some deposits cleared, as the Transactions tab would.
  for (const c of [["monthly_incomes", "[Monthly Income] "], ["one_off_items", "[One-Off Deposit] "]]) for (const r of cfg[c[0]]) if (r.amount > 0) for (let d = 0; d < 400; d++) {
    const on = r.date ? r.date === day(d) : Number(day(d).slice(8)) === r.day_of_month; if (on && rnd(2)) { cfg.cleared_transactions.push(`${day(d)}|${r.account_id}|${c[1]}${r.name}|${r.amount}`); cleared++;
      // Some of them before their date.
      if (!rnd(3)) { cfg.cleared_early[cfg.cleared_transactions.at(-1)] = day(d - 1 - rnd(12)); early++; } } }
  for (const r of cfg.fixed_payments) for (let d = 20; d < 400; d++) if (Number(day(d).slice(8)) === r.day_of_month && !rnd(4)) {
    const key = `${day(d)}|${r.account_id}|[Fixed Payment] ${r.name}|${-r.amount}`; cfg.cleared_transactions.push(key); cfg.cleared_early[key] = day(d - 1 - rnd(12)); early++; }
  // Tick some transfers, either side or both. Early, both accounts move on the first day it was ticked.
  const counts = new Map();
  for (const t of cfg.transfers) for (const [me, you, tag, sign] of [["from_account", "to_account", "out", -1], ["to_account", "from_account", "in", 1]]) if (rnd(2)) {
    const key = `${t.date}|${t[me]}|[Transfer ${tag}] ${t[you]}|${sign * t.amount}`, twin = cfg.transfers.filter(x => x !== t && x.date === t.date).length;
    if (twin) continue;
    cfg.cleared_transactions.push(key); cleared++;
    if (rnd(2)) { const d = new Date(Date.parse(t.date) - (1 + rnd(12)) * 864e5).toISOString().slice(0, 10); cfg.cleared_early[key] = d; early++; if (!counts.has(t) || d < counts.get(t)) counts.set(t, d); }
  }
  const span = Math.round((Date.parse(today) - Date.parse(cfg.anchor_date)) / 864e5) + ahead, text = JSON.stringify(cfg);
  const all = ask({ op: "balances", text, today, account: null, days: ahead });
  waiting += all.rows.reduce((n, r) => n + r.items.filter(i => i.waiting).length, 0);
  same("all accounts, file " + k, desktop(cfg, today, span), all.rows.map(r => [r.date, r.balance]));
  // One account: give the desktop a file with only that account, and its transfers as one-offs.
  for (const id of ids) {
    const only = { ...cfg, accounts: cfg.accounts.filter(a => a.id === id), transfers: [], cleared_transactions: [...cfg.cleared_transactions] };
    for (const kind of [...Object.keys(kinds), "one_off_items"]) only[kind] = cfg[kind].filter(r => r.account_id === id);
    cfg.transfers.forEach((t, i) => { for (const [side, sign] of [["from_account", -1], ["to_account", 1]]) if (t[side] === id) {
      only.one_off_items.push({ account_id: id, name: "move" + i, amount: sign * t.amount, date: counts.get(t) || t.date });
      if (sign > 0) only.cleared_transactions.push(`${counts.get(t) || t.date}|${id}|[One-Off Deposit] move${i}|${t.amount}`); } });
    const mine = ask({ op: "balances", text, today, account: id, days: ahead });
    same(id + ", file " + k, desktop(only, today, span), mine.rows.map(r => [r.date, r.balance]));
    // What a row lists must add up to how the balance moved.
    let prev = cfg.accounts.find(a => a.id === id).starting_balance;
    for (const r of mine.rows) { const sum = r.items.reduce((n, i) => n + (i.waiting ? 0 : i.amount), 0); if (prev + sum !== r.balance) { bad++; console.log("ITEMS DON'T ADD UP", id, r); } prev = r.balance; }
  }
}
console.log(`${N} made-up data files, with ${Object.values(used).reduce((a, b) => a + b)} repeating rules of all ${Object.keys(used).length} kinds, ${transfers} transfers, ${cleared} cleared marks, ${early} cleared early, ${waiting} waiting deposits`);
console.log(`${days.toLocaleString()} daily balances compared, ${bad} differences`);
process.exit(bad ? 1 : 0);
