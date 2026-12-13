//! The message list: a search box, the rows and the status line. Local drafts
//! take the same place when the drafts view is open.

use cpui::{IconName, Ui};

use crate::app::App;
use crate::util;

pub fn render(app: &mut App, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let drafts_view = app.nav.is_drafts();
    let trash_view = app.nav.is_trash();
    // The rows are moved out for the frame: the list cannot keep `app` borrowed
    // while it draws, and copying a whole page of messages every frame is not
    // free. Everything that changes the engine is deferred until they are back,
    // so no handler ever reads a half-emptied list.
    let rows = std::mem::take(&mut app.rows);
    let drafts = std::mem::take(&mut app.drafts);
    let checked_ids = std::mem::take(&mut app.selection);
    let selected = app.detail_id.clone();
    let status = app.status.clone();
    let can_undo_delete = app.undo_delete.is_some();
    let can_undo_move = app.undo_move.is_some();
    let can_undo_send = app.pending_send.is_some();
    let can_load_more = app.next_cursor.is_some() && !drafts_view;
    let empty = if drafts_view {
        drafts.is_empty()
    } else {
        rows.is_empty()
    };
    let checked_count = checked_ids.len();

    let mut open: Option<String> = None;
    let mut star: Option<(String, bool)> = None;
    let mut open_draft: Option<String> = None;
    let mut delete_draft: Option<String> = None;
    let mut toggles: Vec<(String, bool)> = Vec::new();
    let mut batch: Option<Batch> = None;
    let mut refresh = false;
    let mut start_compose = false;
    let mut apply_search = false;
    let mut ask_empty_trash = false;
    let mut load_more = false;
    let mut undo_send = false;
    let mut undo_move = false;
    let mut undo_delete = false;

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
                        refresh = true;
                    }
                    if submitted {
                        apply_search = true;
                    }
                    if trash_view
                        && ui
                            .button("清空废纸篓")
                            .danger()
                            .small()
                            .icon(IconName::Trash)
                            .clicked()
                    {
                        ask_empty_trash = true;
                    }
                    if ui
                        .button("写信")
                        .primary()
                        .small()
                        .icon(IconName::Send)
                        .clicked()
                    {
                        start_compose = true;
                    }
                });
            ui.separator();

            if empty {
                let title = if drafts_view {
                    "还没有草稿"
                } else {
                    "这里没有邮件"
                };
                let description = if drafts_view {
                    "写信时会自动保存到这里，关掉窗口也不会丢。"
                } else {
                    "同步完成后，这个文件夹里的邮件会出现在这里。"
                };
                ui.column()
                    .w_fill()
                    .h_fill()
                    .justify_center()
                    .items_center()
                    .children(|ui| {
                        ui.empty(title)
                            .icon(if drafts_view {
                                IconName::FileText
                            } else {
                                IconName::Inbox
                            })
                            .description(description)
                            .children(|ui| {
                                if drafts_view {
                                    if ui.button("写一封").primary().small().clicked() {
                                        start_compose = true;
                                    }
                                } else if ui.button("立即同步").outline().small().clicked() {
                                    refresh = true;
                                }
                            });
                    });
            } else if drafts_view {
                ui.list(drafts.len()).row_height(84).fill().show(|ui, index| {
                    let Some(draft) = drafts.get(index) else {
                        return;
                    };
                    let to = if draft.to.is_empty() {
                        "(没有收件人)".to_string()
                    } else {
                        draft
                            .to
                            .iter()
                            .map(util::sender_label)
                            .collect::<Vec<_>>()
                            .join("、")
                    };
                    let subject = if draft.subject.trim().is_empty() {
                        "(无主题)".to_string()
                    } else {
                        draft.subject.clone()
                    };
                    let preview = draft.preview.clone();
                    let when = util::format_when(&draft.updated_at);
                    let kind = draft_kind_label(&draft.kind);
                    let id = draft.id.clone();
                    let (_, response) = ui
                        .row()
                        .w_fill()
                        .h_fill()
                        .px(10)
                        .py(6)
                        .gap(8)
                        .bg(t.background)
                        .children_with_response(|ui| {
                            ui.column().w_fill().gap(2).children(|ui| {
                                ui.row()
                                    .w_fill()
                                    .items_center()
                                    .gap(8)
                                    .children(|ui| {
                                        ui.badge(kind).tone(cpui::Tone::Accent);
                                        ui.text(to).truncate();
                                        ui.spacer();
                                        ui.text(when).text_sm().muted();
                                    });
                                ui.text(subject).font_medium().truncate();
                                ui.text(preview).text_sm().muted().line_clamp(1);
                            });
                            if ui
                                .button("删除")
                                .ghost()
                                .small()
                                .icon(IconName::Trash)
                                .icon_only()
                                .tooltip("删除草稿")
                                .clicked()
                            {
                                delete_draft = Some(id.clone());
                            }
                        });
                    if response.clicked() {
                        open_draft = Some(id);
                    }
                    if response.hovered() {
                        ui.set_cursor(cpui::CursorIcon::Pointer);
                    }
                });
            } else {
                ui.list(rows.len()).row_height(76).fill().show(|ui, index| {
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
                            ui.column().gap(2).items_center().children(|ui| {
                                let mut checked = checked_ids.contains(&id);
                                let before = checked;
                                ui.checkbox(&mut checked, "");
                                if checked != before {
                                    toggles.push((id.clone(), checked));
                                }
                                let label = if starred { "★" } else { "☆" };
                                if ui
                                    .button(label)
                                    .small()
                                    .ghost()
                                    .icon_only()
                                    .tooltip(if starred { "取消星标" } else { "加星标" })
                                    .clicked()
                                {
                                    star = Some((id.clone(), !starred));
                                }
                            });
                            ui.column().w_fill().gap(2).children(|ui| {
                                ui.row()
                                    .w_fill()
                                    .items_center()
                                    .gap(8)
                                    .children(|ui| {
                                        ui.text(sender)
                                            .when(unread, |text| text.font_semibold())
                                            .truncate();
                                        ui.spacer();
                                        ui.text(when).text_sm().muted();
                                    });
                                ui.text(subject)
                                    .when(unread, |text| text.font_semibold())
                                    .truncate();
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

                if can_load_more {
                    ui.row().w_fill().px(8).py(4).children(|ui| {
                        if ui
                            .button("加载更早的邮件")
                            .outline()
                            .small()
                            .w_fill()
                            .clicked()
                        {
                            load_more = true;
                        }
                    });
                }
            }

            if checked_count > 0 {
                ui.separator();
                ui.row()
                    .w_fill()
                    .p(6)
                    .gap(6)
                    .items_center()
                    .children(|ui| {
                        ui.text(format!("已选 {checked_count} 封")).text_sm();
                        if ui.button("标为已读").small().outline().clicked() {
                            batch = Some(Batch::Read);
                        }
                        if ui.button("归档").small().outline().clicked() {
                            batch = Some(Batch::Archive);
                        }
                        if ui.button("删除").small().danger().clicked() {
                            batch = Some(Batch::Delete);
                        }
                        ui.spacer();
                        if ui.button("取消选择").small().ghost().clicked() {
                            batch = Some(Batch::Clear);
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
                    if can_undo_send && ui.button("撤销发送").small().outline().clicked() {
                        undo_send = true;
                    }
                    if can_undo_move && ui.button("撤销移动").small().outline().clicked() {
                        undo_move = true;
                    }
                    if can_undo_delete && ui.button("撤销删除").small().outline().clicked() {
                        undo_delete = true;
                    }
                });
        });

    app.rows = rows;
    app.drafts = drafts;
    app.selection = checked_ids;

    if apply_search {
        app.apply_search();
    }
    if refresh {
        app.refresh_sync();
    }
    if ask_empty_trash {
        app.empty_trash_confirm = true;
    }
    if start_compose {
        app.start_compose();
    }
    for (id, checked) in toggles {
        if checked {
            app.selection.insert(id);
        } else {
            app.selection.remove(&id);
        }
    }
    match batch {
        Some(Batch::Read) => app.mark_selection_read(true),
        Some(Batch::Archive) => app.archive_selection(),
        Some(Batch::Delete) => app.delete_selection(),
        Some(Batch::Clear) => app.clear_selection(),
        None => {}
    }
    if undo_send {
        app.undo_last_send();
    }
    if undo_move {
        app.undo_last_move();
    }
    if undo_delete {
        app.undo_last_delete();
    }
    if let Some((id, wanted)) = star {
        app.toggle_star(&id, wanted);
    }
    if let Some(id) = delete_draft {
        app.delete_draft(&id);
    }
    if let Some(id) = open_draft {
        app.open_draft(&id);
    }
    if let Some(id) = open {
        app.open_email(id);
    }
    if load_more {
        app.load_more();
    }
}

enum Batch {
    Read,
    Archive,
    Delete,
    Clear,
}

fn draft_kind_label(kind: &mailx_core::DraftKind) -> &'static str {
    match kind {
        mailx_core::DraftKind::New => "新邮件",
        mailx_core::DraftKind::Reply => "回复",
        mailx_core::DraftKind::ReplyAll => "回复全部",
        mailx_core::DraftKind::Forward => "转发",
    }
}
