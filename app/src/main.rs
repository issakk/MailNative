//! MailNative: the desktop shell around the vendored MailX engine.
//!
//! The engine (`mailx_core`) owns accounts, sync, storage and sending. This
//! crate owns everything the user sees: a CPUI window drawn on the CPU, with no
//! webview, no browser engine and no AI surface.

// No console window in any profile: a debug build used to flash one behind
// the app. Panics go to `<data>/crash.log` instead, see `install_panic_log`.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod host;
mod model;
mod secrets;
mod ui;
mod util;

use cpui::Options;

fn main() -> Result<(), cpui::Error> {
    install_panic_log();
    let state = app::App::boot();
    let options = Options::new("MailNative")
        .size(1180, 760)
        .min_size(900, 560)
        .centered()
        .locale(cpui::Locale::zh_cn());
    cpui::run(options, state)
}

/// With no console, a panic would otherwise leave nothing behind but a closed
/// window. The message and a backtrace are appended to `<data>/crash.log` and
/// still go to stderr, which CI redirects into a file when it opens the app.
fn install_panic_log() {
    let path = util::data_dir().join("crash.log");
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let entry = format!(
            "[{}] {info}\n{}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            std::backtrace::Backtrace::force_capture(),
        );
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            use std::io::Write as _;
            let _ = file.write_all(entry.as_bytes());
        }
    }));
}
