//! The two dialogs: the account form and the composer.

use std::path::PathBuf;

use cpui::{FileDialog, IconName, Ui};

use crate::app::App;
use crate::model::AccountForm;
use crate::util;

pub const ACCOUNT: &str = "mailnative-account";
pub const FOLDER: &str = "mailnative-folder";
pub const SETTINGS: &str = "mailnative-settings";
pub const SIGNATURE: &str = "mailnative-signature";
pub const COMPOSE: &str = "mailnative-compose";
/// The composer's file picker, polled every frame for its result.
const COMPOSE_FILES: &str = "mailnative-compose-files";

pub fn render_account(app: &mut App, ui: &mut Ui<'_>) {
    let Some(form) = app.add.take() else {
        if ui.is_dialog_open(ACCOUNT) {
            ui.close_dialog(ACCOUNT);
        }
        return;
    };
    // The dialog is opened here rather than by the pane that created the form,
    // so the frame that creates it is also the frame that shows it.
    if app.open_add {
        ui.open_dialog(ACCOUNT);
        app.open_add = false;
    } else if !ui.is_dialog_open(ACCOUNT) {
        app.add = None;
        return;
    }
    let mut form = form;
    let mut save = false;
    let mut cancel = false;
    let mut delete = false;

    let t = ui.theme();
    let title = form.title();
    let is_edit = form.is_edit();
    let shown = ui.dialog(ACCOUNT).title(title).children(|ui| {
        ui.column().w(460).gap(8).children(|ui| {
            ui.text("收件和发件服务器会自动填入常见邮箱的设置，也可以手动修改。")
                .text_sm()
                .muted();
            ui.text("服务商").text_sm().muted();
            let options = AccountForm::preset_labels();
            let mut current = form.preset;
            ui.select(&mut current, &options).w_fill();
            if current != form.preset {
                form.apply_preset(current);
            }

            ui.row().w_fill().gap(8).children(|ui| {
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text("邮箱地址").text_sm().muted();
                    ui.text_input(&mut form.email)
                        .w_fill()
                        .placeholder("you@example.com");
                });
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text("显示名称").text_sm().muted();
                    ui.text_input(&mut form.display_name)
                        .w_fill()
                        .placeholder("可选");
                });
            });

            ui.row().w_fill().gap(8).children(|ui| {
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text("收件服务器").text_sm().muted();
                    ui.text_input(&mut form.imap_host)
                        .w_fill()
                        .placeholder("imap.example.com");
                });
                ui.column().w(96).gap(4).children(|ui| {
                    ui.text("端口").text_sm().muted();
                    ui.text_input(&mut form.imap_port).w_fill();
                });
            });

            ui.row().w_fill().gap(8).children(|ui| {
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text("发件服务器").text_sm().muted();
                    ui.text_input(&mut form.smtp_host)
                        .w_fill()
                        .placeholder("smtp.example.com");
                });
                ui.column().w(96).gap(4).children(|ui| {
                    ui.text("端口").text_sm().muted();
                    ui.text_input(&mut form.smtp_port).w_fill();
                });
            });

            ui.row().w_fill().gap(8).children(|ui| {
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text("密码 / 授权码").text_sm().muted();
                    let hint = if is_edit {
                        "留空表示不修改"
                    } else {
                        "邮箱的密码或授权码"
                    };
                    ui.text_input(&mut form.password)
                        .w_fill()
                        .password()
                        .placeholder(hint);
                });
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text("发件人名称").text_sm().muted();
                    ui.text_input(&mut form.sender_name)
                        .w_fill()
                        .placeholder("可选");
                });
            });

            ui.checkbox(
                &mut form.starttls,
                "使用 STARTTLS（587 等端口；465/993/995 始终直接 TLS，其余不加密）",
            );

            if let Some(error) = form.error.clone() {
                ui.alert(error).danger();
            }

            ui.row().w_fill().gap(8).items_center().children(|ui| {
                if is_edit {
                    if form.confirm_delete {
                        ui.text("只删除本机的账号和缓存，服务器上的邮件不受影响。")
                            .text_sm()
                            .text_color(t.danger);
                        if ui.button("确认删除").danger().small().clicked() {
                            delete = true;
                        }
                        if ui.button("保留").outline().small().clicked() {
                            form.confirm_delete = false;
                        }
                    } else if ui
                        .button("删除账号")
                        .ghost()
                        .small()
                        .icon(IconName::Trash)
                        .clicked()
                    {
                        form.confirm_delete = true;
                    }
                }
                ui.spacer();
                if ui.button("取消").outline().clicked() {
                    cancel = true;
                }
                if ui
                    .button(if is_edit { "保存" } else { "添加账号" })
                    .primary()
                    .icon(if is_edit { IconName::Check } else { IconName::Plus })
                    .clicked()
                {
                    save = true;
                }
            });
        });
    });

    if shown.is_none() || cancel {
        app.add = None;
        ui.close_dialog(ACCOUNT);
        return;
    }
    app.add = Some(form);
    if delete {
        app.delete_account();
        if app.add.is_none() {
            ui.close_dialog(ACCOUNT);
        }
    } else if save {
        app.save_account();
        if app.add.is_none() {
            ui.close_dialog(ACCOUNT);
        }
    }
}

