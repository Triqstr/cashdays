//! Cashdays engine: dates, money, the scheduling rules, balance projections, bill reminders
//! and safe config-file storage. Nothing here knows about windows, the system tray or
//! desktop notifications, so another front end (or a test) can use it on its own.

pub mod backup;
pub mod bank;
pub mod calendar;
pub mod export;
pub mod ledger;
pub mod marks;
pub mod money;
pub mod reminders;
pub mod rules;
#[cfg(unix)]
pub mod single_instance;
pub mod storage;
