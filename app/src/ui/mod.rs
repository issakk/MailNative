//! The window: a sidebar, the message list and the reading pane.

pub mod dialogs;
pub mod messages;
pub mod reader;
pub mod sidebar;

use cpui::{IconName, Ui};

use crate::app::App;

pub fn render(app: &mut App, ui: &mut Ui<'_>) {
    // Dialogs opened from any pane find their own way here.
    if app.open_add {
        ui.open_dialog(dialogs::ADD_ACCOUNT);
        app.open_add = false;
    }
    if app.open_compose {
        ui.open_dialog(dialogs::COMPOSE);
        app.open_compose = false;
    }
    ui.row().fill().children(|ui| {
        sidebar::render(app, ui);
        messages::render(app, ui);
        reader::render(app, ui);
    });
    dialogs::render_add_account(app, ui);
    dialogs::render_compose(app, ui);
}

/// The window shown when the profile cannot be opened at all.
pub fn fatal(ui: &mut Ui<'_>, error: &str) {
    let t = ui.theme();
    ui.column()
        .fill()
        .justify_center()
        .items_center()
        .gap(10)
        .p(32)
        .children(|ui| {
            ui.icon(IconName::Error)
                .size(28)
                .text_color(t.danger);
            ui.heading("MailNative 无法启动");
            ui.text(error).muted();
            ui.text("请检查数据目录的读写权限，然后重新打开应用。")
                .text_sm()
                .muted();
        });
}
