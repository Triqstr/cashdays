# Cashdays

> **Beta:** Cashdays works and is used daily, but it is new and still changing. Back up your data, and double-check important due dates and balances against your bank. [What beta means here](#project-status)

Cashdays is a desktop cash-flow calendar. You enter your accounts, bills and income once, and it shows what your balance will be on every future day, so you can see a shortfall coming before it happens.

It runs on Linux. It is free and open source.

![Daily Balances](screenshots/daily-balances.png)

## Features

- **Daily Balances**: projected balance for every day from your anchor date, per account or all accounts together, with the lowest balance for the rest of this month, and balances below a level you choose shown in red.
- **Scheduled items**: monthly, semimonthly, weekly, biweekly and Social Security income; fixed, yearly, quarterly, semiannual and biweekly payments; transfers between accounts; one-off deposits and withdrawals.
- **Effective dates and skips**: give a rule a From/To date for raises and rent increases, or skip one payment of any bill.
- **Perpetual Calendar**: a month view of everything scheduled.
- **Transactions**: a list for any date range, with search, running totals for withdrawals, deposits and the net, and a way to mark items cleared.
- **Bill reminders**: from the day before a bill is due, a banner stays at the top of the window until you dismiss it, and desktop notifications repeat every hour until you do.
- **System tray**: closing the window keeps Cashdays in the tray so reminders keep coming (needs a tray that supports StatusNotifierItem; see below).
- **Phone file**: Cashdays writes a small text file with your lowest balance for the rest of this month and next month. Sync it to your phone with Syncthing and check it before you spend.
- **Light and dark themes**.
- **Exact money**: all amounts are stored as whole cents, so there is no rounding drift.

![Perpetual Calendar](screenshots/perpetual-calendar.png)
![Transactions](screenshots/transactions.png)
![Agenda](screenshots/agenda.png)

## Install

Download `Cashdays.flatpak` from the [latest release](https://github.com/Triqstr/cashdays/releases/latest), then:

```
flatpak install --user Cashdays.flatpak
flatpak run io.github.Triqstr.Cashdays
```

The app is about 21 MB installed. It needs the Freedesktop runtime, which Flatpak downloads if you don't have it.

Your data is a single file, `finance_config.json`, kept in the app's own folder: `~/.var/app/io.github.Triqstr.Cashdays/data/cashdays/`. Cashdays saves it automatically. Back it up now and then.

**Upgrading from versions before 0.1.4:** the app ID changed from `io.github.cashdays.Cashdays`. Copy your old data folder to the new location and remove the old app:

```
mkdir -p ~/.var/app/io.github.Triqstr.Cashdays/data
cp -r ~/.var/app/io.github.cashdays.Cashdays/data/cashdays ~/.var/app/io.github.Triqstr.Cashdays/data/
flatpak uninstall io.github.cashdays.Cashdays
```

## Tray and notifications

Notifications work on any desktop with a notification service (XFCE, KDE Plasma, GNOME, Cinnamon, MATE, LXQt and others).

The tray icon needs a tray that supports the StatusNotifierItem standard. KDE Plasma, Cinnamon, MATE, LXQt and Budgie have one built in. XFCE needs the Status Tray Plugin on a panel. GNOME needs the AppIndicator extension. On Wayland, apps cannot hide their own window, so closing minimizes it instead. If your desktop has no tray, closing the window quits Cashdays.

Reminders only arrive while Cashdays is running.

**On a phone:** the [phone version](https://github.com/Triqstr/cashdays/tree/phone-web/web) shows a bill banner when you open it, but it can't send notifications. If you mostly use Cashdays on your phone, set a daily reminder in your phone's calendar to check it.

## Build from source

You need Rust (edition 2024) and a C toolchain.

```
git clone https://github.com/Triqstr/cashdays.git
cd cashdays
cargo build --release
cargo test
./target/release/finance_cal
```

There is also a command-line mode; run it with `--help` to see the options.

## Project status

Cashdays is in beta. The main features work, and automated tests check the code, but expect some bugs and changes. Version numbers starting with 0 (such as 0.1.9) mean the same thing: not yet stable. This covers the desktop app and the phone version.

As far as I know, I am the only person using Cashdays day to day so far.

I plan to call it 1.0 when:

- I have used it with my own real bills for two or three months with no wrong numbers and no lost data.
- New versions reliably open data files from older versions.
- Several other people have used it without serious bugs.

While it is in beta, please:

- **Copy your backups somewhere else.** Backups are saved in a `backups` folder next to your data file, so losing the disk or phone would lose both. Keep a copy on a USB stick or another computer. On the phone, backups are under Options > Backups.
- **Check that deposits are marked cleared.** Once a deposit's date comes, it counts in your balance only after you mark it cleared on Transactions.
- **Update every device before sharing one data file.** Version 0.1.9 and older can erase newer details, such as items cleared early, when they save.

Until then, keep backups (Settings > Backups). If something looks wrong, please [open an issue](https://github.com/Triqstr/cashdays/issues).

## How this was made

I am not a programmer by background. The code was written with the help of an AI assistant (Claude, by Anthropic). I direct the design, test every change on my own computer and use the app daily, but I did not write the Rust code by hand. Bug reports and code reviews from people who can read Rust are very welcome.

## Thanks

Thanks to Asher Simcha ([@AshersPrograms](https://github.com/AshersPrograms)) for reporting bugs and suggesting improvements that made Cashdays better.

## Support

If Cashdays is useful to you, you can support its development on [Ko-fi](https://ko-fi.com/futureflow).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
