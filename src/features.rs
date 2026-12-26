//! Text for the Features tab: what is new in the latest release, then everything Cashdays can
//! do, grouped by where you find it. Only text lives here; `gui.rs` draws it.
//!
//! When a release adds something: move last release's `NEW_FEATURES` into the right
//! sections below (the test at the bottom checks they are there), set `NEW_IN_VERSION`, and
//! list the new things in `NEW_FEATURES`.

/// The release whose new features are listed at the top of the tab.
pub const NEW_IN_VERSION: &str = "0.1.11";

pub struct Feature {
    pub name: &'static str,
    /// Where to find it in the window.
    pub place: &'static str,
    pub text: &'static str,
}

pub struct Section {
    pub title: &'static str,
    pub features: &'static [Feature],
}

/// New in `NEW_IN_VERSION`. Each of these is also listed in its section of `SECTIONS`.
pub const NEW_FEATURES: &[Feature] = &[UPDATES, BANK_CHECK, TICK_TRANSFERS, END_OF_CLEARED, SPLIT, LAST_NEXT_MONTH];

const FEATURES_TAB: Feature = Feature {
    name: "Features tab",
    place: "Features tab",
    text: "This page. What is new in the latest release is at the top, followed by everything \
           Cashdays can do, grouped by tab.",
};

const CLEAR_EARLY: Feature = Feature {
    name: "Clear bills and deposits early",
    place: "Transactions",
    text: "When your pay comes early, or a bill goes through early, tick it cleared that day. It \
           then counts in your balances from that day instead of its own date. Untick it to put \
           it back.",
};

const SEARCH_ELSEWHERE: Feature = Feature {
    name: "Search tells you about other accounts",
    place: "Transactions > Search",
    text: "When you search one account and other accounts have matches too, a red bar above the list \
           says how many. Click Show all to switch to All accounts and see them.",
};

const ONE_OFF_TODAY: Feature = Feature {
    name: "New one-offs start on today's date",
    place: "Agenda > One-Off Deposits & Withdrawals",
    text: "The date for a new one-off is always today until you change it. A date you type is \
           used for that one entry, and then the box goes back to today.",
};

const SPLIT: Feature = Feature {
    name: "Split one purchase",
    place: "Agenda > One-Off Deposits & Withdrawals",
    text: "One trip to the store can cover groceries, household things and more. Click Split on the \
           one-off and give each part a name and an amount. It stays one payment with one tick, as \
           at your bank, and what you don't split is worked out for you. Search Transactions for a \
           part's name and only that part is added up.",
};

const BANK_CHECK: Feature = Feature {
    name: "Check with bank",
    place: "Transactions",
    text: "Type the balance your bank shows for an account. Cashdays compares it with everything \
           you have ticked, and says whether it matches or how much it is off. The list shows what \
           isn't ticked yet, and an item for exactly the missing amount is pointed out. What you \
           type isn't saved.",
};

const TICK_TRANSFERS: Feature = Feature {
    name: "Tick transfers",
    place: "Transactions",
    text: "Transfers are listed on Transactions with a tick box for each of the two accounts, \
           because each one shows up separately at the bank. A transfer counts on its date whether \
           it is ticked or not. Tick it early and it counts from that day, in both accounts.",
};

const END_OF_CLEARED: Feature = Feature {
    name: "End of Cleared",
    place: "Transactions",
    text: "A button beside Hide cleared that scrolls to the latest cleared transaction, so you can pick \
           up where you left off in a long list. It is gray when no cleared transaction is showing.",
};

const UPDATES: Feature = Feature {
    name: "Check for updates",
    place: "Settings > Updates",
    text: "Check for updates looks for a newer Cashdays and installs it while you keep working. \
           Restart to update then appears: it saves, backs up your data and opens the new \
           version. Works when Cashdays was installed from its web page, as the README \
           describes. Cashdays itself still has no internet access; Flatpak does the download.",
};

const NO_TAGS: Feature = Feature {
    name: "Shorter lines on Daily Balances",
    place: "Daily Balances",
    text: "Bills and deposits are listed by name and amount only, without tags such as \
           \"[Fixed Payment]\" or \"[One-Off Deposit]\" in front.",
};

const LOWEST_MONTH: Feature = Feature {
    name: "Lowest balance this month",
    place: "Daily Balances",
    text: "A line above the list shows the lowest balance from today to the end of this month, \
           and the day it happens, for one account or all of them together. It is red when it is \
           under Warn below in Settings.",
};

