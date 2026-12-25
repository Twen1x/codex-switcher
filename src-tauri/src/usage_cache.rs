//! Last successful usage snapshots, stored without credentials.

use std::collections::HashMap;
use std::fs;
use std::sync::{LazyLock, Mutex};

use chrono::Utc;

use crate::auth::get_config_dir;
use crate::types::UsageInfo;

static CACHE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn cache_path() -> Result<std::path::PathBuf, String> {
    Ok(get_config_dir()
        .map_err(|error| error.to_string())?
        .join("usage-cache.json"))
}

fn read_cache() -> HashMap<String, UsageInfo> {
    let Ok(path) = cache_path() else {
        return HashMap::new();
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

fn write_cache(cache: &HashMap<String, UsageInfo>) {
    let Ok(path) = cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let Ok(contents) = serde_json::to_string_pretty(cache) else {
        return;
    };
    let temp = path.with_extension("json.tmp");
    if let Err(error) = fs::write(&temp, contents) {
        eprintln!("[Usage] Failed to save usage cache: {error}");
        return;
    }
    if path.exists() {
        let backup = path.with_extension("json.bak");
        let _ = fs::remove_file(&backup);
        if fs::rename(&path, &backup).is_err() {
            let _ = fs::remove_file(&temp);
            return;
        }
        if fs::rename(&temp, &path).is_err() {
            let _ = fs::rename(&backup, &path);
            let _ = fs::remove_file(&temp);
            return;
        }
        let _ = fs::remove_file(&backup);
        return;
    }
    if let Err(error) = fs::rename(&temp, &path) {
        eprintln!("[Usage] Failed to save usage cache: {error}");
        let _ = fs::remove_file(&temp);
    }
}

pub fn remember_usage(usage: &UsageInfo) {
    if usage.error.is_some() || !usage.has_limits() {
        return;
    }

    let Ok(_guard) = CACHE_LOCK.lock() else {
        return;
    };
    let mut cache = read_cache();
    let mut stored = usage.clone();
    stored.error = None;
    if stored.fetched_at.is_none() {
        stored.fetched_at = Some(Utc::now().timestamp());
    }
    cache.insert(stored.account_id.clone(), stored);
    write_cache(&cache);
}

pub fn cached_usage(account_id: &str) -> Option<UsageInfo> {
    let Ok(_guard) = CACHE_LOCK.lock() else {
        return None;
    };
    read_cache().remove(account_id)
}

pub fn list_cached_usage() -> Vec<UsageInfo> {
    let Ok(_guard) = CACHE_LOCK.lock() else {
        return Vec::new();
    };
    read_cache().into_values().collect()
}

pub fn forget_usage(account_id: &str) {
    let Ok(_guard) = CACHE_LOCK.lock() else {
        return;
    };
    let mut cache = read_cache();
    if cache.remove(account_id).is_some() {
        write_cache(&cache);
    }
}

/// Keep the last saved limits visible when a fresh check fails.
pub fn with_cached_fallback(account_id: &str, error: String) -> UsageInfo {
    if let Some(mut cached) = cached_usage(account_id) {
        cached.error = Some(error);
        cached
    } else {
        UsageInfo::error(account_id.to_string(), error)
    }
}

pub fn settle_usage(account_id: &str, usage: UsageInfo) -> UsageInfo {
    if usage.error.is_none() && usage.has_limits() {
        let mut stored = usage;
        stored.fetched_at = Some(Utc::now().timestamp());
        remember_usage(&stored);
        stored
    } else if let Some(error) = usage.error.clone() {
        with_cached_fallback(account_id, error)
    } else {
        usage
    }
}