/// Replaces the address being typed with the chosen one.
fn apply_suggestion(field: &str, address: &str, name: Option<&str>) -> String {
    let label = match name.map(str::trim) {
        Some(name) if !name.is_empty() => format!("{name} <{address}>"),
        _ => address.to_string(),
    };
    match field.rfind([',', ';', '，', '；']) {
        Some(index) => {
            // The separator may be a multi-byte character: keep all of it.
            let width = field[index..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
            format!("{} {label}, ", &field[..index + width])
        }
        None => format!("{label}, "),
    }
}

pub fn render_compose(app: &mut App, ui: &mut Ui<'_>) {
    let Some(form) = app.compose.take() else {
        if ui.is_dialog_open(COMPOSE) {
            ui.close_dialog(COMPOSE);
        }
        return;
    };
    if app.open_compose {
        ui.open_dialog(COMPOSE);
        app.open_compose = false;
    } else if !ui.is_dialog_open(COMPOSE) {
        // Put it back first: closing the composer saves what it holds.
        app.compose = Some(form);
        app.cancel_compose();
        return;
    }
    let mut form = form;
    let mut send = false;
    let mut cancel = false;
    let mut edited = false;
    let mut attach_paths: Vec<PathBuf> = Vec::new();
    let mut remove: Option<String> = None;

    let t = ui.theme();
    let suggestions = app.suggestions.clone();
    // The composer may send from any account: the draft follows on its next
    // save, which is how the engine moves a draft between accounts.
    let accounts: Vec<(String, String)> = app
        .accounts
        .iter()
        .map(|account| {
            let label = if account.display_name.trim().is_empty() {
                account.email_address.clone()
            } else {
                account.display_name.clone()
            };
            (account.id.clone(), label)
        })
        .collect();
    let account_name = accounts
        .iter()
        .find(|(id, _)| id == &form.account_id)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| form.account_id.clone());
    let before = (
        form.to.clone(),
        form.cc.clone(),
        form.subject.clone(),
        form.body.clone(),
        form.account_id.clone(),
    );
    let attachments = form.attachments.clone();
    let saved_label = if form.dirty {
        "未保存的修改"
    } else if form.save_failed {
        "上次保存失败"
    } else {
        "已保存到草稿"
    };
    let allowance = format!(
        "{} 个附件，共 {} / {}",
        attachments.len(),
        util::format_size(attachments.iter().map(|part| part.size).sum()),
        util::format_size(form.max_total_bytes)
    );

    let shown = ui.dialog(COMPOSE).title("写邮件").children(|ui| {
        ui.column().w(640).gap(6).children(|ui| {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text("发件账号").text_sm().muted();
                if accounts.len() > 1 {
                    ui.select(&mut form.account_id, &accounts).small().w(220);
                } else {
                    ui.text(account_name).text_sm();
                }
                ui.spacer();
                ui.text(saved_label).text_sm().muted();
            });
            ui.text_input(&mut form.to)
                .w_fill()
                .placeholder("收件人，多个地址用逗号分隔");
            if !suggestions.is_empty() {
                let mut picked: Option<usize> = None;
                ui.flow().w_fill().gap(4).children(|ui| {
                    for (index, suggestion) in suggestions.iter().enumerate() {
                        let label = match suggestion.name.as_deref().map(str::trim) {
                            Some(name) if !name.is_empty() => {
                                format!("{name} <{}>", suggestion.address)
                            }
                            _ => suggestion.address.clone(),
                        };
                        if ui.button(label).small().outline().clicked() {
                            picked = Some(index);
                        }
                    }
                });
                if let Some(index) = picked
                    && let Some(suggestion) = suggestions.get(index)
                {
                    form.to = apply_suggestion(
                        &form.to,
                        &suggestion.address,
                        suggestion.name.as_deref(),
                    );
                }
            }
            ui.text_input(&mut form.cc)
                .w_fill()
                .placeholder("抄送（可选）");
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text("定时发送").text_sm().muted();
                ui.text_input(&mut form.schedule)
                    .small()
                    .w(200)
                    .placeholder("留空立即发送，如 2026-01-31 09:30");
                ui.text("按本机时区").text_sm().muted();
            });
            ui.text_input(&mut form.subject)
                .w_fill()
                .placeholder("主题");
            let body_before = form.body.clone();
            ui.textarea(&mut form.body)
                .w_fill()
                .h(240)
                .placeholder("正文");
            if form.body != body_before {
                form.body_dirty = true;
            }

            ui.row().w_fill().items_center().gap(8).children(|ui| {
                if ui
                    .button("添加附件")
                    .outline()
                    .small()
                    .icon(IconName::Paperclip)
                    .clicked()
                {
                    ui.show_file_dialog(COMPOSE_FILES, FileDialog::open_files());
                }
                ui.text(allowance).text_sm().muted();
            });
            if let Some(paths) = ui.file_dialog_result(COMPOSE_FILES) {
                attach_paths.extend_from_slice(paths);
            }
            for part in &attachments {
                if part.inline {
                    continue;
                }
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.icon(IconName::Paperclip)
                        .size(12)
                        .text_color(t.muted_foreground);
                    ui.text(part.file_name.clone()).text_sm();
                    ui.text(util::format_size(part.size)).text_sm().muted();
                    ui.spacer();
                    if ui
                        .button("移除")
                        .ghost()
                        .small()
                        .icon(IconName::Close)
                        .icon_only()
                        .tooltip("移除附件")
                        .clicked()
                    {
                        remove = Some(part.id.clone());
                    }
                });
            }

            if let Some(error) = form.error.clone() {
                ui.alert(error).danger();
            }

            ui.row().w_fill().gap(8).justify_end().children(|ui| {
                if ui.button("关闭").outline().clicked() {
                    cancel = true;
                }
                if ui
                    .button("发送")
                    .primary()
                    .icon(IconName::Send)
                    .clicked()
                {
                    send = true;
                }
            });
        });
    });

    let after = (
        form.to.clone(),
        form.cc.clone(),
        form.subject.clone(),
        form.body.clone(),
        form.account_id.clone(),
    );
    let account_changed = before.4 != after.4;
    if before != after {
        edited = true;
    }

    if shown.is_none() || cancel {
        app.compose = Some(form);
        app.cancel_compose();
        ui.close_dialog(COMPOSE);
        return;
    }
    app.compose = Some(form);
    if account_changed {
        app.refresh_compose_policy();
    }
    if edited {
        app.last_edit = Some(std::time::Instant::now());
        if let Some(form) = app.compose.as_mut() {
            form.dirty = true;
        }
    }
    if let Some(attachment_id) = remove {
        app.remove_attachment(&attachment_id);
    }
    if !attach_paths.is_empty() {
        app.add_attachments(attach_paths);
    }
    if send {
        app.send_compose();
        if app.compose.is_none() {
            ui.close_dialog(COMPOSE);
        }
    }
}