const LAST_NEXT_MONTH: Feature = Feature {
    name: "Last balance next month",
    place: "Daily Balances",
    text: "Beside the lowest balance this month is the balance on the last day of next month, so you \
           can see where next month ends. It is for one account or all of them together, and red \
           when it is under Warn below in Settings.",
};

const SKIP_ANY: Feature = Feature {
    name: "Skip a bill once",
    place: "Agenda > any kind of bill > Skips",
    text: "Works for monthly, yearly, twice-a-year, quarterly and every-two-weeks bills. Type the \
           due date of one payment and click + Skip. Only that payment is skipped; click x to \
           undo.",
};

const MARKS_FOLLOW: Feature = Feature {
    name: "Edited bills and paychecks stay cleared",
    place: "Agenda",
    text: "Change the name, amount, account or day of a bill, paycheck or one-off, and the ones \
           you already marked cleared stay cleared. Past paychecks no longer go back to waiting \
           and drop out of your balance. The same goes for rules moved to another account when \
           you remove one.",
};

const LOADS_CHANGES: Feature = Feature {
    name: "Loads changes made somewhere else",
    place: "Every tab",
    text: "When your data file is changed outside this window, for example from another device \
           through Syncthing, Cashdays loads the change by itself within a few seconds. It asks \
           Reload or Keep mine only when this window has unsaved changes too, and it looks again \
           right before every save, so a change that just arrived is never saved over. Reload \
           takes the other version. Keep mine saves yours and keeps the other one as a copy.",
};

const ONE_OFF_DIRECTION: Feature = Feature {
    name: "Deposit or Withdrawal on every one-off",
    place: "Agenda > One-Off Deposits & Withdrawals",
    text: "Each one-off has a Deposit / Withdrawal choice, and amounts are typed without a sign. \
           Changing the amount can no longer turn a withdrawal into a deposit by accident.",
};

const DELETE_ALL: Feature = Feature {
    name: "Delete All Transactions",
    place: "Bottom of the Agenda",
    text: "Deletes every one-off and every transfer, and keeps your accounts, Social Security and \
           all income and payment rules. It asks first, shows each account's balance before and \
           after, and makes a backup in Settings > Backups.",
};

const SCROLL_BARS: Feature = Feature {
    name: "Scroll bars that are easy to see",
    place: "Every tab",
    text: "Scroll bars are wide, stand out in both the dark and the light theme, and stay \
           visible whenever there is more to scroll to.",
};

const DEPOSITS_WAIT: Feature = Feature {
    name: "Deposits wait until cleared",
    place: "Daily Balances and Transactions",
    text: "Once a deposit's date comes, it counts in your balances only after you mark it \
           cleared on the Transactions tab. Until then Daily Balances lists it as waiting to \
           clear. Once cleared it counts on its own date. Future deposits still show in the \
           forecast, and withdrawals and transfers always count. Deposits from before you first \
           ran this version keep counting, so old ones you never cleared don't disappear.",
};

const BACKUPS: Feature = Feature {
    name: "Backups",
    place: "Settings > Backups",
    text: "Back up now saves a copy of all your data in the backups folder next to your data \
           file, with the date and time in its name. Restore puts a backup back: it checks the \
           file first, asks before replacing anything, and backs up your current data so you can \
           go back. To move backups to or from a USB stick or another computer, copy files out \
           of or into that folder (Copy path shows where it is) and click Refresh. Quick \
           References has the same steps for the command line.",
};

const HIDE_NET: Feature = Feature {
    name: "Hide the Net column",
    place: "Daily Balances",
    text: "Tick Hide Net to leave out the Net column (each day's change). The balance and the \
           scheduled items move left into the space. Untick it to bring Net back. Cashdays \
           remembers your choice.",
};

const CALENDAR_JOURNAL: Feature = Feature {
    name: "Calendar journal view",
    place: "Perpetual Calendar > Journal view",
    text: "Tick Journal view and the month fills the page as a journal: each date with its bills \
           and deposits for all accounts listed under it, showing the description, the amount and \
           the account. Transfers are listed too, with both accounts, such as Main to Savings. Ticking it also switches Daily Balances to All accounts, so both show \
           the same bills. Under each date, End of day shows the balance of every account with \
           something that day, from the Anchor Date on. Cashdays always starts with the grid. \
           Long text wraps, and the page scrolls when the month doesn't fit. Show empty dates \
           also lists the days with nothing scheduled; today is always listed. < Prev, Next > \
           and Today change the month, and clicking a date opens it on the Transactions tab. \
           Cashdays remembers Show empty dates.",
};

