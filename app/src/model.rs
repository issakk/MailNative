//! Screen state that is not the engine's: which list is open, and the forms
//! the user fills in.

use cpui::IconName;
use mailx_core::DraftAttachmentSummary;

/// The built-in views. A specific server folder is not one of them; it is a
/// [`Nav::Folder`] instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Inbox,
    Starred,
    Sent,
    Drafts,
    Archive,
    Junk,
    Trash,
}

impl View {
    pub const ALL: [View; 7] = [
        View::Inbox,
        View::Starred,
        View::Sent,
        View::Drafts,
        View::Archive,
        View::Junk,
        View::Trash,
    ];

    pub fn label(self) -> &'static str {
        match self {
            View::Inbox => "收件箱",
            View::Starred => "已加星标",
            View::Sent => "已发送",
            View::Drafts => "草稿",
            View::Archive => "归档",
            View::Junk => "垃圾邮件",
            View::Trash => "废纸篓",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            View::Inbox => IconName::Inbox,
            View::Starred => IconName::Star,
            View::Sent => IconName::Send,
            View::Drafts => IconName::FileText,
            View::Archive => IconName::Archive,
            View::Junk => IconName::Ban,
            View::Trash => IconName::Trash,
        }
    }
}

/// What the message list shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nav {
    View(View),
    /// One server folder, by id.
    Folder(String),
}

impl Default for Nav {
    fn default() -> Self {
        Nav::View(View::Inbox)
    }
}

impl Nav {
    /// Whether the list shows local drafts instead of synced mail.
    pub fn is_drafts(&self) -> bool {
        matches!(self, Nav::View(View::Drafts))
    }

    /// Whether the list shows the trash.
    pub fn is_trash(&self) -> bool {
        matches!(self, Nav::View(View::Trash))
    }
}

/// A one-line result of the last action.
#[derive(Clone, Debug)]
pub struct Status {
    pub text: String,
    pub error: bool,
    /// When it was reported, so the line can clear itself.
    pub at: std::time::Instant,
}

/// Something a background task reports back to the window.
#[derive(Clone, Debug)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

/// A provider the account form can pre-fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    pub label: &'static str,
    pub imap_host: &'static str,
    pub imap_port: u16,
    pub smtp_host: &'static str,
    pub smtp_port: u16,
    /// SMTP 587 usually wants STARTTLS; 465 and 993 are implicit TLS.
    pub starttls: bool,
}

pub const PRESETS: [Preset; 6] = [
    Preset {
        label: "手动设置",
        imap_host: "",
        imap_port: 993,
        smtp_host: "",
        smtp_port: 465,
        starttls: false,
    },
    Preset {
        label: "Gmail",
        imap_host: "imap.gmail.com",
        imap_port: 993,
        smtp_host: "smtp.gmail.com",
        smtp_port: 465,
        starttls: false,
    },
    Preset {
        label: "iCloud 邮箱",
        imap_host: "imap.mail.me.com",
        imap_port: 993,
        smtp_host: "smtp.mail.me.com",
        smtp_port: 587,
        starttls: true,
    },
    Preset {
        label: "Outlook / Microsoft 365",
        imap_host: "outlook.office365.com",
        imap_port: 993,
        smtp_host: "smtp.office365.com",
        smtp_port: 587,
        starttls: true,
    },
    Preset {
        label: "QQ 邮箱",
        imap_host: "imap.qq.com",
        imap_port: 993,
        smtp_host: "smtp.qq.com",
        smtp_port: 465,
        starttls: false,
    },
    Preset {
        label: "网易 163 邮箱",
        imap_host: "imap.163.com",
        imap_port: 993,
        smtp_host: "smtp.163.com",
        smtp_port: 465,
        starttls: false,
    },
];

/// Whether the account form adds an account or edits one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountFormMode {
    New,
    /// The connection is versioned: an edit must present the revision it saw.
    Edit {
        account_id: String,
        revision: u32,
    },
}

/// The "add account" / "account settings" dialog.
#[derive(Clone, Debug)]
pub struct AccountForm {
    pub mode: AccountFormMode,
    pub email: String,
    pub display_name: String,
    pub sender_name: String,
    pub password: String,
    pub preset: usize,
    pub imap_host: String,
    pub imap_port: String,
    pub smtp_host: String,
    pub smtp_port: String,
    pub starttls: bool,
    pub error: Option<String>,
    /// The delete button was pressed once and asks for a second one.
    pub confirm_delete: bool,
}

