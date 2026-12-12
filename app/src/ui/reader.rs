//! The reading pane: headers, the plain-text projection of the body, the
//! attachments and the actions that apply to the open message.

use std::path::PathBuf;

use cpui::{FileDialog, IconName, Ui};
use mailx_core::{BodyState, EmailDetail};

use crate::app::App;
use crate::util;

enum Action {
    Reply,
    ReplyAll,
    Forward,
    Star(bool),
    Read(bool),
    Archive,
    Unarchive,
    Delete,
}

pub fn render(app: &mut App, ui: &mut Ui<'_>) {
    let t = ui.theme();
    let Some(detail) = app.detail.clone() else {
        ui.column()
            .w_fill()
            .h_fill()
            .justify_center()
            .items_center()
            .gap(8)
            .children(|ui| {
                ui.icon(IconName::Mail).size(30).text_color(t.muted_foreground);
                ui.text("选择一封邮件").muted();
                ui.text("左侧列表里的邮件会在这里打开。").text_sm().muted();
            });
        return;
    };

    let mut action: Option<Action> = None;
    let mut save: Option<(String, PathBuf)> = None;
    let mut move_to: Option<String> = None;
    let mut open_url: Option<String> = None;
    let mut open_thread: Option<String> = None;
    let thread = app.thread.clone();
    let summary = &detail.summary;
    let email_id = summary.id.clone();
    let starred = summary.is_starred;
    let unread = !summary.is_read;
    let archived = summary.archived;
    let subject = if summary.subject.trim().is_empty() {
        "(无主题)".to_string()
    } else {
        summary.subject.clone()
    };
    let from = util::address_label(&summary.from);
    let when = util::format_when(&summary.received_at);
    let to = join(&detail.to);
    let cc = join(&detail.cc);
    let paragraphs = body_paragraphs(&detail);
    let body_state = summary.body_state;
    let attachments: Vec<(String, String, String)> = detail
        .attachments
        .iter()
        .map(|part| {
            (
                part.id.clone(),
                part.filename.clone(),
                util::format_size(part.size),
            )
        })
        .collect();
    let blocked_images = detail
        .body
        .as_ref()
        .map(|body| body.remote_images_blocked)
        .unwrap_or(0);
    let truncated = detail.body.as_ref().map(|body| body.truncated).unwrap_or(false);
    let move_targets: Vec<(String, String)> = app
        .folders
        .iter()
        .filter(|folder| {
            folder.account_id == summary.account_id
                && folder.selectable
                && folder.id != summary.folder_id
        })
        .map(|folder| (folder.id.clone(), folder.name.clone()))
        .collect();

    ui.column()
        .w_fill()
        .h_fill()
        .bg(t.background)
        .children(|ui| {
            ui.row()
                .w_fill()
                .p(8)
                .gap(4)
                .items_center()
                .children(|ui| {
                    if ui
                        .button("回复")
                        .outline()
                        .small()
                        .icon(IconName::ArrowLeft)
                        .clicked()
                    {
                        action = Some(Action::Reply);
                    }
                    if ui.button("回复全部").outline().small().clicked() {
                        action = Some(Action::ReplyAll);
                    }
                    if ui.button("转发").outline().small().clicked() {
                        action = Some(Action::Forward);
                    }
                    ui.vertical_separator();
                    let star_label = if starred { "取消加星" } else { "加星" };
                    if ui.button(star_label).ghost().small().clicked() {
                        action = Some(Action::Star(!starred));
                    }
                    let read_label = if unread { "标为已读" } else { "标为未读" };
                    if ui.button(read_label).ghost().small().clicked() {
                        action = Some(Action::Read(unread));
                    }
                    if archived {
                        if ui.button("移回收件箱").ghost().small().clicked() {
                            action = Some(Action::Unarchive);
                        }
                    } else if ui.button("归档").ghost().small().clicked() {
                        action = Some(Action::Archive);
                    }
                    let trigger = ui
                        .button("移动")
                        .ghost()
                        .small()
                        .icon(IconName::Folder)
                        .response();
                    ui.dropdown_menu(&trigger).children(|ui| {
                        if move_targets.is_empty() {
                            ui.menu_item("没有其他文件夹");
                        }
                        for (folder_id, name) in &move_targets {
                            if ui.menu_item(name.clone()).clicked() {
                                move_to = Some(folder_id.clone());
                            }
                        }
                    });
                    if ui
                        .button("删除")
                        .ghost()
                        .small()
                        .icon(IconName::Trash)
                        .clicked()
                    {
                        action = Some(Action::Delete);
                    }
                    ui.spacer();
                    ui.text(when).text_sm().muted();
                });
            ui.separator();

            ui.scroll().w_fill().h_fill().p(20).gap(8).children(|ui| {
                if thread.len() > 1 {
                    ui.column().w_fill().gap(2).children(|ui| {
                        ui.text(format!("同一会话共 {} 封邮件", thread.len()))
                            .text_sm()
                            .muted();
                        for item in &thread {
                            if item.id == email_id {
                                continue;
                            }
                            let who = util::sender_label(&item.from);
                            let sent = util::format_when(&item.received_at);
                            let (_, row) = ui
                                .row()
                                .w_fill()
                                .items_center()
                                .gap(8)
                                .px(8)
                                .py(6)
                                .bg(t.muted)
                                .rounded(t.radius)
                                .children_with_response(|ui| {
                                    ui.text(who).text_sm().truncate();
                                    ui.spacer();
                                    ui.text(sent).text_sm().muted();
                                });
                            if row.clicked() {
                                open_thread = Some(item.id.clone());
                            }
                            if row.hovered() {
                                ui.set_cursor(cpui::CursorIcon::Pointer);
                            }
                        }
                    });
                    ui.separator();
                }
                ui.text(subject).text_size(20.0).font_semibold();
                ui.column().gap(2).children(|ui| {
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.avatar(util::sender_label(&summary.from));
                        ui.column().gap(0).children(|ui| {
                            ui.text(from).font_medium();
                            ui.text(format!("收件人：{to}")).text_sm().muted();
                        });
                    });
                    if !cc.is_empty() {
                        ui.text(format!("抄送：{cc}")).text_sm().muted();
                    }
                });
                if let Some(received_as) = &detail.received_as {
                    ui.text(format!("发给：{received_as}")).text_sm().muted();
                }
                ui.separator();

                if paragraphs.is_empty() {
                    let hint = match body_state {
                        BodyState::Ready => "这封邮件没有可显示的正文。",
                        BodyState::Missing => "正在下载正文…",
                        BodyState::Fetching => "正在下载正文…",
                        BodyState::Failed => "正文下载失败，可以稍后重试刷新。",
                    };
                    ui.text(hint).muted();
                } else {
                    for (is_quote, paragraph) in &paragraphs {
                        let runs = ui.rich_text(|runs| {
                            for (is_link, piece) in split_links(paragraph) {
                                if is_link {
                                    runs.link(piece.clone(), piece);
                                } else {
                                    runs.text(piece);
                                }
                            }
                        });
                        let runs = if *is_quote { runs.text_sm().muted() } else { runs };
                        if let Some(url) = runs.selectable().clicked_key() {
                            open_url = Some(url);
                        }
                    }
                }

                if truncated {
                    ui.text("正文过长，这里只显示开头一部分。")
                        .text_sm()
                        .muted();
                }
                if blocked_images > 0 {
                    ui.text(format!("已阻止 {blocked_images} 张远程图片。"))
                        .text_sm()
                        .muted();
                }

                if !attachments.is_empty() {
                    ui.separator();
                    ui.text(format!("附件（{}）", attachments.len()))
                        .text_sm()
                        .font_medium();
                    for (attachment_id, name, size) in &attachments {
                        let key = format!("save-attachment:{attachment_id}");
                        ui.row().w_fill().gap(6).items_center().children(|ui| {
                            ui.icon(IconName::Paperclip)
                                .size(12)
                                .text_color(t.muted_foreground);
                            ui.text(name.clone()).text_sm();
                            ui.text(size.clone()).text_sm().muted();
                            ui.spacer();
                            if ui.button("保存").small().outline().clicked() {
                                ui.show_file_dialog(
                                    key.clone(),
                                    FileDialog::save_file().file_name(name.clone()),
                                );
                            }
                        });
                        // The system dialog reports the chosen path in the
                        // frame it closes, so it is polled every frame.
                        let chosen: Option<PathBuf> = ui
                            .file_dialog_result(&key)
                            .and_then(|paths| paths.first().cloned());
                        if let Some(path) = chosen {
                            save = Some((attachment_id.clone(), path));
                        }
                    }
                }
            });
        });

    let id = summary.id.clone();
    match action {
        Some(Action::Reply) => app.start_reply(mailx_core::DraftKind::Reply),
        Some(Action::ReplyAll) => app.start_reply(mailx_core::DraftKind::ReplyAll),
        Some(Action::Forward) => app.start_reply(mailx_core::DraftKind::Forward),
        Some(Action::Star(wanted)) => app.toggle_star(&id, wanted),
        Some(Action::Read(unread)) => app.toggle_read(&id, unread),
        Some(Action::Archive) => app.archive(&id),
        Some(Action::Unarchive) => app.unarchive(&id),
        Some(Action::Delete) => app.request_delete(id.clone()),
        None => {}
    }
    if let Some((attachment_id, path)) = save {
        app.save_attachment(email_id, attachment_id, path);
    }
    if let Some(folder_id) = move_to {
        app.move_email(&id, &folder_id);
    }
    if let Some(other) = open_thread {
        app.open_email(other);
    }
    if let Some(url) = open_url {
        util::open_external(&url);
    }
}

