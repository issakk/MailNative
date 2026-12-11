//! Application state and the actions the interface triggers.

use std::time::{Duration, Instant};

use cpui::{App as CpuiApp, Ui};
use mailx_core::{
    Account, AccountConfigInput, AccountSyncState, ArchiveScope, AuthenticationInput, BodyState,
    Caller, ConnectionConfig, CreateAccountRequest, CreateDraftFromRequest, CreateDraftRequest,
    DraftKind, EmailDetail, EmailListQuery, EmailSummary, Folder, FolderRole, MailxCore, MessageFlag,
    PasswordAuthenticationInput, PreviewState, QueueSendRequest, RouteInput, SecretUpdate, TlsMode,
    UpdateDraftRequest,
};

use crate::host::Host;
use crate::model::{AddAccountForm, ComposeForm, Nav, Status, View};
use crate::util;

/// How many messages one list load asks the engine for.
const PAGE: u32 = 200;

/// How many row excerpts one refresh asks for.
const PREVIEW_BATCH: usize = 60;

/// Fast enough to feel live, slow enough that an event storm from the sync
/// workers does not turn into one SQLite query per frame.
const REFRESH_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct App {
    pub host: Option<Host>,
    /// Set when the profile could not be opened at all.
    pub fatal: Option<String>,

    pub accounts: Vec<Account>,
    pub folders: Vec<Folder>,
    pub rows: Vec<EmailSummary>,
    pub sync_states: Vec<AccountSyncState>,

    pub nav: Nav,
    pub account_filter: Option<String>,
    pub search: String,
    pub search_applied: String,

    pub detail: Option<EmailDetail>,
    pub detail_id: Option<String>,

    pub status: Option<Status>,
    /// A deletion the user can still take back.
    pub undo_delete: Option<String>,
    pub last_refresh: Option<Instant>,

    pub add: Option<AddAccountForm>,
    pub compose: Option<ComposeForm>,
    /// The next frame should open a dialog whose state has just been created.
    pub open_add: bool,
    pub open_compose: bool,
}

impl App {
    pub fn boot() -> App {
        let mut app = App::default();
        match Host::open(&util::data_dir()) {
            Ok(host) => {
                app.host = Some(host);
                app.reload_all();
            }
            Err(error) => app.fatal = Some(error),
        }
        app
    }

