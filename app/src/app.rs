//! Application state and the actions the interface triggers.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpui::{App as CpuiApp, Appearance, Key, Shortcut, Ui};
use mailx_core::{
    Account, AccountConfigInput, AccountProfileInput, AccountSyncState, AddAttachmentRequest,
    ArchiveScope, AuthenticationInput, BodyState, Caller, ConnectionConfig, ConnectionInput,
    ContactSuggestion, CreateAccountRequest, CreateDraftFromRequest, CreateDraftRequest, Draft,
    DraftKind, DraftSummary, EmailDetail, EmailListQuery, EmailSummary, Folder, FolderRole,
    LocalFolderSourcePolicy, MailConnection, MailxCore, MessageFlag, PasswordAuthenticationInput,
    PreviewState, QueueSendRequest, RemoveAccountRequest, RemoveAttachmentRequest, RouteInput,
    SaveSignatureRequest, SecretUpdate, SetDefaultSignatureRequest, Signature, SignatureEditorMode,
    TlsMode, UpdateConnectionRequest, UpdateDraftRequest, UpdateProfileRequest,
};

use crate::host::Host;
use crate::model::{
    AccountForm, AccountFormMode, ComposeForm, FolderForm, FolderMode, Nav, Notice, SignatureForm,
    Status, View,
};
use crate::util;

/// How many messages one list load asks the engine for.
const PAGE: u32 = 200;

/// How many row excerpts one refresh asks for.
const PREVIEW_BATCH: usize = 60;

/// Fast enough to feel live, slow enough that an event storm from the sync
/// workers does not turn into one SQLite query per frame.
const REFRESH_INTERVAL: Duration = Duration::from_millis(250);

/// How long the composer waits after the last keystroke before saving.
const AUTOSAVE_DELAY: Duration = Duration::from_millis(1200);

/// How long a queued message can still be taken back before it is sent.
const UNDO_SEND_SECONDS: u32 = 5;

/// How long a status line stays on screen before it clears itself.
const STATUS_TTL: Duration = Duration::from_secs(8);

/// Emptying the trash asks the engine for batches; this bounds the loop.
const MAX_EMPTY_TRASH_BATCHES: usize = 40;

#[derive(Default)]
pub struct App {
    pub host: Option<Host>,
    /// Set when the profile could not be opened at all.
    pub fatal: Option<String>,

    pub accounts: Vec<Account>,
    pub folders: Vec<Folder>,
    pub rows: Vec<EmailSummary>,
    /// Where the next page of the list starts; `None` once it is all shown.
    pub next_cursor: Option<String>,
    pub drafts: Vec<DraftSummary>,
    pub sync_states: Vec<AccountSyncState>,

    pub nav: Nav,
    pub account_filter: Option<String>,
    pub search: String,
    pub search_applied: String,

    pub detail: Option<EmailDetail>,
    pub detail_id: Option<String>,
    /// The open message's body split for display, with what it was built from
    /// so it is only rebuilt when that text changes.
    pub paragraphs: Vec<(bool, String)>,
    paragraphs_email: Option<String>,
    paragraphs_key: (usize, bool),
    /// The other messages of the open conversation, oldest first.
    pub thread: Vec<EmailSummary>,
    /// Messages ticked in the list, by id.
    pub selection: BTreeSet<String>,
    /// Messages waiting for the second press that deletes them for good.
    pub permanent_delete: Vec<String>,

    pub status: Option<Status>,
    /// A deletion the user can still take back, with the moment it was made.
    pub undo_delete: Option<(String, Instant)>,
    /// A move the user can still take back, with the moment it was made.
    pub undo_move: Option<(String, Instant)>,
    /// A queued message that can still be cancelled, with the moment it was queued.
    pub pending_send: Option<(String, Instant)>,
    /// The unread count of the last frame, so new mail can ask for attention.
    pub last_unread: u32,
    /// Address suggestions for the composer's recipient field.
    pub suggestions: Vec<ContactSuggestion>,
    /// The text the current suggestions were asked for.
    pub suggest_for: String,
    /// Emptying the trash asks for a second press.
    pub empty_trash_confirm: bool,
    pub last_refresh: Option<Instant>,
    /// Results of background work, drained at the start of every frame.
    pub notices: Arc<Mutex<Vec<Notice>>>,

    pub add: Option<AccountForm>,
    pub compose: Option<ComposeForm>,
    pub folder_form: Option<FolderForm>,
    /// Saved signatures, newest configuration from the engine.
    pub signatures: Vec<Signature>,
    pub signature_form: Option<SignatureForm>,
    /// One signature in the settings dialog is waiting for the second press.
    pub delete_signature_confirm: Option<String>,
    /// A local folder waiting for the second press that deletes it.
    pub delete_folder: Option<(String, String)>,
    /// Light, dark or the system's appearance.
    pub appearance: Appearance,
    /// The appearance the window is already showing.
    applied_appearance: Option<Appearance>,
    /// When the composer's content last changed.
    pub last_edit: Option<Instant>,
    /// The next frame should open a dialog whose state has just been created.
    pub open_add: bool,
    pub open_compose: bool,
    pub open_folder: bool,
    pub open_settings: bool,
    pub open_signature: bool,
}

