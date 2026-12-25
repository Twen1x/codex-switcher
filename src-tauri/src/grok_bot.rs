//! Read and switch Grok Bot desktop accounts stored in sand-secrets.json.
//!
//! Tokens stay encrypted. Only the account profile is decrypted, and only to
//! show the email and display name.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use serde_json::{json, Value};

const SECRETS_FILE: &str = "sand-secrets.json";
const LOCAL_STATE_FILE: &str = "Local State";
const ACCOUNTS_KEY: &str = "cursor-accounts";
const ACCESS_KEY: &str = "cursor-access-token";
const REFRESH_KEY: &str = "cursor-refresh-token";
const TEAM_KEY: &str = "cursor-selected-team-id";
const PROFILE_KEY: &str = "cursor-account-profile";
const APP_EXE_NAME: &str = "Grok Bot.exe";

#[derive(Debug, Clone, Serialize)]
pub struct GrokBotAccount {
    pub id: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GrokBotAccountList {
    pub accounts: Vec<GrokBotAccount>,
    pub app_running: bool,
    pub secrets_found: bool,
}

pub fn grok_bot_data_dir() -> Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| anyhow!("Не найден каталог APPDATA"))?;
    Ok(PathBuf::from(appdata).join("Grok Bot"))
}

pub fn grok_bot_exe_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let path = PathBuf::from(local)
        .join("Programs")
        .join("Grok Bot")
        .join(APP_EXE_NAME);
    path.is_file().then_some(path)
}

pub fn grok_bot_is_running() -> Result<bool> {
    #[cfg(windows)]
    {
        let processes = crate::commands::windows_native::processes_named(&[APP_EXE_NAME])
            .context("Не удалось проверить, запущен ли Grok Bot")?;
        return Ok(!processes.is_empty());
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

pub fn list_grok_bot_accounts() -> Result<GrokBotAccountList> {
    let dir = grok_bot_data_dir()?;
    let secrets_path = dir.join(SECRETS_FILE);
    if !secrets_path.is_file() {
        return Ok(GrokBotAccountList {
            accounts: Vec::new(),
            app_running: grok_bot_is_running()?,
            secrets_found: false,
        });
    }

    let root = read_json(&secrets_path)?;
    let record = parse_accounts_record(&root)?;
    let key = windows_oscrypt_key(&dir.join(LOCAL_STATE_FILE)).ok();
    let active = record
        .get("active")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut accounts = Vec::new();
    if let Some(map) = record.get("accounts").and_then(Value::as_object) {
        for (id, entry) in map {
            if !is_account_id(id) {
                continue;
            }
            let Some(entry) = entry.as_object() else {
                continue;
            };
            if entry.get(ACCESS_KEY).and_then(Value::as_str).is_none()
                || entry.get(REFRESH_KEY).and_then(Value::as_str).is_none()
            {
                continue;
            }
            let profile = entry
                .get(PROFILE_KEY)
                .and_then(Value::as_str)
                .and_then(|blob| key.as_ref().and_then(|key| decrypt_profile(blob, key).ok()));
            accounts.push(GrokBotAccount {
                id: id.clone(),
                email: profile.as_ref().and_then(|profile| profile.email.clone()),
                name: profile.as_ref().and_then(|profile| profile.name.clone()),
                is_active: active.as_deref() == Some(id.as_str()),
            });
        }
    }
    accounts.sort_by(|left, right| {
        right
            .is_active
            .cmp(&left.is_active)
            .then_with(|| left.email.cmp(&right.email))
            .then_with(|| left.id.cmp(&right.id))
    });

    Ok(GrokBotAccountList {
        accounts,
        app_running: grok_bot_is_running()?,
        secrets_found: true,
    })
}

pub fn switch_grok_bot_account(account_id: &str) -> Result<()> {
    if !is_account_id(account_id) {
        bail!("Некорректный идентификатор аккаунта Grok Bot");
    }
    if grok_bot_is_running()? {
        bail!("Нельзя переключить аккаунт Grok Bot, пока приложение запущено. Закройте Grok Bot и повторите.");
    }

    let dir = grok_bot_data_dir()?;
    let secrets_path = dir.join(SECRETS_FILE);
    if !secrets_path.is_file() {
        bail!("Grok Bot ещё не сохранил вход на этом компьютере");
    }

    let mut root = read_json(&secrets_path)?;
    let mut record = parse_accounts_record(&root)?;
    let accounts = record
        .get_mut("accounts")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| anyhow!("В файле Grok Bot нет списка аккаунтов"))?;
    let entry = accounts
        .get(account_id)
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("Этот аккаунт Grok Bot не сохранён"))?;
    if entry.get(ACCESS_KEY).and_then(Value::as_str).is_none()
        || entry.get(REFRESH_KEY).and_then(Value::as_str).is_none()
    {
        bail!("У выбранного аккаунта Grok Bot нет сохранённого входа");
    }

    record["active"] = json!(account_id);
    let encoded = serde_json::to_string(&record).context("Не удалось записать список аккаунтов Grok Bot")?;
    let object = root
        .as_object_mut()
        .ok_or_else(|| anyhow!("Файл входа Grok Bot повреждён"))?;
    object.insert(ACCOUNTS_KEY.to_string(), Value::String(encoded));
    // Top-level tokens would be migrated back onto the previous account at startup.
    object.remove(ACCESS_KEY);
    object.remove(REFRESH_KEY);
    object.remove(TEAM_KEY);

    write_json_atomic(&secrets_path, &root)?;
    Ok(())
}