    /// The engine handle; cheap to clone (it shares one store and its workers).
    pub fn core(&self) -> Option<MailxCore> {
        self.host.as_ref().map(|host| host.core.clone())
    }

    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status = Some(Status {
            text: text.into(),
            error: false,
        });
    }

    pub fn set_error(&mut self, error: impl std::fmt::Display) {
        self.status = Some(Status {
            text: error.to_string(),
            error: true,
        });
    }

    // ---------------------------------------------------------------- loading

    /// Reloads everything the window shows.
    pub fn reload_all(&mut self) {
        self.reload_accounts();
        self.reload_folders();
        self.reload_rows();
        self.reload_sync_states();
    }

    pub fn reload_accounts(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        match core.accounts_list() {
            Ok(accounts) => {
                if let Some(filter) = self.account_filter.clone()
                    && !accounts.iter().any(|account| account.id == filter)
                {
                    self.account_filter = None;
                }
                self.accounts = accounts;
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn reload_folders(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        let mut folders = Vec::new();
        for account in &self.accounts {
            if let Some(filter) = &self.account_filter
                && filter != &account.id
            {
                continue;
            }
            if let Ok(mut list) = core.mail_folders(&account.id) {
                folders.append(&mut list);
            }
        }
        self.folders = folders;
    }

    pub fn reload_sync_states(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        self.sync_states = core.sync_states();
    }

    pub fn reload_rows(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        let query = self.query();
        match core.list_emails(&query) {
            Ok(page) => {
                self.rows = page.items;
            }
            Err(error) => {
                self.rows.clear();
                self.set_error(error);
            }
        }
        if let Some(id) = self.detail_id.clone()
            && !self.rows.iter().any(|row| row.id == id)
        {
            self.detail = None;
            self.detail_id = None;
        }
        // Ask for the one-line excerpts of rows that do not have one yet.
        let awaiting: Vec<String> = self
            .rows
            .iter()
            .filter(|row| row.preview_state == PreviewState::Missing)
            .take(PREVIEW_BATCH)
            .map(|row| row.id.clone())
            .collect();
        if !awaiting.is_empty() {
            core.request_previews(awaiting);
        }
    }

    /// The list query the current navigation and search box ask for.
    pub fn query(&self) -> EmailListQuery {
        let mut query = EmailListQuery {
            account_ids: self.account_filter.clone().map(|id| vec![id]),
            limit: Some(PAGE),
            ..EmailListQuery::default()
        };
        let text = self.search_applied.trim();
        if !text.is_empty() {
            // A search looks in every folder of the selected accounts,
            // archived mail included.
            query.text = Some(text.to_string());
            return query;
        }
        match &self.nav {
            Nav::Folder(folder_id) => query.folder_id = Some(folder_id.clone()),
            Nav::View(view) => match view {
                View::Inbox => {
                    query.folder_role = Some(FolderRole::Inbox);
                    query.archive = Some(ArchiveScope::Exclude);
                }
                View::Archive => {
                    query.folder_role = Some(FolderRole::Inbox);
                    query.archive = Some(ArchiveScope::Only);
                }
                View::Starred => {
                    query.starred = Some(true);
                    query.exclude_folder_roles = vec![FolderRole::Junk, FolderRole::Trash];
                }
                View::Sent => query.folder_role = Some(FolderRole::Sent),
                View::Junk => query.folder_role = Some(FolderRole::Junk),
                View::Trash => query.folder_role = Some(FolderRole::Trash),
            },
        }
        query
    }

    /// Switches the list and reloads it.
    pub fn go(&mut self, nav: Nav) {
        if self.nav == nav {
            return;
        }
        self.nav = nav;
        self.search_applied.clear();
        self.detail = None;
        self.detail_id = None;
        self.reload_rows();
    }

    /// Applied by the search box (Enter or the search button).
    pub fn apply_search(&mut self) {
        self.search_applied = self.search.trim().to_string();
        self.reload_rows();
    }

    pub fn reload_when_dirty(&mut self, ui: &mut Ui<'_>) {
        let Some(host) = self.host.as_ref() else {
            return;
        };
        host.events.attach(ui.waker());
        if !host.events.take() {
            return;
        }
        let now = Instant::now();
        if let Some(last) = self.last_refresh
            && now.duration_since(last) < REFRESH_INTERVAL
        {
            ui.request_repaint_after(REFRESH_INTERVAL);
            return;
        }
        self.last_refresh = Some(now);
        self.reload_folders();
        self.reload_rows();
        self.reload_sync_states();
        self.refresh_detail();
    }

    /// Re-reads the open message, for example once its body has arrived.
    fn refresh_detail(&mut self) {
        let Some(id) = self.detail_id.clone() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        if let Ok(detail) = core.get_email(&id) {
            self.detail = Some(detail);
        }
    }

    // ---------------------------------------------------------------- reading

    pub fn open_email(&mut self, email_id: String) {
        let Some(core) = self.core() else {
            return;
        };
        match core.get_email(&email_id) {
            Ok(detail) => {
                let state = detail.summary.body_state;
                self.detail_id = Some(email_id.clone());
                self.detail = Some(detail);
                self.mark_read(&email_id);
                if state != BodyState::Ready {
                    self.request_body(email_id);
                }
            }
            Err(error) => self.set_error(error),
        }
    }

    /// Downloads the body in the background; the engine stamps it into the
    /// store and the next refresh re-reads the message.
    fn request_body(&self, email_id: String) {
        let (Some(core), Some(host)) = (self.core(), self.host.as_ref()) else {
            return;
        };
        let handle = host.handle.clone();
        let events = host.events.clone();
        handle.spawn(async move {
            let _ = core.body_document(email_id).await;
            events.kick();
        });
    }

    fn mark_read(&mut self, email_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        if core
            .set_message_flag(email_id, MessageFlag::Read, true)
            .is_ok()
        {
            if let Some(row) = self.rows.iter_mut().find(|row| row.id == email_id) {
                row.is_read = true;
            }
            if let Some(detail) = self.detail.as_mut()
                && detail.summary.id == email_id
            {
                detail.summary.is_read = true;
            }
        }
    }

    pub fn toggle_star(&mut self, email_id: &str, starred: bool) {
        let Some(core) = self.core() else {
            return;
        };
        match core.set_message_flag(email_id, MessageFlag::Starred, starred) {
            Ok(_) => {
                if let Some(row) = self.rows.iter_mut().find(|row| row.id == email_id) {
                    row.is_starred = starred;
                }
                if let Some(detail) = self.detail.as_mut()
                    && detail.summary.id == email_id
                {
                    detail.summary.is_starred = starred;
                }
                if self.nav == Nav::View(View::Starred) && !starred {
                    self.reload_rows();
                }
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn toggle_read(&mut self, email_id: &str, unread: bool) {
        let Some(core) = self.core() else {
            return;
        };
        match core.set_message_flag(email_id, MessageFlag::Read, !unread) {
            Ok(_) => {
                if let Some(row) = self.rows.iter_mut().find(|row| row.id == email_id) {
                    row.is_read = !unread;
                }
                if let Some(detail) = self.detail.as_mut()
                    && detail.summary.id == email_id
                {
                    detail.summary.is_read = !unread;
                }
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn archive(&mut self, email_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.mail_archive(&[email_id.to_string()]) {
            Ok(()) => {
                self.set_status("已归档");
                self.after_row_change(email_id);
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn unarchive(&mut self, email_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.unarchive_emails(&[email_id.to_string()]) {
            Ok(()) => {
                self.set_status("已取消归档");
                self.after_row_change(email_id);
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn delete(&mut self, email_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.delete_emails(&[email_id.to_string()], false) {
            Ok(deletion) => {
                self.undo_delete = Some(deletion.batch_id);
                self.set_status("已删除，可以撤销");
                self.after_row_change(email_id);
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn undo_last_delete(&mut self) {
        let Some(batch_id) = self.undo_delete.take() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        match core.undo_delete(&batch_id) {
            Ok(()) => {
                self.set_status("已撤销删除");
                self.reload_rows();
            }
            Err(error) => self.set_error(error),
        }
    }

    fn after_row_change(&mut self, email_id: &str) {
        if self.detail_id.as_deref() == Some(email_id) {
            self.detail = None;
            self.detail_id = None;
        }
        self.reload_folders();
        self.reload_rows();
    }

    pub fn refresh_sync(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        let ids: Vec<String> = match &self.account_filter {
            Some(id) => vec![id.clone()],
            None => self.accounts.iter().map(|a| a.id.clone()).collect(),
        };
        let mut failures = 0;
        for id in &ids {
            if core.accounts_refresh_sync(id).is_err() {
                failures += 1;
            }
        }
        if failures == 0 && !ids.is_empty() {
            self.set_status("正在同步…");
        } else if failures > 0 {
            self.set_error("部分账号无法开始同步");
        }
    }

    // --------------------------------------------------------------- compose

    pub fn default_account(&self) -> String {
        self.account_filter
            .clone()
            .or_else(|| self.accounts.first().map(|account| account.id.clone()))
            .unwrap_or_default()
    }

    pub fn start_compose(&mut self) {
        if self.accounts.is_empty() {
            self.set_error("请先添加一个邮箱账号");
            return;
        }
        self.compose = Some(ComposeForm {
            account_id: self.default_account(),
            ..ComposeForm::default()
        });
        self.open_compose = true;
    }

    /// Replies to the open message: the engine builds the quoted draft, and
    /// the composer only edits it.
    pub fn start_reply(&mut self) {
        let (Some(core), Some(detail)) = (self.core(), self.detail.clone()) else {
            return;
        };
        let request = CreateDraftFromRequest {
            email_id: detail.summary.id.clone(),
            kind: DraftKind::Reply,
            client_mutation_id: util::new_id(),
            sender_address: None,
            signature: None,
            template: None,
        };
        match core.create_draft_from(request) {
            Ok(draft) => {
                self.compose = Some(ComposeForm {
                    draft_id: Some(draft.id),
                    revision: draft.revision,
                    account_id: draft.account_id,
                    to: join_addresses(&draft.to),
                    cc: join_addresses(&draft.cc),
                    subject: draft.subject,
                    body: draft.body_text,
                    original_html: Some(draft.body_html),
                    body_dirty: false,
                    error: None,
                });
                self.open_compose = true;
            }
            Err(error) => self.set_error(error),
        }
    }

    /// Saves the composer's content and queues it for sending.
    pub fn send_compose(&mut self) {
        let Some(form) = self.compose.clone() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let to = util::parse_addresses(&form.to);
        if to.is_empty() {
            self.set_compose_error("请填写收件人地址");
            return;
        }
        let html = match (&form.original_html, form.body_dirty) {
            (Some(html), false) => html.clone(),
            _ => util::text_to_html(&form.body),
        };
        let cc = util::parse_addresses(&form.cc);
        let account_id = if form.account_id.is_empty() {
            None
        } else {
            Some(form.account_id.clone())
        };
        let saved = match &form.draft_id {
            Some(id) => core
                .draft_update(UpdateDraftRequest {
                    id: id.clone(),
                    expected_revision: form.revision,
                    account_id,
                    sender_address: None,
                    to,
                    cc,
                    bcc: Vec::new(),
                    subject: form.subject.clone(),
                    body_html: html,
                })
                .map(|draft| (draft.id, draft.revision)),
            None => core
                .draft_create(
                    CreateDraftRequest {
                        account_id,
                        sender_address: None,
                        to,
                        cc,
                        bcc: Vec::new(),
                        subject: form.subject.clone(),
                        body_html: html,
                        client_mutation_id: util::new_id(),
                        signature: None,
                        template: None,
                    },
                    &form.account_id,
                )
                .map(|draft| (draft.id, draft.revision)),
        };
        let (draft_id, revision) = match saved {
            Ok(saved) => saved,
            Err(error) => {
                self.set_compose_error(error.message);
                return;
            }
        };
        let queued = core.queue_send(
            Caller::Composer,
            QueueSendRequest {
                draft_id,
                expected_revision: revision,
                client_mutation_id: util::new_id(),
                scheduled_at: None,
            },
            0,
        );
        match queued {
            Ok(_) => {
                self.compose = None;
                self.set_status("已加入发送队列");
                self.reload_rows();
            }
            Err(error) => self.set_compose_error(error.message),
        }
    }

    fn set_compose_error(&mut self, message: impl Into<String>) {
        if let Some(form) = self.compose.as_mut() {
            form.error = Some(message.into());
        }
    }

    // ---------------------------------------------------------- add account

    /// Writes the form's account and starts syncing it.
    pub fn create_account(&mut self) {
        let Some(form) = self.add.clone() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let email = form.email.trim().to_string();
        if !email.contains('@') {
            self.set_add_error("请填写完整的邮箱地址");
            return;
        }
        if form.password.is_empty() {
            self.set_add_error("请填写密码或授权码");
            return;
        }
        let Ok(imap_port) = form.imap_port.trim().parse::<u16>() else {
            self.set_add_error("收件服务器端口无效");
            return;
        };
        let Ok(smtp_port) = form.smtp_port.trim().parse::<u16>() else {
            self.set_add_error("发件服务器端口无效");
            return;
        };
        if form.imap_host.trim().is_empty() || form.smtp_host.trim().is_empty() {
            self.set_add_error("请填写收件和发件服务器地址");
            return;
        }
        let tls_imap = tls_for(imap_port, form.starttls);
        let tls_smtp = tls_for(smtp_port, form.starttls);
        let display_name = if form.display_name.trim().is_empty() {
            email.clone()
        } else {
            form.display_name.trim().to_string()
        };
        let sender_name = {
            let name = form.sender_name.trim();
            if name.is_empty() {
                None
            } else {
                Some(name.to_string())
            }
        };
        let request = CreateAccountRequest {
            request_id: util::new_id(),
            config: AccountConfigInput {
                display_name,
                color: None,
                sender_name,
                use_provider_icon: true,
                sync_window: None,
                email_address: email.clone(),
                provider_id: None,
                connection: mailx_core::MailConnection::ImapSmtp {
                    imap: ConnectionConfig {
                        host: form.imap_host.trim().to_string(),
                        port: imap_port,
                        tls: tls_imap,
                        username: email.clone(),
                        trusted_certificate: None,
                    },
                    smtp: ConnectionConfig {
                        host: form.smtp_host.trim().to_string(),
                        port: smtp_port,
                        tls: tls_smtp,
                        username: email,
                        trusted_certificate: None,
                    },
                },
                authentication: AuthenticationInput::Password {
                    credentials: PasswordAuthenticationInput::Shared {
                        password: SecretUpdate::Replace {
                            value: mailx_core::secrets::SecretValue::new(form.password.clone()),
                        },
                    },
                },
                route: RouteInput::Direct,
            },
        };
        match core.create_account(request) {
            Ok(account) => {
                self.add = None;
                self.set_status(format!("已添加 {}", account.email_address));
                self.reload_all();
            }
            Err(error) => self.set_add_error(error.message),
        }
    }

    fn set_add_error(&mut self, message: impl Into<String>) {
        if let Some(form) = self.add.as_mut() {
            form.error = Some(message.into());
        }
    }

    // ---------------------------------------------------------------- counts

    /// Unread messages the sidebar badge shows for a view.
    pub fn unread_for(&self, view: View) -> u32 {
        let role = match view {
            View::Inbox | View::Starred | View::Archive => FolderRole::Inbox,
            View::Sent => FolderRole::Sent,
            View::Junk => FolderRole::Junk,
            View::Trash => FolderRole::Trash,
        };
        self.folders
            .iter()
            .filter(|folder| folder.role == role)
            .map(|folder| folder.unread_count)
            .sum()
    }

    /// `Some(true)` when the draft view has nothing in it.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn synced_label(&self) -> Option<String> {
        let state = self
            .sync_states
            .iter()
            .find(|state| Some(&state.account_id) == self.account_filter.as_ref())
            .or_else(|| self.sync_states.first())?;
        state
            .last_synced_at
            .as_deref()
            .map(util::format_when)
            .filter(|text| !text.is_empty())
    }
}

impl CpuiApp for App {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(error) = self.fatal.clone() {
            crate::ui::fatal(ui, &error);
            return;
        }
        self.reload_when_dirty(ui);
        crate::ui::render(self, ui);
    }
}

fn join_addresses(addresses: &[mailx_core::MailAddress]) -> String {
    addresses
        .iter()
        .map(util::address_label)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The encryption a port implies: 993, 995 and 465 are TLS from the first
/// byte, anything else uses STARTTLS when the user asked for it.
fn tls_for(port: u16, starttls: bool) -> TlsMode {
    match port {
        465 | 993 | 995 => TlsMode::Implicit,
        _ if starttls => TlsMode::StartTls,
        _ => TlsMode::Implicit,
    }
}
