use crate::grok_bot::{
    list_grok_bot_accounts as read_grok_bot_accounts, open_grok_bot_app as launch_grok_bot_app,
    switch_grok_bot_account as apply_grok_bot_switch, GrokBotAccountList,
};

#[tauri::command]
pub async fn list_grok_bot_accounts() -> Result<GrokBotAccountList, String> {
    read_grok_bot_accounts().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn switch_grok_bot_account(account_id: String) -> Result<(), String> {
    apply_grok_bot_switch(&account_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn open_grok_bot_app() -> Result<(), String> {
    launch_grok_bot_app().map_err(|error| error.to_string())
}
