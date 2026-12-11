//! The two dialogs: adding an account and writing a message.

use cpui::{IconName, Ui};

use crate::app::App;
use crate::model::AddAccountForm;

pub const ADD_ACCOUNT: &str = "mailnative-add-account";
pub const COMPOSE: &str = "mailnative-compose";

pub fn render_add_account(app: &mut App, ui: &mut Ui<'_>) {
    let Some(form) = app.add.clone() else {
        return;
    };
    let mut form = form;
    let mut save = false;
    let mut cancel = false;

    let shown = ui
        .dialog(ADD_ACCOUNT)
        .title("添加邮箱账号")
        .children(|ui| {
            ui.column().w(460).gap(8).children(|ui| {
                ui.text("收件和发件服务器会自动填入常见邮箱的设置，也可以手动修改。")
                    .text_sm()
                    .muted();
                ui.text("服务商").text_sm().muted();
                let options = AddAccountForm::preset_labels();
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
                        ui.text_input(&mut form.password).w_fill().password();
                    });
                    ui.column().w_fill().gap(4).children(|ui| {
                        ui.text("发件人名称").text_sm().muted();
                        ui.text_input(&mut form.sender_name)
                            .w_fill()
                            .placeholder("可选");
                    });
                });

                ui.checkbox(&mut form.starttls, "使用 STARTTLS（常见于 587 端口）");

                if let Some(error) = form.error.clone() {
                    ui.alert(error).danger();
                }

                ui.row().w_fill().gap(8).justify_end().children(|ui| {
                    if ui.button("取消").outline().clicked() {
                        cancel = true;
                    }
                    if ui
                        .button("添加账号")
                        .primary()
                        .icon(IconName::Plus)
                        .clicked()
                    {
                        save = true;
                    }
                });
            });
        });

    if shown.is_none() || cancel {
        app.add = None;
        ui.close_dialog(ADD_ACCOUNT);
        return;
    }
    app.add = Some(form);
    if save {
        app.create_account();
    }
}

pub fn render_compose(app: &mut App, ui: &mut Ui<'_>) {
    let Some(form) = app.compose.clone() else {
        return;
    };
    let mut form = form;
    let mut send = false;
    let mut cancel = false;
    let account_name = app
        .accounts
        .iter()
        .find(|account| account.id == form.account_id)
        .map(|account| {
            if account.display_name.trim().is_empty() {
                account.email_address.clone()
            } else {
                account.display_name.clone()
            }
        })
        .unwrap_or_else(|| form.account_id.clone());

    let shown = ui
        .dialog(COMPOSE)
        .title("写邮件")
        .children(|ui| {
            ui.column().w(620).gap(6).children(|ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.text("发件账号").text_sm().muted();
                    ui.text(account_name).text_sm();
                });
                ui.text_input(&mut form.to)
                    .w_fill()
                    .placeholder("收件人，多个地址用逗号分隔");
                ui.text_input(&mut form.cc)
                    .w_fill()
                    .placeholder("抄送（可选）");
                ui.text_input(&mut form.subject)
                    .w_fill()
                    .placeholder("主题");
                let before = form.body.clone();
                ui.textarea(&mut form.body)
                    .w_fill()
                    .h(240)
                    .placeholder("正文");
                if form.body != before {
                    form.body_dirty = true;
                }
                if let Some(error) = form.error.clone() {
                    ui.alert(error).danger();
                }
                ui.row().w_fill().gap(8).justify_end().children(|ui| {
                    if ui.button("取消").outline().clicked() {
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

    if shown.is_none() || cancel {
        app.compose = None;
        ui.close_dialog(COMPOSE);
        return;
    }
    app.compose = Some(form);
    if send {
        app.send_compose();
    }
}
