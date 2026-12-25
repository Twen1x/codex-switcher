//! Move a local Codex chat from one ChatGPT account to another.

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;

use crate::auth::{get_codex_home, load_accounts};
use crate::types::AuthData;

use super::process::ensure_codex_not_running;

#[derive(Debug, Clone, Serialize)]
pub struct CodexChat {
    pub id: String,
    pub title: String,
    pub cwd: Option<String>,
    pub updated_at: Option<i64>,
    pub creator_account_id: Option<String>,
    pub account_id: Option<String>,
    pub account_label: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatTransferResult {
    pub thread_id: String,
    pub updated_threads: usize,
    pub updated_files: usize,
    pub target_label: String,
}

#[tauri::command]
pub fn list_codex_chats() -> Result<Vec<CodexChat>, String> {
    let accounts = account_labels()?;
    let conn = open_state_db(true)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, title, cwd, updated_at, creator_account_id
             FROM threads
             WHERE thread_source = 'user' AND archived = 0
             ORDER BY updated_at DESC",
        )
        .map_err(|error| error.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            let name: Option<String> = row.get(1)?;
            let title: Option<String> = row.get(2)?;
            let creator_account_id: Option<String> = row.get(5)?;
            let account = creator_account_id
                .as_ref()
                .and_then(|account_id| accounts.iter().find(|item| item.chatgpt_account_id == *account_id));
            Ok(CodexChat {
                id: row.get(0)?,
                title: display_title(name, title),
                cwd: row.get(3)?,
                updated_at: row.get(4)?,
                creator_account_id,
                account_id: account.map(|item| item.id.clone()),
                account_label: account.map(|item| item.label.clone()),
            })
        })
        .map_err(|error| error.to_string())?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn transfer_codex_chat(
    thread_id: String,
    target_account_id: String,
) -> Result<ChatTransferResult, String> {
    ensure_codex_not_running().map_err(|_| {
        "Нельзя перенести чат, пока запущен Codex. Закройте Codex и повторите.".to_string()
    })?;

    let accounts = account_labels()?;
    let target = accounts
        .iter()
        .find(|account| account.id == target_account_id)
        .ok_or_else(|| "Целевой аккаунт не найден".to_string())?;

    let conn = open_state_db(false)?;
    let (source_account_id, thread_source): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT creator_account_id, thread_source FROM threads WHERE id = ?1",
            params![thread_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| "Чат не найден в локальной истории Codex".to_string())?;

    if thread_source.as_deref() != Some("user") {
        return Err("Переносить можно только пользовательский чат Codex".to_string());
    }
    if source_account_id.as_deref() == Some(target.chatgpt_account_id.as_str()) {
        return Err("Этот чат уже принадлежит выбранному аккаунту".to_string());
    }

    let target_user_id = user_id_for_account(&conn, &target.chatgpt_account_id)?;
    let related_ids = related_thread_ids(&conn, &thread_id)?;
    let files = rollout_files_for_threads(&related_ids)?;

    let mut updated_files = 0;
    for path in &files {
        if rewrite_rollout_identity(path, &related_ids, &target_user_id, &target.chatgpt_account_id)? {
            updated_files += 1;
        }
    }

    let mut updated_threads = 0;
    for id in &related_ids {
        updated_threads += conn
            .execute(
                "UPDATE threads
                 SET creator_user_id = ?1, creator_account_id = ?2
                 WHERE id = ?3",
                params![target_user_id, target.chatgpt_account_id, id],
            )
            .map_err(|error| error.to_string())?;
    }

    Ok(ChatTransferResult {
        thread_id,
        updated_threads,
        updated_files,
        target_label: target.label.clone(),
    })
}

struct AccountLabel {
    id: String,
    label: String,
    chatgpt_account_id: String,
}

fn account_labels() -> Result<Vec<AccountLabel>, String> {
    let store = load_accounts().map_err(|error| error.to_string())?;
    Ok(store
        .accounts
        .into_iter()
        .filter_map(|account| {
            let AuthData::ChatGPT { account_id, .. } = account.auth_data else {
                return None;
            };
            let chatgpt_account_id = account_id?;
            let label = account
                .email
                .filter(|email| !email.trim().is_empty())
                .unwrap_or(account.name);
            Some(AccountLabel {
                id: account.id,
                label,
                chatgpt_account_id,
            })
        })
        .collect())
}