pub fn render_folder(app: &mut App, ui: &mut Ui<'_>) {
    let Some(form) = app.folder_form.take() else {
        if ui.is_dialog_open(FOLDER) {
            ui.close_dialog(FOLDER);
        }
        return;
    };
    if app.open_folder {
        ui.open_dialog(FOLDER);
        app.open_folder = false;
    } else if !ui.is_dialog_open(FOLDER) {
        app.folder_form = None;
        return;
    }
    let mut form = form;
    let mut save = false;
    let mut cancel = false;
    let title = form.title();
    let shown = ui.dialog(FOLDER).title(title).children(|ui| {
        ui.column().w(360).gap(8).children(|ui| {
            ui.text("文件夹名称").text_sm().muted();
            ui.text_input(&mut form.name)
                .w_fill()
                .placeholder("例如：项目归档");
            if let Some(error) = form.error.clone() {
                ui.alert(error).danger();
            }
            ui.row().w_fill().gap(8).justify_end().children(|ui| {
                if ui.button("取消").outline().clicked() {
                    cancel = true;
                }
                if ui.button("保存").primary().clicked() {
                    save = true;
                }
            });
        });
    });
    if shown.is_none() || cancel {
        app.folder_form = None;
        ui.close_dialog(FOLDER);
        return;
    }
    app.folder_form = Some(form);
    if save {
        app.save_folder();
        if app.folder_form.is_none() {
            ui.close_dialog(FOLDER);
        }
    }
}

