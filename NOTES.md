Name decided: Cashdays (crate stays finance_cal, binary stays finance_cal for the launcher).

Flatpak ID: deferred until release-ready; plan is io.github.<yourusername>.Cashdays.

Config: set anchor_date once so projections run continuously year to year.

Known future work: add #[serde(default)] before renaming any config field; the one-off / monthly / fixed / yearly / biweekly 
loops use ui.push_id to avoid widget ID collisions.

Need to add: Hide cleared on Transactions,  config-location change and the Flathub checks, The Anchor Date needs to move to Agenda 
after being set for the first time. In it's place should be a button that says Change Anchor Date, which allows one to change 
the start date in case that feature may be needed. 



Wouldn't it be better if we had a way to delete a fixed payment if we don't pay it, just for a single month, not the whole 
year. This should be able to be done over and over without deleting the instance for the year.

Install Cashdays.flatpak with
flatpak install --user -y ./Cashdays.flatpak

Other projects: Appointments calendar, To do list, Money owed, weight loss tracker, 

git log --oneline
Start here
Check Anchor Date to be sure it doesn't change.
For Flathub, your app ID io.github.cashdays.Cashdays means the repo must live under a GitHub account or org named cashdays, 
for example github.com/cashdays/cashdays. If your GitHub username is something else, we'd need to change the app ID or 
create that org. Put this in your next chat so the manifest and metainfo are built on the right ID and repo URL.


Use the prompt next!!!
Attach main.rs, rules.rs, gui.rs, Cargo.toml, Cargo.lock and the manifest .json. Use the new versions from this chat, not your old copies.

A few things to know:

Search: I can look up Flathub's current rules then, as long as web search is on.
Screenshots: if you also attach a couple of screenshots of the app, I can use them for the metainfo.
Licence: tell me which one you want, such as MIT or GPL-3.0, or I'll have to ask.
Testing: I may not be able to run a real flatpak-builder in my environment, so you'd likely do the final build on your 
machine.

Prompt
I have a Rust desktop app, "Cashdays" (crate finance_cal, eframe/egui 0.31, GUI + CLI),
that I want to publish on Flathub. App ID: io.github.cashdays.Cashdays. Donation link: https://ko-fi.com/futureflow

Attached: Cargo.toml, Cargo.lock, main.rs, rules.rs, gui.rs (plus my flatpak manifest .json).

Please do two things:
1. Config location: the app currently reads/writes finance_config.json relative to the
   directory it's launched from (CONFIG_PATH). Change it to use the XDG data directory
   (e.g. ~/.var/app/<id>/data inside Flatpak), with a one-time migration that copies an
   existing ./finance_config.json if the new location has none. Then remove
   --filesystem=home from the manifest. Money is integer cents (config "version": 2) and
   must stay that way. Don't remove any features. Give me complete replacement files.
2. Flathub checks: look up the CURRENT Flathub submission requirements and review my
   manifest against them (git tag/commit source instead of a local dir, cargo-sources.json,
   runtime version, AppStream metainfo with OARS/screenshots/releases/donation URL,
   desktop file, icons, license). Tell me what's missing and write the files I need.