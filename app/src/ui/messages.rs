//! The message list: a search box, the rows and the status line.

use cpui::{IconName, Ui};

use crate::app::App;
use crate::util;

pub fn render(app: &mut App, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let rows = app.rows.clone();
    let selected = app.detail_id.clone();
    let status = app.status.clone();
    let can_undo = app.undo_delete.is_some();
    let empty = app.is_empty();

    let mut open: Option<String> = None;
    let mut star: Option<(String, bool)> = None;

    ui.column()
        .w(408)
        .h_fill()
        .bg(t.background)
        .children(|ui| {
            // Search and the two list-wide actions.
            ui.row()
                .w_fill()
                .p(8)
                .gap(6)
                .items_center()
                .children(|ui| {
                    let mut search = std::mem::take(&mut app.search);
                    let submitted = ui
                        .text_input(&mut search)
                        .small()
                        .w_fill()
                        .placeholder("搜索邮件")
                        .icon(IconName::Search)
                        .submitted();
                    app.search = search;
                    if ui
                        .button("刷新")
                        .outline()
                        .small()
                        .icon(IconName::Refresh)
                        .clicked()
                    {
                        app.refresh_sync();
                    }
                    if submitted {
                        app.apply_search();
                    }
                    if ui
                        .button("写信")
                        .primary()
                        .small()
                        .icon(IconName::Send)
                        .clicked()
                    {
                        app.start_compose();
                    }
                });
            ui.separator();

            if empty {
                ui.column()
                    .w_fill()
                    .h_fill()
                    .justify_center()
                    .items_center()
                    .children(|ui| {
                        ui.empty("这里没有邮件")
                            .icon(IconName::Inbox)
                            .description("同步完成后，这个文件夹里的邮件会出现在这里。")
                            .children(|ui| {
                                if ui.button("立即同步").outline().small().clicked() {
                                    app.refresh_sync();
                                }
                            });
                    });
            } else {
                ui.list(rows.len())
                    .row_height(76)
                    .fill()
                    .show(|ui, index| {
                        let Some(row) = rows.get(index) else {
                            return;
                        };
                        let unread = !row.is_read;
                        let starred = row.is_starred;
                        let is_selected = selected.as_deref() == Some(row.id.as_str());
                        let background = if is_selected {
                            t.background.mix(t.accent, 0.16)
                        } else {
                            t.background
                        };
                        let sender = util::sender_label(&row.from);
                        let when = util::format_when(&row.received_at);
                        let subject = if row.subject.trim().is_empty() {
                            "(无主题)".to_string()
                        } else {
                            row.subject.clone()
                        };
                        let preview = row.preview.clone();
                        let id = row.id.clone();
                        let (_, response) = ui
                            .row()
                            .w_fill()
                            .h_fill()
                            .px(8)
                            .py(6)
                            .gap(8)
                            .bg(background)
                            .children_with_response(|ui| {
                                ui.column().gap(4).items_center().children(|ui| {
                                    let label = if starred { "★" } else { "☆" };
                                    if ui.button(label).small().ghost().icon_only().clicked() {
                                        star = Some((id.clone(), !starred));
                                    }
                                    if unread {
                                        ui.text("●").text_sm().text_color(t.accent);
                                    }
                                });
                                ui.column().w_fill().gap(2).children(|ui| {
                                    ui.row()
                                        .w_fill()
                                        .items_center()
                                        .gap(8)
                                        .children(|ui| {
                                            let name = ui.text(sender).truncate();
                                            if unread {
                                                name.font_semibold();
                                            }
                                            ui.spacer();
                                            ui.text(when).text_sm().muted();
                                        });
                                    let subject_text = ui.text(subject).truncate();
                                    if unread {
                                        subject_text.font_semibold();
                                    }
                                    ui.text(preview).text_sm().muted().line_clamp(1);
                                });
                            });
                        if response.clicked() && !is_selected {
                            open = Some(id);
                        }
                        if response.hovered() {
                            ui.set_cursor(cpui::CursorIcon::Pointer);
                        }
                    });
            }

            ui.separator();
            ui.row()
                .w_fill()
                .p(8)
                .gap(8)
                .items_center()
                .children(|ui| {
                    if let Some(status) = status {
                        let color = if status.error {
                            t.danger
                        } else {
                            t.muted_foreground
                        };
                        ui.text(status.text).text_sm().text_color(color).truncate();
                    }
                    ui.spacer();
                    if can_undo && ui.button("撤销删除").small().outline().clicked() {
                        app.undo_last_delete();
                    }
                });
        });

    if let Some((id, wanted)) = star {
        app.toggle_star(&id, wanted);
    }
    if let Some(id) = open {
        app.open_email(id);
    }
}