pub fn open_grok_bot_app() -> Result<()> {
    let path = grok_bot_exe_path().ok_or_else(|| anyhow!("Grok Bot не установлен"))?;
    std::process::Command::new(&path)
        .spawn()
        .with_context(|| format!("Не удалось открыть {}", path.display()))?;
    Ok(())
}

struct Profile {
    email: Option<String>,
    name: Option<String>,
}

fn read_json(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path).with_context(|| format!("Не удалось прочитать {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("Не удалось разобрать {}", path.display()))
}

fn parse_accounts_record(root: &Value) -> Result<Value> {
    let raw = root
        .get(ACCOUNTS_KEY)
        .ok_or_else(|| anyhow!("В файле Grok Bot нет сохранённых аккаунтов"))?;
    if let Some(text) = raw.as_str() {
        return serde_json::from_str(text).context("Список аккаунтов Grok Bot повреждён");
    }
    if raw.is_object() {
        return Ok(raw.clone());
    }
    bail!("Список аккаунтов Grok Bot записан в неизвестном виде")
}

fn is_account_id(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn decrypt_profile(blob: &str, key: &[u8; 32]) -> Result<Profile> {
    let plain = decrypt_windows_v10(blob, key)?;
    let value: Value = serde_json::from_str(&plain).context("Профиль аккаунта Grok Bot повреждён")?;
    Ok(Profile {
        email: value
            .get("email")
            .and_then(Value::as_str)
            .filter(|email| !email.is_empty())
            .map(str::to_string),
        name: value
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_string),
    })
}

fn decrypt_windows_v10(blob_b64: &str, key: &[u8; 32]) -> Result<String> {
    use aes_gcm::aead::{Aead, KeyInit};
    use aes_gcm::{Aes256Gcm, Nonce};

    let raw = STANDARD
        .decode(blob_b64)
        .context("Зашифрованное поле Grok Bot не является base64")?;
    if raw.len() < 3 + 12 + 16 || &raw[..3] != b"v10" {
        bail!("Зашифрованное поле Grok Bot имеет неизвестный формат");
    }
    let cipher = Aes256Gcm::new_from_slice(key).context("Ключ Grok Bot имеет неверную длину")?;
    let nonce = Nonce::from_slice(&raw[3..15]);
    let plain = cipher
        .decrypt(nonce, &raw[15..])
        .map_err(|_| anyhow!("Не удалось расшифровать профиль Grok Bot"))?;
    String::from_utf8(plain).context("Профиль Grok Bot не является текстом")
}

fn windows_oscrypt_key(local_state: &Path) -> Result<[u8; 32]> {
    let root = read_json(local_state)?;
    let encoded = root
        .pointer("/os_crypt/encrypted_key")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("В Local State нет ключа Grok Bot"))?;
    let wrapped = STANDARD
        .decode(encoded)
        .context("Ключ Grok Bot не является base64")?;
    if wrapped.len() <= 5 || &wrapped[..5] != b"DPAPI" {
        bail!("Ключ Grok Bot записан не через DPAPI");
    }
    let plain = dpapi_unprotect(&wrapped[5..])?;
    plain
        .try_into()
        .map_err(|_| anyhow!("Ключ Grok Bot имеет неверную длину"))
}

#[cfg(windows)]
fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    let mut input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &mut input,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        bail!("Windows не смог открыть ключ Grok Bot для текущего пользователя");
    }
    let bytes = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe {
        LocalFree(output.pbData as _);
    }
    Ok(bytes)
}

#[cfg(not(windows))]
fn dpapi_unprotect(_data: &[u8]) -> Result<Vec<u8>> {
    bail!("Переключение Grok Bot сделано для Windows")
}

fn write_json_atomic(path: &Path, value: &Value) -> Result<()> {
    let text = serde_json::to_string_pretty(value).context("Не удалось подготовить файл входа Grok Bot")?;
    let tmp = path.with_extension("json.switcher-tmp");
    let bak = path.with_extension("json.switcher-bak");
    fs::write(&tmp, text).with_context(|| format!("Не удалось записать {}", tmp.display()))?;
    if bak.exists() {
        fs::remove_file(&bak).ok();
    }
    if path.exists() {
        fs::rename(path, &bak).with_context(|| format!("Не удалось сохранить копию {}", path.display()))?;
    }
    if let Err(error) = fs::rename(&tmp, path) {
        if bak.exists() {
            let _ = fs::rename(&bak, path);
        }
        return Err(error).with_context(|| format!("Не удалось заменить {}", path.display()));
    }
    if bak.exists() {
        fs::remove_file(&bak).ok();
    }
    Ok(())
}
