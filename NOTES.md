Name decided: Cashdays (crate stays finance_cal, binary stays finance_cal for the launcher).

Flatpak ID: deferred until release-ready; plan is io.github.<yourusername>.Cashdays.

Config: set anchor_date once so projections run continuously year to year.

Known future work: add #[serde(default)] before renaming any config field; the one-off / monthly / fixed / yearly / biweekly 
loops use ui.push_id to avoid widget ID collisions.

Need to add: more accounts, 



Wouldn't it be better if we had a way to delete a fixed payment if we don't pay it, just for a single month, not the whole 
year. This should be able to be done over and over without deleting the instance for the year.

Install Cashdays.flatpak with
flatpak install --user -y ./Cashdays.flatpak

Other projects: Appointments calendar, To do list, Money owed, weight loss tracker, 

git log --oneline