fn display_title(name: Option<String>, title: Option<String>) -> String {
    let raw = name
        .filter(|value| !value.trim().is_empty())
        .or(title)
        .unwrap_or_else(|| "Без названия".to_string());
    let first_line = raw.lines().next().unwrap_or("").trim();
    if first_line.is_empty() {
        "Без названия".to_string()
    } else {
        first_line.chars().take(120).collect()
    }
}

fn state_db_path() -> Result<PathBuf, String> {
    let home = get_codex_home().map_err(|error| error.to_string())?;
    let mut candidates = fs::read_dir(&home)
        .map_err(|error| format!("Не удалось открыть каталог Codex: {error}"))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("state_") && name.ends_with(".sqlite"))
        })
        .collect::<Vec<_>>();
    candidates.sort();
    candidates
        .pop()
        .ok_or_else(|| "Локальная база чатов Codex не найдена".to_string())
}

fn open_state_db(read_only: bool) -> Result<Connection, String> {
    let path = state_db_path()?;
    if read_only {
        Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|error| error.to_string())
    } else {
        Connection::open(path).map_err(|error| error.to_string())
    }
}

fn user_id_for_account(conn: &Connection, chatgpt_account_id: &str) -> Result<String, String> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT creator_user_id
             FROM threads
             WHERE creator_account_id = ?1 AND creator_user_id IS NOT NULL",
        )
        .map_err(|error| error.to_string())?;
    let ids = stmt
        .query_map(params![chatgpt_account_id], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;

    match ids.as_slice() {
        [id] => Ok(id.clone()),
        [] => Err(
            "У целевого аккаунта ещё нет локальных чатов Codex, поэтому его идентификатор неизвестен"
                .to_string(),
        ),
        _ => Err("У целевого аккаунта несколько локальных идентификаторов Codex".to_string()),
    }
}

fn related_thread_ids(conn: &Connection, thread_id: &str) -> Result<HashSet<String>, String> {
    let mut ids = HashSet::from([thread_id.to_string()]);
    let mut queue = VecDeque::from([thread_id.to_string()]);

    while let Some(current) = queue.pop_front() {
        let mut stmt = conn
            .prepare("SELECT child_thread_id FROM thread_spawn_edges WHERE parent_thread_id = ?1")
            .map_err(|error| error.to_string())?;
        let children = stmt
            .query_map(params![current], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        for child in children {
            let child = child.map_err(|error| error.to_string())?;
            if ids.insert(child.clone()) {
                queue.push_back(child);
            }
        }
    }

    loop {
        let mut added = false;
        for path in session_files()? {
            let Some(meta) = read_session_meta(&path)? else {
                continue;
            };
            if meta.belongs_to(&ids) {
                if let Some(id) = meta.id {
                    if ids.insert(id) {
                        added = true;
                    }
                }
            }
        }
        if !added {
            break;
        }
    }

    Ok(ids)
}

fn rollout_files_for_threads(thread_ids: &HashSet<String>) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for path in session_files()? {
        let name_matches = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| thread_ids.iter().any(|id| name.contains(id)));
        let meta_matches = read_session_meta(&path)?.is_some_and(|meta| meta.belongs_to(thread_ids));
        if name_matches || meta_matches {
            files.push(path);
        }
    }
    Ok(files)
}

fn session_files() -> Result<Vec<PathBuf>, String> {
    let root = get_codex_home()
        .map_err(|error| error.to_string())?
        .join("sessions");
    let mut files = Vec::new();
    if root.exists() {
        collect_session_files(&root, &mut files)?;
    }
    Ok(files)
}

fn collect_session_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        if path.is_dir() {
            collect_session_files(&path, files)?;
        } else if is_rollout_file(&path) {
            files.push(path);
        }
    }
    Ok(())
}

fn is_rollout_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
}

struct SessionMeta {
    id: Option<String>,
    links: Vec<String>,
}

impl SessionMeta {
    fn belongs_to(&self, thread_ids: &HashSet<String>) -> bool {
        self.id
            .as_ref()
            .is_some_and(|id| thread_ids.contains(id))
            || self.links.iter().any(|id| thread_ids.contains(id))
    }
}