pub fn render_settings(app: &mut App, ui: &mut Ui<'_>) {
    if app.open_settings {
        ui.open_dialog(SETTINGS);
        app.open_settings = false;
    } else if !ui.is_dialog_open(SETTINGS) {
        return;
    }
    let t = ui.theme();
    let signatures = std::mem::take(&mut app.signatures);
    let mut create = false;
    let mut edit: Option<mailx_core::Signature> = None;
    let mut make_default: Option<Option<String>> = None;
    let mut ask_delete: Option<String> = None;
    let mut delete: Option<String> = None;
    let mut close = false;

    let shown = ui.dialog(SETTINGS).title("设置").children(|ui| {
        ui.column().w(520).gap(8).children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text("签名").font_medium();
                ui.text("写信时会自动带上默认签名").text_sm().muted();
                ui.spacer();
                if ui
                    .button("新建签名")
                    .primary()
                    .small()
                    .icon(IconName::Plus)
                    .clicked()
                {
                    create = true;
                }
            });
            if signatures.is_empty() {
                ui.text("还没有签名。").text_sm().muted();
            }
            for signature in &signatures {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(8)
                    .p(8)
                    .bg(t.muted)
                    .rounded(6)
                    .children(|ui| {
                        ui.column().w_fill().gap(2).children(|ui| {
                            ui.row().gap(6).items_center().children(|ui| {
                                ui.text(signature.name.clone()).font_medium();
                                if signature.is_default {
                                    ui.badge("默认").tone(cpui::Tone::Accent);
                                }
                            });
                            ui.text(signature.body_text.replace('\n', " "))
                                .text_sm()
                                .muted()
                                .line_clamp(1);
                        });
                        if !signature.is_default
                            && ui.button("设为默认").small().outline().clicked()
                        {
                            make_default = Some(Some(signature.id.clone()));
                        }
                        if ui.button("编辑").small().ghost().clicked() {
                            edit = Some(signature.clone());
                        }
                        if app.delete_signature_confirm.as_deref() == Some(signature.id.as_str()) {
                            if ui.button("确认删除").small().danger().clicked() {
                                delete = Some(signature.id.clone());
                            }
                        } else if ui
                            .button("删除")
                            .small()
                            .ghost()
                            .icon(IconName::Trash)
                            .icon_only()
                            .tooltip("删除签名")
                            .clicked()
                        {
                            ask_delete = Some(signature.id.clone());
                        }
                    });
            }
            if !signatures.iter().any(|signature| signature.is_default) {
                ui.text("没有默认签名，新邮件不会带签名。").text_sm().muted();
            } else if ui.button("清除默认签名").small().ghost().clicked() {
                make_default = Some(None);
            }
            ui.row().w_fill().justify_end().children(|ui| {
                if ui.button("关闭").outline().clicked() {
                    close = true;
                }
            });
        });
    });

    app.signatures = signatures;
    if shown.is_none() || close {
        ui.close_dialog(SETTINGS);
        app.delete_signature_confirm = None;
        return;
    }
    if let Some(id) = ask_delete {
        app.delete_signature_confirm = Some(id);
    }
    if let Some(id) = delete {
        app.delete_signature(&id);
    }
    if let Some(choice) = make_default {
        app.make_default_signature(choice);
    }
    if let Some(signature) = edit {
        app.open_signature_editor(Some(&signature));
    }
    if create {
        app.open_signature_editor(None);
    }
}

pub fn render_signature(app: &mut App, ui: &mut Ui<'_>) {
    let Some(form) = app.signature_form.take() else {
        if ui.is_dialog_open(SIGNATURE) {
            ui.close_dialog(SIGNATURE);
        }
        return;
    };
    if app.open_signature {
        ui.open_dialog(SIGNATURE);
        app.open_signature = false;
    } else if !ui.is_dialog_open(SIGNATURE) {
        app.signature_form = None;
        return;
    }
    let mut form = form;
    let mut save = false;
    let mut cancel = false;
    let title = form.title();
    let shown = ui.dialog(SIGNATURE).title(title).children(|ui| {
        ui.column().w(460).gap(8).children(|ui| {
            ui.text("名称").text_sm().muted();
            ui.text_input(&mut form.name)
                .w_fill()
                .placeholder("例如：工作签名");
            ui.text("内容").text_sm().muted();
            ui.textarea(&mut form.body)
                .w_fill()
                .h(160)
                .placeholder("两行以内比较合适");
            if let Some(error) = form.error.clone() {
                ui.alert(error).danger();
            }
            ui.row().w_fill().gap(8).justify_end().children(|ui| {
                if ui.button("取消").outline().clicked() {
                    cancel = true;
                }
                if ui.button("保存").primary().clicked() {
                    save = true;
                }
            });
        });
    });
    if shown.is_none() || cancel {
        app.signature_form = None;
        ui.close_dialog(SIGNATURE);
        return;
    }
    app.signature_form = Some(form);
    if save {
        app.save_signature();
        if app.signature_form.is_none() {
            ui.close_dialog(SIGNATURE);
        }
    }
}