impl Default for AccountForm {
    fn default() -> Self {
        let preset = &PRESETS[0];
        AccountForm {
            mode: AccountFormMode::New,
            email: String::new(),
            display_name: String::new(),
            sender_name: String::new(),
            password: String::new(),
            preset: 0,
            imap_host: preset.imap_host.to_string(),
            imap_port: preset.imap_port.to_string(),
            smtp_host: preset.smtp_host.to_string(),
            smtp_port: preset.smtp_port.to_string(),
            starttls: preset.starttls,
            error: None,
            confirm_delete: false,
        }
    }
}

impl AccountForm {
    pub fn is_edit(&self) -> bool {
        matches!(self.mode, AccountFormMode::Edit { .. })
    }

    pub fn title(&self) -> &'static str {
        if self.is_edit() {
            "账号设置"
        } else {
            "添加邮箱账号"
        }
    }

    pub fn apply_preset(&mut self, index: usize) {
        let Some(preset) = PRESETS.get(index) else {
            return;
        };
        self.preset = index;
        self.imap_host = preset.imap_host.to_string();
        self.imap_port = preset.imap_port.to_string();
        self.smtp_host = preset.smtp_host.to_string();
        self.smtp_port = preset.smtp_port.to_string();
        self.starttls = preset.starttls;
    }

    pub fn preset_labels() -> Vec<(usize, &'static str)> {
        PRESETS
            .iter()
            .enumerate()
            .map(|(index, preset)| (index, preset.label))
            .collect()
    }
}

/// The composer's state: a new message, a reply or a saved draft.
#[derive(Clone, Debug, Default)]
pub struct ComposeForm {
    /// The engine's draft. A new message gets one when the composer opens, so
    /// edits and attachments have somewhere to live before it is sent.
    pub draft_id: Option<String>,
    pub revision: u32,
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    /// The engine's own HTML for a reply or a saved draft, kept verbatim until
    /// the user edits the text so that quotes and formatting survive sending.
    pub original_html: Option<String>,
    pub body_dirty: bool,
    pub attachments: Vec<DraftAttachmentSummary>,
    /// What the account may still carry.
    pub max_total_bytes: u64,
    pub max_count: u32,
    pub error: Option<String>,
    /// A local time for scheduled sending, empty for "now".
    pub schedule: String,
    /// Fields changed since the last save.
    pub dirty: bool,
    /// The last save failed; the next edit retries.
    pub save_failed: bool,
}

/// Whether the folder dialog creates a folder or renames one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderMode {
    New,
    Rename { folder_id: String },
}

/// The "new folder" / "rename folder" dialog.
#[derive(Clone, Debug)]
pub struct FolderForm {
    pub mode: FolderMode,
    pub name: String,
    pub error: Option<String>,
}

impl FolderForm {
    pub fn new() -> FolderForm {
        FolderForm {
            mode: FolderMode::New,
            name: String::new(),
            error: None,
        }
    }

    pub fn rename(folder_id: String, name: String) -> FolderForm {
        FolderForm {
            mode: FolderMode::Rename { folder_id },
            name,
            error: None,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.mode {
            FolderMode::New => "新建文件夹",
            FolderMode::Rename { .. } => "重命名文件夹",
        }
    }
}

/// The signature editor.
#[derive(Clone, Debug)]
pub struct SignatureForm {
    /// `None` creates a new signature.
    pub id: Option<String>,
    pub name: String,
    pub body: String,
    pub error: Option<String>,
}

impl SignatureForm {
    pub fn new() -> SignatureForm {
        SignatureForm {
            id: None,
            name: String::new(),
            body: String::new(),
            error: None,
        }
    }

    pub fn edit(id: String, name: String, body: String) -> SignatureForm {
        SignatureForm {
            id: Some(id),
            name,
            body,
            error: None,
        }
    }

    pub fn title(&self) -> &'static str {
        if self.id.is_some() {
            "编辑签名"
        } else {
            "新建签名"
        }
    }
}