impl App {
    pub fn boot() -> App {
        let mut app = App::default();
        app.appearance = util::load_appearance();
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
            at: Instant::now(),
        });
    }

    pub fn set_error(&mut self, error: impl std::fmt::Display) {
        self.status = Some(Status {
            text: error.to_string(),
            error: true,
            at: Instant::now(),
        });
    }

    /// Picks up what background tasks reported since the last frame.
    fn drain_notices(&mut self) {
        let drained: Vec<Notice> = match self.notices.lock() {
            Ok(mut queue) => queue.drain(..).collect(),
            Err(_) => Vec::new(),
        };
        if let Some(last) = drained.into_iter().last() {
            self.status = Some(Status {
                text: last.text,
                error: last.error,
                at: Instant::now(),
            });
        }
    }

    // ---------------------------------------------------------------- loading

    /// Reloads everything the window shows.
    pub fn reload_all(&mut self) {
        self.reload_accounts();
        self.reload_folders();
        self.reload_drafts();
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

    /// Local drafts, newest first. They are not mail: they live in the engine's
    /// own table, so they are listed here even when no folder is synced.
    pub fn reload_drafts(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        match core.draft_list(self.account_filter.as_deref()) {
            Ok(drafts) => self.drafts = drafts,
            Err(_) => self.drafts.clear(),
        }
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
        if self.nav.is_drafts() {
            self.reload_drafts();
            self.rows.clear();
            self.next_cursor = None;
            self.detail = None;
            self.detail_id = None;
            self.thread.clear();
            return;
        }
        let query = self.query();
        match core.list_emails(&query) {
            Ok(page) => {
                self.rows = page.items;
                self.next_cursor = page.next_cursor;
            }
            Err(error) => {
                self.rows.clear();
                self.next_cursor = None;
                self.set_error(error);
            }
        }
        if let Some(id) = self.detail_id.clone()
            && !self.rows.iter().any(|row| row.id == id)
        {
            self.detail = None;
            self.detail_id = None;
            self.thread.clear();
        }
        // A tick on a row that is no longer listed would act on mail the user
        // cannot see; drop it so the batch actions stay honest.
        if !self.selection.is_empty() {
            let visible: BTreeSet<&str> = self.rows.iter().map(|row| row.id.as_str()).collect();
            self.selection.retain(|id| visible.contains(id.as_str()));
        }
        self.request_missing_previews();
    }

    /// Asks for the one-line excerpts of rows that do not have one yet.
    fn request_missing_previews(&self) {
        let Some(core) = self.core() else {
            return;
        };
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

    /// Appends the next page of the list; what is already shown stays put.
    pub fn load_more(&mut self) {
        let Some(cursor) = self.next_cursor.clone() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let mut query = self.query();
        query.cursor = Some(cursor);
        match core.list_emails(&query) {
            Ok(page) => {
                let known: BTreeSet<String> =
                    self.rows.iter().map(|row| row.id.clone()).collect();
                for item in page.items {
                    if !known.contains(&item.id) {
                        self.rows.push(item);
                    }
                }
                // The engine does not hand out the same cursor twice; a missing
                // one means this was the last page.
                self.next_cursor = page.next_cursor;
                self.request_missing_previews();
            }
            Err(error) => {
                // A cursor only fits the query it came from. Dropping it keeps a
                // stale one from failing again on every press.
                self.next_cursor = None;
                self.set_error(error);
            }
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
                View::Drafts => {}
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
        self.selection.clear();
        self.detail = None;
        self.detail_id = None;
        self.thread.clear();
        self.reload_rows();
    }

    /// Applied by the search box (Enter or the search button).
    pub fn apply_search(&mut self) {
        self.search_applied = self.search.trim().to_string();
        self.selection.clear();
        self.reload_rows();
    }

    pub fn reload_when_dirty(&mut self, ui: &mut Ui<'_>) {
        let Some(host) = self.host.as_ref() else {
            return;
        };
        host.events.attach(ui.waker());
        let now = Instant::now();
        if let Some(last) = self.last_refresh
            && now.duration_since(last) < REFRESH_INTERVAL
        {
            // Reloading now would be one query per event; the flag stays set so
            // the frame that falls outside the window still sees what arrived.
            if host.events.pending() {
                ui.request_repaint_after(REFRESH_INTERVAL);
            }
            return;
        }
        if !host.events.take() {
            return;
        }
        self.last_refresh = Some(now);
        self.reload_folders();
        self.reload_drafts();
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

    /// Splits the open message's plain-text body for the reader. The paragraphs
    /// are cached: the reader redraws every frame, the body rarely changes.
    fn refresh_paragraphs(&mut self) {
        let Some(detail) = self.detail.as_ref() else {
            if !self.paragraphs.is_empty() {
                self.paragraphs.clear();
                self.paragraphs_email = None;
            }
            return;
        };
        let text = detail.body.as_ref().and_then(|body| body.text.as_deref());
        let key = (
            text.map(str::len).unwrap_or(0),
            detail.body.as_ref().is_some_and(|body| body.truncated),
        );
        if self.paragraphs_email.as_deref() == Some(detail.summary.id.as_str())
            && self.paragraphs_key == key
        {
            return;
        }
        self.paragraphs = text.map(split_body_paragraphs).unwrap_or_default();
        self.paragraphs_email = Some(detail.summary.id.clone());
        self.paragraphs_key = key;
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
                self.thread = core
                    .mail_conversation(&email_id)
                    .map(|page| page.messages)
                    .unwrap_or_default();
                self.mark_read(&email_id);
                if state != BodyState::Ready {
                    self.request_body(email_id);
                }
                // The reader draws in this same frame, so the paragraphs must
                // belong to the message that was just opened.
                self.refresh_paragraphs();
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

    /// Writes one attachment of the open message to `path`, off the UI thread.
    pub fn save_attachment(&mut self, email_id: String, attachment_id: String, path: PathBuf) {
        let (Some(core), Some(host)) = (self.core(), self.host.as_ref()) else {
            return;
        };
        let handle = host.handle.clone();
        let events = host.events.clone();
        let notices = self.notices.clone();
        handle.spawn(async move {
            let notice = match core.attachment_content(email_id, attachment_id).await {
                Ok(file) => match std::fs::write(&path, &file.bytes) {
                    Ok(()) => Notice {
                        text: format!("已保存到 {}", path.display()),
                        error: false,
                    },
                    Err(error) => Notice {
                        text: format!("无法写入 {}：{error}", path.display()),
                        error: true,
                    },
                },
                Err(error) => Notice {
                    text: error.message,
                    error: true,
                },
            };
            if let Ok(mut queue) = notices.lock() {
                queue.push(notice);
            }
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

    /// Deleting in the trash deletes for good, so it asks first.
    pub fn request_delete(&mut self, email_id: String) {
        if self.nav.is_trash() {
            self.permanent_delete = vec![email_id];
        } else {
            self.delete(&email_id);
        }
    }

    /// Marks every ticked message read or unread.
    pub fn mark_selection_read(&mut self, read: bool) {
        let Some(core) = self.core() else {
            return;
        };
        let ids: Vec<String> = self.selection.iter().cloned().collect();
        let mut failed = 0;
        for id in &ids {
            if core.set_message_flag(id, MessageFlag::Read, read).is_err() {
                failed += 1;
            }
        }
        if failed > 0 {
            self.set_error(format!("{failed} 封邮件没能更新"));
        } else {
            self.set_status(format!("已更新 {} 封邮件", ids.len()));
        }
        self.selection.clear();
        self.reload_folders();
        self.reload_rows();
    }

    /// Archives every ticked message that is in an inbox. The engine refuses a
    /// batch that holds anything else, so the rest is dropped here instead.
    pub fn archive_selection(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        let ids: Vec<String> = self.selection.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        let inbox_folders: BTreeSet<String> = self
            .folders
            .iter()
            .filter(|folder| folder.role == FolderRole::Inbox)
            .map(|folder| folder.id.clone())
            .collect();
        let archivable: Vec<String> = self
            .rows
            .iter()
            .filter(|row| self.selection.contains(&row.id))
            .filter(|row| inbox_folders.contains(&row.folder_id))
            .map(|row| row.id.clone())
            .collect();
        let skipped = ids.len().saturating_sub(archivable.len());
        if archivable.is_empty() {
            self.set_error("只有收件箱里的邮件可以归档");
            return;
        }
        match core.mail_archive(&archivable) {
            Ok(()) => {
                if skipped > 0 {
                    self.set_status(format!(
                        "已归档 {} 封邮件，{skipped} 封不在收件箱，已跳过",
                        archivable.len()
                    ));
                } else {
                    self.set_status(format!("已归档 {} 封邮件", archivable.len()));
                }
                self.selection.clear();
                self.detail = None;
                self.detail_id = None;
                self.thread.clear();
                self.reload_folders();
                self.reload_rows();
            }
            Err(error) => self.set_error(error),
        }
    }

    /// Deletes every ticked message; in the trash that asks for a second press.
    pub fn delete_selection(&mut self) {
        let ids: Vec<String> = self.selection.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        if self.nav.is_trash() {
            self.permanent_delete = ids;
            return;
        }
        let Some(core) = self.core() else {
            return;
        };
        match core.delete_emails(&ids, false) {
            Ok(deletion) => {
                self.undo_delete = Some((deletion.batch_id, Instant::now()));
                self.set_status(format!("已删除 {} 封邮件，可以撤销", ids.len()));
                self.selection.clear();
                self.detail = None;
                self.detail_id = None;
                self.thread.clear();
                self.reload_folders();
                self.reload_rows();
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    pub fn delete(&mut self, email_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.delete_emails(&[email_id.to_string()], false) {
            Ok(deletion) => {
                self.undo_delete = Some((deletion.batch_id, Instant::now()));
                self.set_status("已删除，可以撤销");
                self.after_row_change(email_id);
            }
            Err(error) => self.set_error(error),
        }
    }

    /// The second press of a delete in the trash.
    pub fn confirm_permanent_delete(&mut self) {
        let ids = std::mem::take(&mut self.permanent_delete);
        if ids.is_empty() {
            return;
        }
        let Some(core) = self.core() else {
            return;
        };
        let count = ids.len();
        match core.delete_emails(&ids, true) {
            Ok(_) => {
                self.set_status(format!("已永久删除 {count} 封邮件"));
                self.selection.clear();
                self.detail = None;
                self.detail_id = None;
                self.thread.clear();
                self.reload_folders();
                self.reload_rows();
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn undo_last_delete(&mut self) {
        let Some((batch_id, _)) = self.undo_delete.take() else {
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

    /// Moves a message into another folder of its account.
    pub fn move_email(&mut self, email_id: &str, folder_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.move_emails(&[email_id.to_string()], folder_id, false) {
            Ok(moved) => {
                self.undo_move = if moved.undoable {
                    Some((moved.batch_id, Instant::now()))
                } else {
                    None
                };
                self.set_status("已移动");
                self.after_row_change(email_id);
            }
            Err(error) => self.set_error(error),
        }
    }

    pub fn undo_last_move(&mut self) {
        let Some((batch_id, _)) = self.undo_move.take() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        match core.undo_move(&batch_id) {
            Ok(()) => {
                self.set_status("已撤销移动");
                self.reload_rows();
            }
            Err(error) => self.set_error(error),
        }
    }

    /// Deletes everything in the trash for good. The caller confirms first.
    pub fn empty_trash(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        // The engine deletes one page at a time; keep asking until the trash is
        // empty instead of leaving everything past the first page behind.
        let mut removed = 0usize;
        let mut failure: Option<String> = None;
        for _ in 0..MAX_EMPTY_TRASH_BATCHES {
            let query = EmailListQuery {
                account_ids: self.account_filter.clone().map(|id| vec![id]),
                folder_role: Some(FolderRole::Trash),
                limit: Some(PAGE),
                ..EmailListQuery::default()
            };
            let ids: Vec<String> = match core.select_emails(&query) {
                Ok(selection) => selection.items.into_iter().map(|item| item.id).collect(),
                Err(error) => {
                    failure = Some(error.to_string());
                    break;
                }
            };
            if ids.is_empty() {
                break;
            }
            match core.delete_emails(&ids, true) {
                Ok(_) => removed += ids.len(),
                Err(error) => {
                    failure = Some(error.to_string());
                    break;
                }
            }
        }
        if removed > 0 {
            self.detail = None;
            self.detail_id = None;
            self.thread.clear();
            self.reload_folders();
            self.reload_rows();
        }
        match failure {
            Some(message) => {
                if removed > 0 {
                    self.set_error(format!("已删除 {removed} 封，但没能清空：{message}"));
                } else {
                    self.set_error(message);
                }
            }
            None if removed == 0 => self.set_status("废纸篓已经是空的"),
            None => self.set_status(format!("已永久删除 {removed} 封邮件")),
        }
    }

    fn after_row_change(&mut self, email_id: &str) {
        if self.detail_id.as_deref() == Some(email_id) {
            self.detail = None;
            self.detail_id = None;
            self.thread.clear();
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

    /// Opens the composer on a new draft. The draft exists from the first
    /// keystroke so autosave and attachments have a home.
    pub fn start_compose(&mut self) {
        if self.accounts.is_empty() {
            self.set_error("请先添加一个邮箱账号");
            return;
        }
        let account_id = self.default_account();
        let Some(core) = self.core() else {
            return;
        };
        let request = CreateDraftRequest {
            account_id: Some(account_id.clone()),
            sender_address: None,
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            subject: String::new(),
            body_html: String::new(),
            client_mutation_id: util::new_id(),
            signature: None,
            template: None,
        };
        match core.draft_create(request, &account_id) {
            Ok(draft) => self.open_draft_window(draft),
            Err(error) => self.set_error(error),
        }
    }

    /// Replies, replies to all or forwards: the engine builds the quoted draft
    /// and the composer only edits it.
    pub fn start_reply(&mut self, kind: DraftKind) {
        let (Some(core), Some(detail)) = (self.core(), self.detail.clone()) else {
            return;
        };
        let request = CreateDraftFromRequest {
            email_id: detail.summary.id.clone(),
            kind,
            client_mutation_id: util::new_id(),
            sender_address: None,
            signature: None,
            template: None,
        };
        match core.create_draft_from(request) {
            Ok(draft) => self.open_draft_window(draft),
            Err(error) => self.set_error(error),
        }
    }

    /// Opens a saved draft in the composer.
    pub fn open_draft(&mut self, draft_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.get_draft(draft_id) {
            Ok(draft) => self.open_draft_window(draft),
            Err(error) => self.set_error(error),
        }
    }

    fn open_draft_window(&mut self, draft: Draft) {
        let policy = self
            .core()
            .and_then(|core| core.attachment_policy(&draft.account_id).ok())
            .unwrap_or_default();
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
            attachments: draft.attachments,
            max_total_bytes: policy.max_total_bytes,
            max_count: policy.max_count,
            error: None,
            schedule: String::new(),
            dirty: false,
            save_failed: false,
        });
        self.open_compose = true;
        self.last_edit = None;
    }

    /// Applies the attachment limits of the account the composer now sends
    /// from, after the account was switched inside the composer.
    pub fn refresh_compose_policy(&mut self) {
        let Some(account_id) = self.compose.as_ref().map(|form| form.account_id.clone()) else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let Ok(policy) = core.attachment_policy(&account_id) else {
            return;
        };
        if let Some(form) = self.compose.as_mut() {
            form.max_total_bytes = policy.max_total_bytes;
            form.max_count = policy.max_count;
        }
    }

    pub fn delete_draft(&mut self, draft_id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.draft_delete(draft_id) {
            Ok(()) => {
                if self.compose.as_ref().and_then(|form| form.draft_id.as_deref()) == Some(draft_id) {
                    self.compose = None;
                }
                self.set_status("草稿已删除");
                self.reload_drafts();
                self.reload_rows();
            }
            Err(error) => self.set_error(error),
        }
    }

    /// Saves what the composer holds into its draft.
    fn save_compose_draft(&mut self) -> bool {
        let Some(form) = self.compose.clone() else {
            return false;
        };
        let Some(core) = self.core() else {
            return false;
        };
        let Some(draft_id) = form.draft_id.clone() else {
            return false;
        };
        let html = match (&form.original_html, form.body_dirty) {
            (Some(html), false) => html.clone(),
            _ => util::text_to_html(&form.body),
        };
        let request = UpdateDraftRequest {
            id: draft_id,
            expected_revision: form.revision,
            account_id: if form.account_id.is_empty() {
                None
            } else {
                Some(form.account_id.clone())
            },
            sender_address: None,
            to: util::parse_addresses(&form.to),
            cc: util::parse_addresses(&form.cc),
            bcc: Vec::new(),
            subject: form.subject.clone(),
            body_html: html,
        };
        match core.draft_update(request) {
            Ok(draft) => {
                if let Some(current) = self.compose.as_mut() {
                    current.revision = draft.revision;
                    current.attachments = draft.attachments;
                    current.dirty = false;
                    current.save_failed = false;
                    if current.body_dirty {
                        // What the engine now holds came from the plain text,
                        // so the next save must regenerate it the same way.
                        current.original_html = None;
                    }
                }
                true
            }
            Err(error) => {
                if let Some(current) = self.compose.as_mut() {
                    current.save_failed = true;
                }
                self.set_compose_error(error.message);
                false
            }
        }
    }

    /// Saves the draft once the user stops typing.
    pub fn tick_autosave(&mut self, ui: &mut Ui<'_>) {
        let Some(form) = self.compose.as_ref() else {
            return;
        };
        if !form.dirty {
            return;
        }
        let elapsed = self.last_edit.map(|at| at.elapsed()).unwrap_or(AUTOSAVE_DELAY);
        if elapsed < AUTOSAVE_DELAY {
            ui.request_repaint_after(AUTOSAVE_DELAY.saturating_sub(elapsed));
            return;
        }
        // Open the next window before trying: a save that keeps failing (a
        // revision conflict, a read-only profile) must not retry every frame.
        self.last_edit = Some(Instant::now());
        self.save_compose_draft();
    }

    /// Everything that is only valid for a moment: the undo offers, the queued
    /// message that can still be taken back, and the status line.
    fn tick_windows(&mut self, ui: &mut Ui<'_>) {
        let window = Duration::from_secs(u64::from(UNDO_SEND_SECONDS));
        if self
            .undo_delete
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > window)
        {
            self.undo_delete = None;
        }
        if self
            .undo_move
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > window)
        {
            self.undo_move = None;
        }
        if matches!(&self.pending_send, Some((_, at)) if at.elapsed() > window) {
            self.pending_send = None;
        }
        let age = self.status.as_ref().map(|status| status.at.elapsed());
        match age {
            Some(age) if age >= STATUS_TTL => self.status = None,
            Some(age) => ui.request_repaint_after(STATUS_TTL - age),
            None => {}
        }
    }

    /// Asks the engine for address suggestions for the recipient field.
    pub fn tick_suggestions(&mut self) {
        let Some((to, account_id)) = self
            .compose
            .as_ref()
            .map(|form| (form.to.clone(), form.account_id.clone()))
        else {
            if !self.suggestions.is_empty() {
                self.suggestions.clear();
                self.suggest_for.clear();
            }
            return;
        };
        let token = last_address_token(&to);
        if token == self.suggest_for {
            return;
        }
        self.suggest_for = token.clone();
        if token.chars().count() < 2 {
            self.suggestions.clear();
            return;
        }
        let Some(core) = self.core() else {
            return;
        };
        let account_ids: Vec<String> = if account_id.is_empty() {
            self.accounts
                .iter()
                .map(|account| account.id.clone())
                .collect()
        } else {
            vec![account_id]
        };
        if account_ids.is_empty() {
            self.suggestions.clear();
            return;
        }
        match core.suggest_contacts_scoped(&token, Some(6), &account_ids) {
            Ok(list) => self.suggestions = list,
            Err(_) => self.suggestions.clear(),
        }
    }

    /// Saves and queues the composer's content for sending.
    pub fn send_compose(&mut self) {
        let Some(form) = self.compose.clone() else {
            return;
        };
        if util::parse_addresses(&form.to).is_empty() {
            self.set_compose_error("请填写收件人地址");
            return;
        }
        let scheduled_at = if form.schedule.trim().is_empty() {
            None
        } else {
            match util::parse_schedule(&form.schedule) {
                Ok(stamp) => Some(stamp),
                Err(message) => {
                    self.set_compose_error(message);
                    return;
                }
            }
        };
        let scheduled = scheduled_at.is_some();
        if !self.save_compose_draft() {
            return;
        }
        let Some(saved) = self.compose.clone() else {
            return;
        };
        let (Some(draft_id), revision) = (saved.draft_id.clone(), saved.revision) else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let queued = core.queue_send(
            Caller::Composer,
            QueueSendRequest {
                draft_id,
                expected_revision: revision,
                client_mutation_id: util::new_id(),
                scheduled_at,
            },
            UNDO_SEND_SECONDS,
        );
        match queued {
            Ok(item) => {
                self.pending_send = if scheduled {
                    None
                } else {
                    Some((item.id, Instant::now()))
                };
                self.compose = None;
                self.last_edit = None;
                if scheduled {
                    self.set_status("已排入发送队列，会在指定时间发出");
                } else {
                    self.set_status(format!("已加入发送队列，{UNDO_SEND_SECONDS} 秒内可以撤销"));
                }
                self.reload_drafts();
                self.reload_rows();
            }
            Err(error) => self.set_compose_error(error.message),
        }
    }

    /// Takes the last queued message back while the engine still holds it.
    pub fn undo_last_send(&mut self) {
        let Some((item_id, _)) = self.pending_send.take() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        match core.outbox_cancel(&item_id) {
            Ok(_) => {
                self.set_status("已撤销发送");
                self.reload_drafts();
                self.reload_rows();
            }
            Err(error) => self.set_error(error),
        }
    }

    /// Closes the composer. Unsaved typing is saved first, and a draft the user
    /// never filled in is deleted so it does not clutter the drafts list.
    pub fn cancel_compose(&mut self) {
        let Some(form) = self.compose.clone() else {
            return;
        };
        self.last_edit = None;
        let mut current = form.clone();
        if form.dirty && self.save_compose_draft() {
            if let Some(saved) = self.compose.clone() {
                current = saved;
            }
        }
        let blank = current.to.trim().is_empty()
            && current.cc.trim().is_empty()
            && current.subject.trim().is_empty()
            && current.body.trim().is_empty()
            && current.attachments.is_empty();
        if let (true, Some(draft_id), Some(core)) =
            (blank, current.draft_id.clone(), self.core())
        {
            let _ = core.draft_delete(&draft_id);
        }
        self.compose = None;
        self.reload_drafts();
    }

    /// Reads the chosen files and attaches them to the open draft.
    pub fn add_attachments(&mut self, paths: Vec<PathBuf>) {
        let Some(form) = self.compose.clone() else {
            return;
        };
        let (Some(core), Some(draft_id)) = (self.core(), form.draft_id.clone()) else {
            return;
        };
        let mut revision = form.revision;
        let mut total: u64 = form.attachments.iter().map(|part| part.size).sum();
        let mut count = form.attachments.len() as u32;
        for path in paths {
            let Some(name) = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
            else {
                continue;
            };
            // Look at the size before reading: a 2 GB file must not be pulled
            // into memory only to find out it does not fit.
            let size = match std::fs::metadata(&path) {
                Ok(metadata) if metadata.is_file() => metadata.len(),
                Ok(_) => {
                    self.set_compose_error(format!("{name} 不是文件"));
                    return;
                }
                Err(error) => {
                    self.set_compose_error(format!("无法读取 {name}：{error}"));
                    return;
                }
            };
            if count >= form.max_count {
                self.set_compose_error(format!("附件最多 {} 个", form.max_count));
                return;
            }
            if total.saturating_add(size) > form.max_total_bytes {
                self.set_compose_error(format!(
                    "附件总大小超过 {} MB",
                    form.max_total_bytes / (1024 * 1024)
                ));
                return;
            }
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    self.set_compose_error(format!("无法读取 {name}：{error}"));
                    return;
                }
            };
            let size = bytes.len() as u64;
            let request = AddAttachmentRequest {
                draft_id: draft_id.clone(),
                expected_revision: revision,
                file_name: name,
            };
            match core.add_attachment(request, &bytes) {
                Ok(draft) => {
                    revision = draft.revision;
                    total += size;
                    count += 1;
                    if let Some(current) = self.compose.as_mut() {
                        current.revision = draft.revision;
                        current.attachments = draft.attachments;
                    }
                }
                Err(error) => {
                    self.set_compose_error(error.message);
                    return;
                }
            }
        }
    }

    pub fn remove_attachment(&mut self, attachment_id: &str) {
        let Some(form) = self.compose.clone() else {
            return;
        };
        let Some(draft_id) = form.draft_id.clone() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let request = RemoveAttachmentRequest {
            draft_id,
            attachment_id: attachment_id.to_string(),
            expected_revision: form.revision,
        };
        match core.remove_attachment(request) {
            Ok(draft) => {
                if let Some(current) = self.compose.as_mut() {
                    current.revision = draft.revision;
                    current.attachments = draft.attachments;
                }
            }
            Err(error) => self.set_compose_error(error.message),
        }
    }

    fn set_compose_error(&mut self, message: impl Into<String>) {
        if let Some(form) = self.compose.as_mut() {
            form.error = Some(message.into());
        }
    }

    // ---------------------------------------------------------- account form

    /// Opens the account dialog on the selected account, or the first one.
    pub fn open_account_settings(&mut self) {
        let Some(account_id) = self
            .account_filter
            .clone()
            .or_else(|| self.accounts.first().map(|account| account.id.clone()))
        else {
            self.set_error("还没有账号，请先添加");
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let Ok(account) = core.get_account(&account_id) else {
            self.set_error("无法读取账号设置");
            return;
        };
        let mut form = AccountForm {
            mode: AccountFormMode::Edit {
                account_id: account.id.clone(),
                revision: account.revision,
            },
            email: account.email_address.clone(),
            display_name: account.display_name.clone(),
            sender_name: account.sender_name.clone().unwrap_or_default(),
            ..AccountForm::default()
        };
        if let Some((imap, smtp)) = account.connection.imap_smtp() {
            form.imap_host = imap.host.clone();
            form.imap_port = imap.port.to_string();
            form.smtp_host = smtp.host.clone();
            form.smtp_port = smtp.port.to_string();
            form.starttls = imap.tls == TlsMode::StartTls || smtp.tls == TlsMode::StartTls;
        }
        self.add = Some(form);
        self.open_add = true;
    }

    /// Creates the account, or saves the connection and profile of an existing
    /// one. An empty password keeps the stored secret.
    pub fn save_account(&mut self) {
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
        if !form.is_edit() && form.password.is_empty() {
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
        let imap = ConnectionConfig {
            host: form.imap_host.trim().to_string(),
            port: imap_port,
            tls: tls_for(imap_port, form.starttls),
            username: email.clone(),
            trusted_certificate: None,
        };
        let smtp = ConnectionConfig {
            host: form.smtp_host.trim().to_string(),
            port: smtp_port,
            tls: tls_for(smtp_port, form.starttls),
            username: email.clone(),
            trusted_certificate: None,
        };
        let password = if form.password.is_empty() {
            SecretUpdate::Keep
        } else {
            SecretUpdate::Replace {
                value: mailx_core::secrets::SecretValue::new(form.password.clone()),
            }
        };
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

        match form.mode.clone() {
            AccountFormMode::New => {
                let request = CreateAccountRequest {
                    request_id: util::new_id(),
                    config: AccountConfigInput {
                        display_name,
                        color: None,
                        sender_name,
                        use_provider_icon: true,
                        sync_window: None,
                        email_address: email,
                        provider_id: None,
                        connection: MailConnection::ImapSmtp { imap, smtp },
                        authentication: AuthenticationInput::Password {
                            credentials: PasswordAuthenticationInput::Shared { password },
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
            AccountFormMode::Edit {
                account_id,
                revision,
            } => {
                let request = UpdateConnectionRequest {
                    account_id: account_id.clone(),
                    expected_revision: revision,
                    connection: ConnectionInput {
                        email_address: email,
                        provider_id: None,
                        connection: MailConnection::ImapSmtp { imap, smtp },
                        authentication: AuthenticationInput::Password {
                            credentials: PasswordAuthenticationInput::Shared { password },
                        },
                        route: RouteInput::Direct,
                    },
                    confirm_authoritative_destroy: false,
                    local_folder_source_policy: LocalFolderSourcePolicy::Reject,
                };
                match core.update_account_connection(request) {
                    Ok(account) => {
                        let profile = AccountProfileInput {
                            display_name,
                            color: account.color.clone(),
                            sender_name,
                            use_provider_icon: true,
                            sync_window: account.sync_window,
                        };
                        let profile_request = UpdateProfileRequest {
                            account_id: account.id,
                            profile,
                        };
                        match core.update_account_profile(profile_request) {
                            Ok(_) => {
                                self.add = None;
                                self.set_status("账号已更新");
                                self.reload_all();
                            }
                            Err(error) => self.set_add_error(error.message),
                        }
                    }
                    Err(error) => self.set_add_error(error.message),
                }
            }
        }
    }

    /// Removes the account from this device. Mail on the server is untouched.
    pub fn delete_account(&mut self) {
        let Some(form) = self.add.clone() else {
            return;
        };
        let AccountFormMode::Edit {
            account_id,
            revision,
        } = form.mode
        else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        let request = RemoveAccountRequest {
            account_id: account_id.clone(),
            expected_revision: revision,
            confirm_authoritative_destroy: false,
        };
        match core.remove_account(request) {
            Ok(_) => {
                self.add = None;
                self.compose = None;
                if self.account_filter.as_deref() == Some(account_id.as_str()) {
                    self.account_filter = None;
                }
                self.detail = None;
                self.detail_id = None;
                self.thread.clear();
                self.set_status("账号已从本机移除，服务器上的邮件不受影响");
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

    // ------------------------------------------------------------- settings

    /// System → light → dark → system.
    pub fn cycle_appearance(&mut self) {
        self.appearance = match self.appearance {
            Appearance::System => Appearance::Light,
            Appearance::Light => Appearance::Dark,
            Appearance::Dark => Appearance::System,
        };
        util::save_appearance(self.appearance);
    }

    fn handle_shortcuts(&mut self, ui: &mut Ui<'_>) {
        if self.compose.is_none() && ui.shortcut_pressed(Shortcut::command('n')) {
            self.start_compose();
        }
        if ui.shortcut_pressed(Shortcut::command('r')) || ui.shortcut_pressed(Shortcut::new(Key::F5))
        {
            self.refresh_sync();
        }
        if self.compose.is_some() && ui.shortcut_pressed(Shortcut::command(Key::Enter)) {
            self.send_compose();
        }
    }

    // --------------------------------------------------------------- folders

    pub fn open_new_folder(&mut self) {
        if self.accounts.is_empty() {
            self.set_error("请先添加一个邮箱账号");
            return;
        }
        self.folder_form = Some(FolderForm::new());
        self.open_folder = true;
    }

    pub fn open_rename_folder(&mut self, folder_id: String, name: String) {
        self.folder_form = Some(FolderForm::rename(folder_id, name));
        self.open_folder = true;
    }

    /// Creates or renames a local folder.
    pub fn save_folder(&mut self) {
        let Some(form) = self.folder_form.clone() else {
            return;
        };
        let name = form.name.trim().to_string();
        if name.is_empty() {
            self.set_folder_error("请填写文件夹名称");
            return;
        }
        let Some(core) = self.core() else {
            return;
        };
        let result = match &form.mode {
            FolderMode::New => core.create_local_folder(&name, None).map(|_| ()),
            FolderMode::Rename { folder_id } => core.rename_local_folder(folder_id, &name).map(|_| ()),
        };
        match result {
            Ok(()) => {
                self.folder_form = None;
                self.set_status(format!("已保存文件夹「{name}」"));
                self.reload_all();
            }
            Err(error) => self.set_folder_error(error.message),
        }
    }

    /// Deletes a local folder; its mail moves to the trash.
    pub fn delete_folder_now(&mut self) {
        let Some((folder_id, name)) = self.delete_folder.take() else {
            return;
        };
        let Some(core) = self.core() else {
            return;
        };
        match core.delete_local_folder(&folder_id) {
            Ok(deletion) => {
                if self.nav == Nav::Folder(folder_id) {
                    self.nav = Nav::View(View::Inbox);
                }
                self.set_status(format!(
                    "已删除文件夹「{name}」，{} 封邮件移入废纸篓",
                    deletion.moved_messages
                ));
                self.reload_all();
            }
            Err(error) => self.set_error(error),
        }
    }

    fn set_folder_error(&mut self, message: impl Into<String>) {
        if let Some(form) = self.folder_form.as_mut() {
            form.error = Some(message.into());
        }
    }

    // ------------------------------------------------------------ signatures

    /// Opens the settings dialog, loading the signatures the engine holds.
    pub fn open_settings(&mut self) {
        self.reload_signatures();
        self.open_settings = true;
    }

    pub fn reload_signatures(&mut self) {
        let Some(core) = self.core() else {
            return;
        };
        if let Ok(state) = core.signatures_state() {
            self.signatures = state.signatures;
        }
    }

    pub fn open_signature_editor(&mut self, signature: Option<&Signature>) {
        self.signature_form = Some(match signature {
            Some(signature) => SignatureForm::edit(
                signature.id.clone(),
                signature.name.clone(),
                signature.body_text.clone(),
            ),
            None => SignatureForm::new(),
        });
        self.open_signature = true;
    }

    /// Creates or updates a signature from plain text.
    pub fn save_signature(&mut self) {
        let Some(form) = self.signature_form.clone() else {
            return;
        };
        let name = form.name.trim().to_string();
        if name.is_empty() {
            self.set_signature_error("请填写签名名称");
            return;
        }
        let Some(core) = self.core() else {
            return;
        };
        let request = SaveSignatureRequest {
            id: form.id.clone(),
            name,
            body_html: util::text_to_html(&form.body),
            editor_mode: Some(SignatureEditorMode::Visual),
            staged_images: Vec::new(),
        };
        match core.save_signature(request) {
            Ok(state) => {
                self.signatures = state.signatures;
                self.signature_form = None;
                self.set_status("签名已保存");
            }
            Err(error) => self.set_signature_error(error.message),
        }
    }

    pub fn delete_signature(&mut self, id: &str) {
        let Some(core) = self.core() else {
            return;
        };
        match core.delete_signature(id) {
            Ok(state) => {
                self.signatures = state.signatures;
                self.delete_signature_confirm = None;
                if self.signature_form.as_ref().and_then(|form| form.id.as_deref()) == Some(id) {
                    self.signature_form = None;
                }
                self.set_status("签名已删除");
            }
            Err(error) => self.set_error(error),
        }
    }

    /// Makes one signature the account-wide default, or clears the default.
    pub fn make_default_signature(&mut self, id: Option<String>) {
        let Some(core) = self.core() else {
            return;
        };
        let request = SetDefaultSignatureRequest { signature_id: id };
        match core.set_default_signature(request) {
            Ok(state) => {
                self.signatures = state.signatures;
                self.set_status("默认签名已更新");
            }
            Err(error) => self.set_error(error),
        }
    }

    fn set_signature_error(&mut self, message: impl Into<String>) {
        if let Some(form) = self.signature_form.as_mut() {
            form.error = Some(message.into());
        }
    }

    // ---------------------------------------------------------------- counts

    /// The sidebar badge: unread mail for a mail view, drafts for the drafts view.
    pub fn unread_for(&self, view: View) -> u32 {
        if view == View::Drafts {
            return self.drafts.len() as u32;
        }
        let sum = |role: FolderRole| -> u32 {
            self.folders
                .iter()
                .filter(|folder| folder.role == role)
                .map(|folder| folder.unread_count)
                .sum()
        };
        match view {
            // The inbox count already leaves locally archived mail out.
            View::Inbox => sum(FolderRole::Inbox),
            View::Archive => self
                .folders
                .iter()
                .filter(|folder| folder.role == FolderRole::Inbox)
                .map(|folder| folder.archived_unread_count)
                .sum(),
            // Starred mail spans every folder, and the list is not loaded here.
            View::Starred => 0,
            View::Sent => sum(FolderRole::Sent),
            View::Junk => sum(FolderRole::Junk),
            View::Trash => sum(FolderRole::Trash),
            View::Drafts => 0,
        }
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
        self.drain_notices();
        if let Some(error) = self.fatal.clone() {
            crate::ui::fatal(ui, &error);
            return;
        }
        self.reload_when_dirty(ui);
        self.handle_shortcuts(ui);
        self.tick_autosave(ui);
        self.tick_windows(ui);
        self.refresh_paragraphs();
        self.tick_suggestions();
        self.show_unread(ui);
        if self.applied_appearance != Some(self.appearance) {
            ui.set_appearance(self.appearance);
            self.applied_appearance = Some(self.appearance);
        }
        crate::ui::render(self, ui);
    }
}

impl App {
    /// The taskbar or Dock badge, and a request for attention when mail
    /// arrives while the window is not focused.
    fn show_unread(&mut self, ui: &mut Ui<'_>) {
        let unread: u32 = self
            .folders
            .iter()
            .filter(|folder| folder.role == FolderRole::Inbox)
            .map(|folder| folder.unread_count)
            .sum();
        if unread > 0 {
            ui.set_badge(unread);
        } else {
            ui.clear_badge();
        }
        if unread > self.last_unread {
            ui.request_attention(cpui::Attention::Informational);
        }
        self.last_unread = unread;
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
/// byte, anything else uses STARTTLS when the user asked for it and is
/// unencrypted when they did not. Guessing TLS on those ports only turns a
/// plaintext server into a timeout.
fn tls_for(port: u16, starttls: bool) -> TlsMode {
    match port {
        465 | 993 | 995 => TlsMode::Implicit,
        _ if starttls => TlsMode::StartTls,
        _ => TlsMode::Plaintext,
    }
}

/// What the user is typing into the recipient field: the part after the last
/// separator.
fn last_address_token(field: &str) -> String {
    field
        .rsplit([',', ';', '，', '；'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Groups the engine's plain-text projection into paragraphs: a blank line
/// starts a new one, and the hard wraps mail clients insert are joined. The
/// flag marks a quoted line, which the reader draws small and grey.
fn split_body_paragraphs(text: &str) -> Vec<(bool, String)> {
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
