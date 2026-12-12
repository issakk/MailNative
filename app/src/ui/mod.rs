//! The window: a sidebar, the message list and the reading pane, plus the
//! dialogs that can open over them.

pub mod dialogs;
pub mod messages;
pub mod reader;
pub mod sidebar;

use cpui::{IconName, Ui};

use crate::app::App;

const PERMANENT_DELETE: &str = "mailnative-permanent-delete";
const EMPTY_TRASH: &str = "mailnative-empty-trash";
const DELETE_FOLDER: &str = "mailnative-delete-folder";

pub fn render(app: &mut App, ui: &mut Ui<'_>) {
    ui.row().fill().children(|ui| {
        sidebar::render(app, ui);
        messages::render(app, ui);
        reader::render(app, ui);
    });
    dialogs::render_account(app, ui);
    dialogs::render_compose(app, ui);
    dialogs::render_folder(app, ui);
    dialogs::render_settings(app, ui);
    dialogs::render_signature(app, ui);
    confirm_permanent_delete(app, ui);
    confirm_empty_trash(app, ui);
    confirm_delete_folder(app, ui);
}

/// Deleting a local folder moves its mail to the trash, so it asks first.
fn confirm_delete_folder(app: &mut App, ui: &mut Ui<'_>) {
    let Some((_, name)) = app.delete_folder.clone() else {
        if ui.is_dialog_open(DELETE_FOLDER) {
            ui.close_dialog(DELETE_FOLDER);
        }
        return;
    };
    if !ui.is_dialog_open(DELETE_FOLDER) {
        ui.open_dialog(DELETE_FOLDER);
    }
    let confirmed = ui
        .alert_dialog(DELETE_FOLDER, format!("删除文件夹「{name}」？"))
        .description("文件夹里的邮件会移入废纸篓，不会被永久删除。")
        .confirm("删除")
        .danger()
        .confirmed();
    if confirmed {
        app.delete_folder_now();
        return;
    }
    if !ui.is_dialog_open(DELETE_FOLDER) {
        app.delete_folder = None;
    }
}

/// Emptying the trash deletes everything in it for good.
fn confirm_empty_trash(app: &mut App, ui: &mut Ui<'_>) {
    if !app.empty_trash_confirm {
        return;
    }
    if !ui.is_dialog_open(EMPTY_TRASH) {
        ui.open_dialog(EMPTY_TRASH);
    }
    let confirmed = ui
        .alert_dialog(EMPTY_TRASH, "清空废纸篓？")
        .description("废纸篓里的邮件会从服务器上永久删除，无法撤销。")
        .confirm("清空")
        .danger()
        .confirmed();
    if confirmed {
        app.empty_trash_confirm = false;
        app.empty_trash();
        return;
    }
    if !ui.is_dialog_open(EMPTY_TRASH) {
        app.empty_trash_confirm = false;
    }
}

/// Deleting inside the trash deletes for good, so it asks first.
fn confirm_permanent_delete(app: &mut App, ui: &mut Ui<'_>) {
    if app.permanent_delete.is_empty() {
        return;
    }
    if !ui.is_dialog_open(PERMANENT_DELETE) {
        ui.open_dialog(PERMANENT_DELETE);
    }
    let count = app.permanent_delete.len();
    let title = if count > 1 {
        format!("永久删除 {count} 封邮件？")
    } else {
        "永久删除这封邮件？".to_string()
    };
    let confirmed = ui
        .alert_dialog(PERMANENT_DELETE, title)
        .description("它会从服务器上被删除，无法撤销。")
        .confirm("永久删除")
        .danger()
        .confirmed();
    if confirmed {
        app.confirm_permanent_delete();
        return;
    }
    // Closed without confirming: the user changed their mind.
    if !ui.is_dialog_open(PERMANENT_DELETE) {
        app.permanent_delete.clear();
    }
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
            ui.icon(IconName::Error).size(28).text_color(t.danger);
            ui.heading("MailNative 无法启动");
            ui.text(error).muted();
            ui.text("请检查数据目录的读写权限，然后重新打开应用。")
                .text_sm()
                .muted();
        });
}
