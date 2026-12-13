//! Small helpers: the data directory, identifiers and text formatting.

use std::path::PathBuf;

use chrono::{Datelike, TimeZone};
use mailx_core::MailAddress;

/// Where the engine keeps its SQLite profile, bodies and caches.
pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .unwrap_or_else(std::env::temp_dir)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Library/Application Support"))
            .unwrap_or_else(std::env::temp_dir)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
            .unwrap_or_else(std::env::temp_dir)
    };
    base.join("MailNative")
}

/// A fresh idempotency key for a mutating request.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// `2026-12-11T09:31:00Z` as the user reads it: time today, date this year,
/// full date otherwise.
pub fn format_when(timestamp: &str) -> String {
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(timestamp) else {
        return String::new();
    };
    let local = parsed.with_timezone(&chrono::Local);
    let now = chrono::Local::now();
    if local.date_naive() == now.date_naive() {
        local.format("%H:%M").to_string()
    } else if local.year() == now.year() {
        local.format("%m月%d日").to_string()
    } else {
        local.format("%Y-%m-%d").to_string()
    }
}

/// The name shown for a sender, falling back to the address.
pub fn sender_label(address: &MailAddress) -> String {
    match address.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => address.address.clone(),
    }
}

/// The one-line address form used in headers.
pub fn address_label(address: &MailAddress) -> String {
    match address.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => format!("{name} <{}>", address.address),
        _ => address.address.clone(),
    }
}

/// Parses `a@b.com`, `Name <a@b.com>` and comma or semicolon separated lists.
/// Separators inside quotes or angle brackets belong to the address, so
/// `"Doe, John" <john@example.com>` stays one recipient.
pub fn parse_addresses(input: &str) -> Vec<MailAddress> {
    let mut out = Vec::new();
    for part in split_recipients(input) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (name, address) = match (part.rfind('<'), part.rfind('>')) {
            (Some(start), Some(end)) if end > start => {
                let name = part[..start].trim().trim_matches('"').trim();
                let address = part[start + 1..end].trim();
                (Some(name).filter(|n| !n.is_empty()), address)
            }
            _ => (None, part),
        };
        if !address.contains('@') {
            continue;
        }
        out.push(MailAddress {
            name: name.map(str::to_string),
            address: address.to_string(),
        });
    }
    out
}

/// Splits a recipient list on `,` and `;`, ignoring separators that are inside
/// a quoted display name or an angle-bracketed address.
fn split_recipients(input: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut depth = 0u32;
    for (index, ch) in input.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '<' if !quoted => depth += 1,
            '>' if !quoted => depth = depth.saturating_sub(1),
            ',' | ';' | '，' | '；' if !quoted && depth == 0 => {
                parts.push(&input[start..index]);
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&input[start..]);
    parts
}

/// The composer works in plain text; the engine stores sanitized HTML.
pub fn text_to_html(text: &str) -> String {
    let mut html = String::with_capacity(text.len() + 32);
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            html.push_str("<p><br></p>");
            continue;
        }
        html.push_str("<p>");
        for ch in line.chars() {
            match ch {
                '&' => html.push_str("&amp;"),
                '<' => html.push_str("&lt;"),
                '>' => html.push_str("&gt;"),
                '"' => html.push_str("&quot;"),
                other => html.push(other),
            }
        }
        html.push_str("</p>");
    }
    html
}

/// `1.2 MB`, `13 KB`, `812 B`.
pub fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.0} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Opens `url` in the user's browser. `www.` addresses are opened over https.
/// Anything that is not an http(s) address is dropped: a mail body must not be
/// able to hand the system a `file:`, `ms-settings:` or `javascript:` target.
pub fn open_external(url: &str) {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let target = if lower.starts_with("http://") || lower.starts_with("https://") {
        trimmed.to_string()
    } else if lower.starts_with("www.") {
        format!("https://{trimmed}")
    } else {
        return;
    };
    spawn_opener(&target);
}

#[cfg(target_os = "windows")]
fn spawn_opener(target: &str) {
    // `rundll32` hands the address to the default browser without going
    // through a command shell, so `&` in the address stays part of it.
    let _ = std::process::Command::new("rundll32.exe")
        .arg("url.dll,FileProtocolHandler")
        .arg(target)
        .spawn();
}

#[cfg(target_os = "macos")]
fn spawn_opener(target: &str) {
    let _ = std::process::Command::new("open").arg(target).spawn();
}

#[cfg(all(unix, not(target_os = "macos")))]
fn spawn_opener(target: &str) {
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

/// Where the window remembers its appearance between launches.
fn appearance_file() -> PathBuf {
    data_dir().join("appearance")
}

pub fn load_appearance() -> cpui::Appearance {
    match std::fs::read_to_string(appearance_file())
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("light") => cpui::Appearance::Light,
        Some("dark") => cpui::Appearance::Dark,
        _ => cpui::Appearance::System,
    }
}

pub fn save_appearance(appearance: cpui::Appearance) {
    let text = match appearance {
        cpui::Appearance::Light => "light",
        cpui::Appearance::Dark => "dark",
        cpui::Appearance::System => "system",
    };
    let _ = std::fs::write(appearance_file(), text);
}

/// Reads a local time the user typed and returns it as an RFC 3339 UTC stamp.
pub fn parse_schedule(input: &str) -> Result<String, String> {
    let text = input.trim();
    let naive = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(text, "%Y/%m/%d %H:%M"))
        .map_err(|_| "时间格式应为 2026-01-31 09:30".to_string())?;
    let local = chrono::Local
        .from_local_datetime(&naive)
        .single()
        .ok_or_else(|| "这个时间在本地时区不存在".to_string())?;
    if local <= chrono::Local::now() {
        return Err("请选择一个将来的时间".to_string());
    }
    Ok(local.with_timezone(&chrono::Utc).to_rfc3339())
}
