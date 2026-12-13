//! Accounts, built-in views and server folders.

use cpui::{IconName, Ui};
use mailx_core::FolderRole;

use crate::app::App;
use crate::model::{AccountForm, Nav, View};

pub fn render(app: &mut App, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let mut nav = app.nav.clone();
    let mut picked_account: Option<Option<String>> = None;
    let mut start_add = false;
    let mut open_settings = false;
    let mut new_folder = false;
    let mut rename_folder: Option<(String, String)> = None;
    let mut delete_folder: Option<(String, String)> = None;
    let mut cycle_theme = false;
    let mut open_signatures = false;

    ui.column()
        .w(240)
        .h_fill()
        .bg(t.muted)
        .p(8)
        .gap(2)
        .children(|ui| {
            ui.row()
                .w_fill()
                .items_center()
                .gap(8)
                .px(6)
                .py(6)
                .children(|ui| {
                    ui.icon(IconName::Mail).text_color(t.accent);
                    ui.text("MailNative").font_semibold();
                });

            let mut options: Vec<(Option<String>, String)> = Vec::new();
            options.push((None, "全部账号".to_string()));
            for account in &app.accounts {
                options.push((Some(account.id.clone()), account.display_name.clone()));
            }
            let mut current = app.account_filter.clone();
            ui.select(&mut current, &options).small().w_fill();
            if current != app.account_filter {
                picked_account = Some(current);
            }

            ui.separator();
            ui.sidebar_label("文件夹");
            for view in View::ALL {
                let item = ui
                    .sidebar_item(&mut nav, Nav::View(view), view.label())
                    .icon(view.icon());
                let unread = app.unread_for(view);
                if unread > 0 {
                    item.badge(unread);
                }
            }

            let custom: Vec<(String, String, u32)> = app
                .folders
                .iter()
                .filter(|folder| folder.role == FolderRole::Other && folder.selectable)
                .map(|folder| (folder.id.clone(), folder.name.clone(), folder.unread_count))
                .collect();
            ui.separator();
            ui.row().w_fill().items_center().gap(4).children(|ui| {
                ui.text("其他文件夹").text_sm().muted();
                ui.spacer();
                if ui
                    .button("新建文件夹")
                    .ghost()
                    .small()
                    .icon(IconName::FolderPlus)
                    .icon_only()
                    .tooltip("新建文件夹")
                    .clicked()
                {
                    new_folder = true;
                }
            });
            for (id, name, unread) in custom {
                let item = ui
                    .sidebar_item(&mut nav, Nav::Folder(id.clone()), name.clone())
                    .icon(IconName::Folder);
                let item = if unread > 0 { item.badge(unread) } else { item };
                let response = item.response();
                ui.context_menu(&response).children(|ui| {
                    if ui.menu_item("重命名").clicked() {
                        rename_folder = Some((id.clone(), name.clone()));
                    }
                    if ui.menu_item("删除文件夹").danger().clicked() {
                        delete_folder = Some((id.clone(), name.clone()));
                    }
                });
            }

            ui.spacer();
            ui.separator();
            if let Some(label) = app.synced_label() {
                ui.text(format!("上次同步 {label}")).text_sm().muted();
            }
            let (theme_icon, theme_label) = match app.appearance {
                cpui::Appearance::System => (IconName::Monitor, "跟随系统"),
                cpui::Appearance::Light => (IconName::Sun, "浅色"),
                cpui::Appearance::Dark => (IconName::Moon, "深色"),
            };
            if ui
                .button(format!("主题：{theme_label}"))
                .ghost()
                .small()
                .w_fill()
                .icon(theme_icon)
                .clicked()
            {
                cycle_theme = true;
            }
            if ui
                .button("签名")
                .ghost()
                .small()
                .w_fill()
                .icon(IconName::Edit)
                .clicked()
            {
                open_signatures = true;
            }
            ui.row().w_fill().gap(4).children(|ui| {
                if ui
                    .button("添加账号")
                    .outline()
                    .small()
                    .w_fill()
                    .icon(IconName::Plus)
                    .clicked()
                {
                    start_add = true;
                }
                if ui
                    .button("账号设置")
                    .outline()
                    .small()
                    .w_fill()
                    .icon(IconName::Gear)
                    .clicked()
                {
                    open_settings = true;
                }
            });
        });

    if let Some(account) = picked_account {
        app.account_filter = account;
        app.detail = None;
        app.detail_id = None;
        app.reload_all();
    }
    if nav != app.nav {
        app.go(nav);
    }
    if start_add {
        app.add = Some(AccountForm::default());
        app.open_add = true;
    }
    if open_settings {
        app.open_account_settings();
    }
    if new_folder {
        app.open_new_folder();
    }
    if let Some((folder_id, name)) = rename_folder {
        app.open_rename_folder(folder_id, name);
    }
    if let Some(folder) = delete_folder {
        app.delete_folder = Some(folder);
    }
    if cycle_theme {
        app.cycle_appearance();
    }
    if open_signatures {
        app.open_settings();
    }
}