fn read_session_meta(path: &Path) -> Result<Option<SessionMeta>, String> {
    let reader = open_rollout_reader(path)?;
    for line in reader.lines() {
        let line = line.map_err(|error| error.to_string())?;
        if let Some(meta) = parse_session_meta(&line) {
            return Ok(Some(meta));
        }
    }
    Ok(None)
}

fn parse_session_meta(line: &str) -> Option<SessionMeta> {
    let value: Value = serde_json::from_str(line).ok()?;
    if value.get("type").and_then(Value::as_str) != Some("session_meta") {
        return None;
    }
    let payload = value.get("payload")?;
    let mut links = Vec::new();
    for key in ["session_id", "parent_thread_id"] {
        if let Some(id) = payload.get(key).and_then(Value::as_str) {
            links.push(id.to_string());
        }
    }
    Some(SessionMeta {
        id: payload
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string),
        links,
    })
}

fn rewrite_rollout_identity(
    path: &Path,
    thread_ids: &HashSet<String>,
    user_id: &str,
    account_id: &str,
) -> Result<bool, String> {
    let original = read_rollout_text(path)?;
    let mut changed = false;
    let mut rewritten = String::with_capacity(original.len());

    for line in original.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let newline = &line[trimmed.len()..];
        if let Some(next) = rewrite_session_meta_line(trimmed, thread_ids, user_id, account_id)? {
            rewritten.push_str(&next);
            rewritten.push_str(newline);
            changed = true;
        } else {
            rewritten.push_str(line);
        }
    }

    if changed {
        write_rollout_text(path, &rewritten)?;
    }
    Ok(changed)
}

fn rewrite_session_meta_line(
    line: &str,
    thread_ids: &HashSet<String>,
    user_id: &str,
    account_id: &str,
) -> Result<Option<String>, String> {
    let Some(meta) = parse_session_meta(line) else {
        return Ok(None);
    };
    if !meta.belongs_to(thread_ids) {
        return Ok(None);
    }

    let mut value: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
    let Some(payload) = value.get_mut("payload") else {
        return Ok(None);
    };
    payload["creator_user_id"] = Value::String(user_id.to_string());
    payload["creator_account_id"] = Value::String(account_id.to_string());
    serde_json::to_string(&value)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn open_rollout_reader(path: &Path) -> Result<Box<dyn BufRead>, String> {
    let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if path.extension().and_then(|ext| ext.to_str()) == Some("zst") {
        let decoder = zstd::stream::read::Decoder::new(file).map_err(|error| error.to_string())?;
        Ok(Box::new(BufReader::new(decoder)))
    } else {
        Ok(Box::new(BufReader::new(file)))
    }
}

fn read_rollout_text(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if path.extension().and_then(|ext| ext.to_str()) == Some("zst") {
        let mut decoder = zstd::stream::read::Decoder::new(file).map_err(|error| error.to_string())?;
        let mut text = String::new();
        std::io::Read::read_to_string(&mut decoder, &mut text).map_err(|error| error.to_string())?;
        Ok(text)
    } else {
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    }
}

fn write_rollout_text(path: &Path, text: &str) -> Result<(), String> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("Некорректное имя файла {}", path.display()))?;
    let temp = path.with_file_name(format!("{file_name}.switcher-tmp"));
    let backup = path.with_file_name(format!("{file_name}.switcher-bak"));
    if path.extension().and_then(|ext| ext.to_str()) == Some("zst") {
        let file = File::create(&temp).map_err(|error| error.to_string())?;
        let mut encoder = zstd::stream::write::Encoder::new(file, 0).map_err(|error| error.to_string())?;
        encoder
            .write_all(text.as_bytes())
            .map_err(|error| error.to_string())?;
        encoder.finish().map_err(|error| error.to_string())?;
    } else {
        fs::write(&temp, text).map_err(|error| error.to_string())?;
    }

    if backup.exists() {
        fs::remove_file(&backup).map_err(|error| error.to_string())?;
    }
    if path.exists() {
        fs::rename(path, &backup).map_err(|error| {
            let _ = fs::remove_file(&temp);
            format!("Не удалось заменить {}: {error}", path.display())
        })?;
    }
    if let Err(error) = fs::rename(&temp, path) {
        if backup.exists() {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temp);
        return Err(format!("Не удалось заменить {}: {error}", path.display()));
    }
    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }
    Ok(())
}