const START_AT_LOGIN: Feature = Feature {
    name: "Start when the computer starts",
    place: "Settings > Starting Cashdays",
    text: "Tick Start Cashdays when the computer starts and Cashdays starts by itself when \
           you log in, waiting in the system tray so bill reminders and the phone file keep \
           working. Untick it and Cashdays starts only when you open it. Without a tray the \
           window opens instead. This works on every desktop and in the Flatpak.",
};

const DAY_COLUMN: Feature = Feature {
    name: "Day column with Sundays marked",
    place: "Daily Balances",
    text: "A Day column before the date shows Sun, Mon, Tue, Wed, Thu, Fri or Sat. Sundays have \
           a purple badge so each week is easy to pick out, in both the dark and the light theme.",
};

const PHONE_FILE: Feature = Feature {
    name: "Lowest balance on your phone",
    place: "export folder next to your data file",
    text: "Cashdays writes lowest_balance.txt when it starts, after every save, when you open \
           or close the window, once an hour while it runs (also hidden in the tray), and right \
           after midnight. Before, it only changed on start and on save, so a Cashdays left \
           running in the tray kept an old file. The file lists the lowest balance of your Main \
           account for the rest of this month and for next month, today's balance, and a \
           warning if either is below Warn below. Its Updated line shows the date and time it \
           was written. Share the export folder to your phone with Syncthing (steps in Quick \
           References).",
};

const SETTINGS_TAB: Feature = Feature {
    name: "Settings tab",
    place: "Settings",
    text: "Theme, text size, text colors for the dark and the light theme, Warn below, Show \
           every day, the Anchor Date and the bill reminder Banner and Notifications switches \
           are together on one tab. Daily Balances keeps Show, Days Ahead, Hide past dates, Hide \
           Net and Today; the top row keeps A- and A+.",
};

const SAVED_RIGHT_AWAY: Feature = Feature {
    name: "Every change is saved right away",
    place: "Everywhere",
    text: "Typing in a rule that is already in the Agenda (its name, amount, day or dates) now \
           saves at once, like everything else. Closing the window to the tray and Quit also \
           save anything not saved yet. Days Ahead and Show every day are now remembered too.",
};

const STARTING_LOCK: Feature = Feature {
    name: "Starting balances and the Anchor Date are locked",
    place: "Agenda > Accounts, Settings > Daily Balances",
    text: "Each account's starting balance and the Anchor Date show as plain text once they are \
           set. Click Edit and confirm in the popup to change one; Done, or leaving the tab, locks \
           it again. Every balance is counted from them, so they can't be changed by accident.",
};

const TEXT_SIZE: Feature = Feature {
    name: "Text size",
    place: "Top row > Font, Settings > Look",
    text: "A- and A+ in the top row make all text smaller or larger. In Settings you can also \
           type a size from 1.00x to 2.30x. Cashdays remembers it. A size saved by an older version outside that range is moved \
           to the nearest allowed size when Cashdays starts.",
};

const PLAIN_TRANSFERS: Feature = Feature {
    name: "Transfers written in plain words",
    place: "Daily Balances, Agenda > Transfers",
    text: "Transfers read \"Transfer to Savings\", \"Transfer from Savings\" and, with All \
           accounts, \"Transfer Main to Savings\". The arrows used before showed as empty \
           boxes with some fonts. The Agenda uses \"to\" between the two account boxes too.",
};

const CALENDAR_CLICK: Feature = Feature {
    name: "Click a calendar day to see its bills and deposits",
    place: "Perpetual Calendar",
    text: "Click any day and the Transactions tab opens on just that day, listing every bill \
           and deposit of every account, including ones already marked cleared. The account \
           filter, the search box and Hide cleared are reset so nothing is hidden. Back to \
           Calendar returns to the calendar; Default range goes back to the usual list.",
};

const MAIN_FIRST: Feature = Feature {
    name: "Daily Balances opens on your Main account",
    place: "Daily Balances",
    text: "If you have an account named Main, Daily Balances shows it when Cashdays starts. \
           Without one it shows All accounts. Use the Show box to switch at any time.",
};

const NEWEST_FIRST: Feature = Feature {
    name: "New box on top, newest rules first",
    place: "Agenda",
    text: "In every Agenda section the boxes for adding a new rule are at the top, and the \
           rules you added most recently are listed first, so a rule you just added appears \
           right under the New box.",
};

