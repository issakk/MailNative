//! MailNative: the desktop shell around the vendored MailX engine.
//!
//! The engine (`mailx_core`) owns accounts, sync, storage and sending. This
//! crate owns everything the user sees: a CPUI window drawn on the CPU, with no
//! webview, no browser engine and no AI surface.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod host;
mod model;
mod secrets;
mod ui;
mod util;

use cpui::Options;

fn main() -> Result<(), cpui::Error> {
    let state = app::App::boot();
    let options = Options::new("MailNative")
        .size(1180, 760)
        .min_size(900, 560)
        .centered()
        .locale(cpui::Locale::zh_cn());
    cpui::run(options, state)
}