/// Splits a paragraph into text and addresses, so links can be clicked.
fn split_links(text: &str) -> Vec<(bool, String)> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some((start, end)) = find_url(rest) {
        if start > 0 {
            pieces.push((false, rest[..start].to_string()));
        }
        pieces.push((true, rest[start..end].to_string()));
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        pieces.push((false, rest.to_string()));
    }
    pieces
}

/// The next `http://`, `https://` or `www.` address, without the sentence
/// punctuation that follows it.
fn find_url(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let mut start = None;
    for prefix in ["https://", "http://", "www."] {
        if let Some(index) = lower.find(prefix)
            && start.is_none_or(|current| index < current)
        {
            start = Some(index);
        }
    }
    let start = start?;
    let tail = &text[start..];
    let end = tail
        .find(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"')
        .unwrap_or(tail.len());
    let mut url = &tail[..end];
    loop {
        let Some(last) = url.chars().last() else {
            break;
        };
        if !matches!(
            last,
            '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '。' | '，' | '；' | '）'
        ) {
            break;
        }
        url = &url[..url.len() - last.len_utf8()];
    }
    if url.len() <= 4 {
        return None;
    }
    Some((start, start + url.len()))
}

fn join(addresses: &[mailx_core::MailAddress]) -> String {
    addresses
        .iter()
        .map(util::address_label)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Groups the engine's plain-text projection into paragraphs: a blank line
/// starts a new one, and the hard wraps mail clients insert are joined.
fn body_paragraphs(detail: &EmailDetail) -> Vec<(bool, String)> {
    let Some(body) = detail.body.as_ref() else {
        return Vec::new();
    };
    let Some(text) = body.text.as_deref() else {
        return Vec::new();
    };
    let mut paragraphs = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let mut quoted = false;
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            if !current.is_empty() {
                paragraphs.push((quoted, current.join(" ")));
                current.clear();
            }
            continue;
        }
        // A quoted block starts its own paragraph, so the quote bar stays together.
        let is_quote = line.trim_start().starts_with('>');
        if !current.is_empty() && is_quote != quoted {
            paragraphs.push((quoted, current.join(" ")));
            current.clear();
        }
        quoted = is_quote;
        current.push(line);
    }
    if !current.is_empty() {
        paragraphs.push((quoted, current.join(" ")));
    }
    paragraphs
}
