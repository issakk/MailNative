//! Screen state that is not the engine's: which list is open, and the two
//! forms the user fills in.

use cpui::IconName;

/// The built-in views. A specific server folder is not one of them; it is a
/// [`Nav::Folder`] instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Inbox,
    Starred,
    Sent,
    Archive,
    Junk,
    Trash,
}

impl View {
    pub const ALL: [View; 6] = [
        View::Inbox,
        View::Starred,
        View::Sent,
        View::Archive,
        View::Junk,
        View::Trash,
    ];

    pub fn label(self) -> &'static str {
        match self {
            View::Inbox => "收件箱",
            View::Starred => "已加星标",
            View::Sent => "已发送",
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

/// A one-line result of the last action.
#[derive(Clone, Debug)]
pub struct Status {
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
    /// SMTP 465 and IMAP 993 are implicit TLS; 587 uses STARTTLS.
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

/// The "add account" dialog.
#[derive(Clone, Debug)]
pub struct AddAccountForm {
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
    /// Set while the engine is saving the account.
    pub busy: bool,
}

impl Default for AddAccountForm {
    fn default() -> Self {
        let preset = &PRESETS[0];
        AddAccountForm {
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
            busy: false,
        }
    }
}

impl AddAccountForm {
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

/// The composer window's state, whether it is a new message or a reply.
#[derive(Clone, Debug, Default)]
pub struct ComposeForm {
    /// Set for a reply: the engine already holds this draft.
    pub draft_id: Option<String>,
    pub revision: u32,
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    /// The engine's own HTML for a reply, kept verbatim until the user edits
    /// the text so that quotes and formatting survive sending.
    pub original_html: Option<String>,
    pub body_dirty: bool,
    pub error: Option<String>,
}