pub const SECTIONS: &[Section] = &[
    Section {
        title: "Daily Balances",
        features: &[
            Feature {
                name: "Day-by-day balance forecast",
                place: "Daily Balances",
                text: "Starts on the Anchor Date with each account's starting balance, then adds \
                       every scheduled deposit and subtracts every bill, day by day, until Days \
                       Ahead days past today. Each row shows the date, the day's net change, the \
                       balance at the end of the day and what was scheduled.",
            },
            MAIN_FIRST,
            DAY_COLUMN,
            HIDE_NET,
            DEPOSITS_WAIT,
            CLEAR_EARLY,
            BANK_CHECK,
            TICK_TRANSFERS,
            Feature {
                name: "One account or all accounts",
                place: "Daily Balances > Show",
                text: "Pick one account, or All accounts to see a Total column plus one column \
                       per account. With All accounts the Date and Total columns stay in place \
                       while you scroll sideways.",
            },
            Feature {
                name: "Low-balance warning",
                place: "Settings > Daily Balances > Warn below",
                text: "Any balance under this amount is shown in red in the list. The lowest \
                       balance this month, above the list, turns red too.",
            },
            LOWEST_MONTH,
            LAST_NEXT_MONTH,
            NO_TAGS,
            Feature {
                name: "Choose which days to show",
                place: "Daily Balances",
                text: "Days Ahead (on Daily Balances) sets how far into the future to look. \
                       Normally only days with something scheduled are listed; tick Show every \
                       day in Settings to list every date. Hide past dates (on Daily Balances) \
                       leaves out the days before today. All three are remembered.",
            },
            Feature {
                name: "Highlight from a date onward",
                place: "Daily Balances",
                text: "Click a date to shade that row and every row after it, for example from \
                       payday on. Click the same date again to remove the shading.",
            },
            PLAIN_TRANSFERS,
            Feature {
                name: "Jump to today",
                place: "Daily Balances",
                text: "The Today button, or the TODAY marker in the list, scrolls to today's row.",
            },
            Feature {
                name: "Anchor Date",
                place: "Daily Balances, Settings > Daily Balances",
                text: "The date your starting balances are true as of. The first time, you set \
                       it right on Daily Balances. After that it is in Settings, behind an Edit \
                       button that asks first. Change it only when you re-base your starting \
                       balances.",
            },
        ],
    },
    Section {
        title: "Perpetual Calendar",
        features: &[
            Feature {
                name: "Month calendar",
                place: "Perpetual Calendar",
                text: "Move with < Prev and Next >, or type a year and month. Today jumps back to \
                       the current month. Days with something scheduled are green and marked *; \
                       today is shown in brackets.",
            },
            Feature {
                name: "Hover to preview a day",
                place: "Perpetual Calendar",
                text: "Rest the mouse on a day to see each bill and deposit, its amount and its \
                       account.",
            },
            CALENDAR_CLICK,
            CALENDAR_JOURNAL,
        ],
    },
    Section {
        title: "Transactions",
        features: &[
            Feature {
                name: "List of upcoming and recent transactions",
                place: "Transactions",
                text: "Every scheduled bill and deposit between From and To. Quick buttons: \
                       Default (7 days back through Days Ahead), This month, Next 30 days and \
                       All (Anchor Date through Days Ahead). The Account box shows one account \
                       or all of them.",
            },
            Feature {
                name: "Mark transactions cleared",
                place: "Transactions > Cleared",
                text: "Tick the box when a bill or deposit has really gone through your bank. \
                       Its description is crossed out and the amount turns grey. Clearing a bill \
                       also ends its reminder. Two identical bills on the same day are cleared \
                       separately.",
            },
            MARKS_FOLLOW,
            END_OF_CLEARED,
            Feature {
                name: "Hide cleared",
                place: "Transactions",
                text: "Hides rows you already cleared. Rows you clear while it is on stay on \
                       screen until you switch it off and on again, so they don't jump away.",
            },
            Feature {
                name: "Search with totals",
                place: "Transactions > Search",
                text: "Type part of a description (capital letters don't matter) to show only \
                       matching rows. A line above the list adds up their withdrawals, deposits \
                       and net, within the From/To range.",
            },
            SEARCH_ELSEWHERE,
            Feature {
                name: "Add up selected rows",
                place: "Transactions",
                text: "Drag across rows, or click one, to see the income, expenses and net of \
                       the selection. Hold the mouse near the top or bottom of the list while \
                       dragging and it scrolls, faster the closer you are to the edge, so you can \
                       select more rows than fit on the screen. Ctrl+click adds or removes a \
                       single row. Clear empties the selection.",
            },
        ],
    },
    Section {
        title: "Agenda (your accounts and rules)",
        features: &[
            Feature {
                name: "Several accounts",
                place: "Agenda > Accounts",
                text: "Add as many accounts as you like, each with its own name and starting \
                       balance (see Starting balances and the Anchor Date are locked). When you remove one, a \
                       window lists the rules and transfers that use it and asks you to choose \
                       whether its rules move to another account or are deleted with it. Nothing \
                       is chosen for you. A backup of your data is kept first.",
            },
            Feature {
                name: "Pick the account for each rule",
                place: "Agenda",
                text: "Adding new rules to (top of the Agenda) chooses the account for rules you \
                       add. Every rule also has its own account box, so you can move it later.",
            },
            STARTING_LOCK,
            NEWEST_FIRST,
            ONE_OFF_DIRECTION,
            ONE_OFF_TODAY,
            SPLIT,
            DELETE_ALL,
            Feature {
                name: "Income rules",
                place: "Agenda",
                text: "Monthly Income (one day a month), Semimonthly Income (two days a month), \
                       Weekly Income (every 7 days from a start date), Biweekly Income (every 14 \
                       days from a start date) and Social Security.",
            },
            Feature {
                name: "Social Security payment dates",
                place: "Agenda > Social Security Income",
                text: "Enter your birth day and Cashdays picks the right Wednesday: birth day \
                       1-10 is the 2nd Wednesday, 11-20 the 3rd, 21-31 the 4th. Tick Fixed day \
                       for a set day instead, such as the 1st for SSI or the 3rd for people who \
                       started before 1997.",
            },
            Feature {
                name: "Bill rules",
                place: "Agenda",
                text: "Fixed Payments (monthly bills), Yearly Payments, Semiannual Payments \
                       (every 6 months from a start month), Quarterly Payments (every 3 months \
                       from a start month) and Biweekly Payments (every 14 days from a start \
                       date).",
            },
            Feature {
                name: "One-Off deposits and withdrawals",
                place: "Agenda > One-Off Deposits & Withdrawals",
                text: "A single deposit or withdrawal on one date, such as a refund or a repair. \
                       Also handy for correcting an account's balance, or for the difference \
                       when a variable bill comes in higher than your estimate.",
            },
            Feature {
                name: "Transfers between accounts",
                place: "Agenda > Transfers",
                text: "Move money from one account to another on a date. Each account's balance \
                       changes, but your total across all accounts stays the same.",
            },
            Feature {
                name: "Short months handled",
                place: "Agenda",
                text: "A rule set for day 31 (or 29, 30) lands on the last day of shorter \
                       months, so a bill is never lost in February.",
            },
            Feature {
                name: "Start and end dates (From / To)",
                place: "Agenda",
                text: "Give a rule a From date, a To date, or both, and it only counts between \
                       them. Useful for raises and cost-of-living increases, rent changes and \
                       subscriptions that end.",
            },
            SKIP_ANY,
            Feature {
                name: "Date checks",
                place: "Agenda, and an orange bar on every tab",
                text: "A date that isn't a real YYYY-MM-DD date gets a red note beside its box. \
                       An orange bar names each rule with a bad date until it is fixed; Fix in \
                       Agenda takes you there. The rule with the bad date is left out, and \
                       everything else keeps working.",
            },
            Feature {
                name: "Yearly tidy-up of old One-Offs",
                place: "Bottom of the Agenda",
                text: "Clear One-Off Entries Before Anchor Date removes only entries older than \
                       the Anchor Date, which no longer affect any balance. It asks \
                       before deleting. See Quick References for the safe order of steps.",
            },
            Feature {
                name: "Quick References",
                place: "Agenda > Quick References",
                text: "Short tips on every rule type, variable bills, the yearly tidy-up, \
                       themes, reminders, supported desktops and syncing to your phone.",
            },
        ],
    },
    Section {
        title: "Reminders",
        features: &[
            Feature {
                name: "Bill reminder bar",
                place: "Top of every tab",
                text: "From the day before a bill is due, a red bar names it, its amount and \
                       when it is due. It stays until you click Dismiss or mark the bill cleared \
                       on the Transactions tab. Turn it off in Settings > Bill reminders > Banner.",
            },
            Feature {
                name: "Desktop notifications",
                place: "Settings > Bill reminders > Notifications",
                text: "While a bill reminder is showing, Cashdays sends a desktop notification \
                       right away and then every hour, until you dismiss it. Deposits and \
                       transfers never remind.",
            },
            Feature {
                name: "Keeps running in the system tray",
                place: "System tray",
                text: "If your desktop has a tray, closing the window keeps Cashdays running \
                       there so reminders keep coming. Click the tray icon to show it again; \
                       Quit (in the window or the tray menu) closes it for real. On Wayland the \
                       window is minimized instead of hidden. Without a tray, closing quits.",
            },
            Feature {
                name: "New-year reminder",
                place: "Top of every tab, after New Year's Day",
                text: "When a new year starts, a bar reminds you to review your Fixed Payments \
                       and the rules with From/To dates (cost-of-living raises, rent, \
                       subscriptions). Review in Agenda takes you there; Dismiss hides it for \
                       the year.",
            },
        ],
    },
    Section {
        title: "Your data",
        features: &[
            SAVED_RIGHT_AWAY,
            BACKUPS,
            SCROLL_BARS,
            Feature {
                name: "Where your data is",
                place: "Bottom line of the window",
                text: "The bottom line of the window says when the file was saved. Your data is \
                       in ~/.local/share/cashdays/finance_config.json, or with the Flatpak in \
                       ~/.var/app/io.github.Triqstr.Cashdays/data/cashdays/. The Save All Changes \
                       buttons save at once too.",
            },
            Feature {
                name: "Safe saving",
                place: "Behind the scenes",
                text: "The file is written to a temporary copy first and then swapped in, so a \
                       crash or power cut leaves either the old file or the new one, never a \
                       half-written one.",
            },
            LOADS_CHANGES,
            Feature {
                name: "Protection from newer versions",
                place: "Red bar or start-up window",
                text: "If your data file was saved by a newer Cashdays, this version will not \
                       change it. It tells you so, with the file's location, instead of risking \
                       your data.",
            },
            Feature {
                name: "Exact money",
                place: "Behind the scenes",
                text: "Amounts are kept as whole cents, so totals never drift by a penny. Files \
                       from old versions are upgraded automatically, and a backup of the \
                       original is kept.",
            },
        ],
    },
    Section {
        title: "Phone",
        features: &[PHONE_FILE],
    },
    Section {
        title: "Settings",
        features: &[UPDATES, SETTINGS_TAB, START_AT_LOGIN],
    },
    Section {
        title: "Look and feel",
        features: &[
            FEATURES_TAB,
            Feature {
                name: "Light and dark theme",
                place: "Settings > Look > Theme",
                text: "Dark, or Light with the soft blue-green Snowblind Sunset colors.",
            },
            TEXT_SIZE,
            Feature {
                name: "Text color",
                place: "Settings > Look",
                text: "Pick the text color for the dark theme and for the light theme; each is \
                       remembered.",
            },
            Feature {
                name: "Donate",
                place: "Second row, right side",
                text: "The Donate>>> link and the Cashdays icon open the Ko-fi page.",
            },
        ],
    },
    Section {
        title: "Command line",
        features: &[Feature {
            name: "Use Cashdays from a terminal",
            place: "Terminal",
            text: "Start the program with a word after its name: balance prints the daily \
                   balances (--days N for how far, --all-days to list every day), cal \
                   [YEAR MONTH] prints a month calendar, guide prints short rule guides. \
                   --today YYYY-MM-DD pretends today is another date. --help lists everything.",
        }],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = &'static Feature> {
        SECTIONS.iter().flat_map(|s| s.features.iter())
    }

    #[test]
    fn every_feature_has_a_name_a_place_and_an_explanation() {
        for f in NEW_FEATURES.iter().chain(all()) {
            assert!(!f.name.trim().is_empty());
            assert!(!f.place.trim().is_empty(), "{}", f.name);
            assert!(f.text.split_whitespace().count() >= 8, "explain \"{}\" more", f.name);
        }
        println!(
            "{} new features, {} features in {} sections",
            NEW_FEATURES.len(),
            all().count(),
            SECTIONS.len()
        );
    }

    #[test]
    fn new_features_are_also_in_the_full_list() {
        for f in NEW_FEATURES {
            let listed = all().any(|g| g.name == f.name);
            assert!(listed, "\"{}\" is missing from SECTIONS", f.name);
        }
    }

    #[test]
    fn no_feature_is_listed_twice() {
        let mut names: Vec<&str> = all().map(|f| f.name).collect();
        let n = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n);
    }
}
