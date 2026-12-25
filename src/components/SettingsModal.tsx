import { useCallback, useEffect, useRef, useState } from "react";
import type { DesktopReopenPreference } from "../lib/desktopReopen";
import type { CodexClosePreference } from "../lib/codexClosePreference";
import { invokeBackend, isTauriRuntime } from "../lib/platform";
import type { DockDisplayMode } from "../types";
import { t, useLang } from "../lib/i18n";

type TrayDisplayMode = "icon_and_session" | "active_usage_text" | "hidden";
interface DisplaySettings {
  tray_display_mode: TrayDisplayMode;
  dock_display_mode: DockDisplayMode | null;
}

interface SettingsModalProps {
  reopenPreference: DesktopReopenPreference;
  onReopenPreferenceChange: (value: DesktopReopenPreference) => void;
  closePreference: CodexClosePreference;
  onClosePreferenceChange: (value: CodexClosePreference) => void;
  autoResumeSessions: boolean;
  onAutoResumeSessionsChange: (value: boolean) => void;
  autoSwitchEnabled: boolean;
  onAutoSwitchEnabledChange: (value: boolean) => void;
  onClose: () => void;
}

export function SettingsModal({
  reopenPreference,
  onReopenPreferenceChange,
  closePreference,
  onClosePreferenceChange,
  autoResumeSessions,
  onAutoResumeSessionsChange,
  autoSwitchEnabled,
  onAutoSwitchEnabledChange,
  onClose,
}: SettingsModalProps) {
  useLang();
  const [displaySettings, setDisplaySettings] = useState<DisplaySettings | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const requestId = useRef(0);
  const desktop = isTauriRuntime();

  const loadDisplaySettings = useCallback(async () => {
    const currentRequest = ++requestId.current;
    try {
      const settings = await invokeBackend<DisplaySettings>("get_display_settings");
      if (currentRequest === requestId.current) {
        setDisplaySettings(settings);
        setError(null);
      }
    } catch (err) {
      if (currentRequest === requestId.current) setError(String(err));
    }
  }, []);

  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void import("@tauri-apps/api/event").then(async ({ listen }) => {
      const stop = await listen("app-settings-changed", () => {
        void loadDisplaySettings();
      });
      if (disposed) stop();
      else {
        unlisten = stop;
        void loadDisplaySettings();
      }
    }).catch((err) => {
      if (!disposed) setError(String(err));
    });
    return () => {
      disposed = true;
      requestId.current += 1;
      unlisten?.();
    };
  }, [desktop, loadDisplaySettings]);

  const changeDisplaySetting = async (command: string, mode: string) => {
    setSaving(true);
    setError(null);
    try {
      await invokeBackend(command, { mode });
      // Changing tray visibility can also adjust the Dock mode, and vice versa.
      await loadDisplaySettings();
    } catch (err) {
      requestId.current += 1;
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const selectClassName = "w-full rounded-lg border border-gray-300 dark:border-gray-700 bg-white dark:bg-gray-800 px-3 py-2 text-sm text-gray-900 dark:text-gray-100 disabled:opacity-50";

  return (
    <div className="fixed inset-0 bg-black/40 flex items-center justify-center z-50">
      <div role="dialog" aria-modal="true" aria-labelledby="settings-title" className="bg-white dark:bg-gray-900 border border-gray-200 dark:border-gray-700 rounded-2xl w-full max-w-md mx-4 shadow-xl">
        <div className="p-5 border-b border-gray-100 dark:border-gray-800">
          <h2 id="settings-title" className="text-lg font-semibold text-gray-900 dark:text-gray-100">{t("Настройки")}</h2>
        </div>
        <div className="p-5 space-y-3 max-h-[65vh] overflow-y-auto">
          {desktop && (
            <>
              {displaySettings ? (
                <>
                  <label htmlFor="tray-display-mode" className="block text-sm font-medium text-gray-900 dark:text-gray-100">{t("Трей")}</label>
                  <select
                    id="tray-display-mode"
                    value={displaySettings.tray_display_mode}
                    disabled={saving}
                    onChange={(event) => void changeDisplaySetting("set_tray_display_mode", event.target.value)}
                    className={selectClassName}
                  >
                    <option value="icon_and_session">{t("Значок + сессия")}</option>
                    <option value="active_usage_text">{t("Часовой + недельный")}</option>
                    <option value="hidden">{t("Скрыт")}</option>
                  </select>
                  {displaySettings.dock_display_mode !== null && (
                    <>
                      <label htmlFor="dock-display-mode" className="block text-sm font-medium text-gray-900 dark:text-gray-100">{t("Значок Dock")}</label>
                      <select
                        id="dock-display-mode"
                        value={displaySettings.dock_display_mode}
                        disabled={saving}
                        onChange={(event) => void changeDisplaySetting("set_dock_display_mode", event.target.value)}
                        className={selectClassName}
                      >
                        <option value="show_in_dock">{t("Показывать в Dock")}</option>
                        <option value="menu_bar_only">{t("Только строка меню")}</option>
                      </select>
                      <p className="text-xs text-gray-500 dark:text-gray-400">{t("Хотя бы один значок Dock или трея остаётся видимым, чтобы можно было снова открыть Codex Switcher.")}</p>
                    </>
                  )}
                </>
              ) : !error && <p className="text-sm text-gray-500 dark:text-gray-400">{t("Загрузка настроек отображения...")}</p>}
              {error && <p role="alert" className="text-sm text-red-600 dark:text-red-300">{t("Не удалось обновить настройки отображения: {error}", { error })}</p>}
              <div className="border-t border-gray-100 dark:border-gray-800" />
            </>
          )}
          <label htmlFor="codex-close-preference" className="block text-sm font-medium text-gray-900 dark:text-gray-100">
            {t("Способ закрытия Codex")}
          </label>
          <select id="codex-close-preference" value={closePreference} onChange={(event) => onClosePreferenceChange(event.target.value as CodexClosePreference)} className={selectClassName}>
            <option value="ask">{t("Спрашивать каждый раз")}</option>
            <option value="graceful">{t("Обычное закрытие")}</option>
            <option value="force">{t("Принудительное закрытие")}</option>
          </select>
          <p className="text-sm text-gray-500 dark:text-gray-400">
            {t("Обычное закрытие даёт Codex завершить очистку. Принудительное закрытие останавливает его сразу, несохранённая работа может пропасть.")}
          </p>
          <label htmlFor="desktop-reopen-preference" className="block text-sm font-medium text-gray-900 dark:text-gray-100">
            {t("Снова открывать Codex после закрытия")}
          </label>
          <select id="desktop-reopen-preference" value={reopenPreference} onChange={(event) => onReopenPreferenceChange(event.target.value as DesktopReopenPreference)} className={selectClassName}>
            <option value="ask">{t("Спрашивать каждый раз")}</option>
            <option value="always">{t("Снова открывать приложение")}</option>
            <option value="never">{t("Оставлять закрытым")}</option>
          </select>
          <p className="text-sm text-gray-500 dark:text-gray-400">
            {t("Действует для найденных приложений Codex на macOS и Windows. При переключении аккаунта приложение открывается после успешного переключения.")}
          </p>
          <label className="flex items-center gap-2 text-sm font-medium text-gray-900 dark:text-gray-100">
            <input
              type="checkbox"
              checked={autoResumeSessions}
              onChange={(event) => onAutoResumeSessionsChange(event.target.checked)}
              className="h-4 w-4 accent-orange-600"
            />
            {t("Автоматически продолжать прерванные диалоги после переключения")}
          </label>
          <p className="text-sm text-gray-500 dark:text-gray-400">
            {t("Если включено повторное открытие приложения, после переключения продолжать недавние диалоги, остановленные из-за лимита. На macOS и Windows также продолжать чаты, прерванные перезапуском. Завершённые чаты и чаты, ожидающие ввода, не трогаются. Switcher проверяет, что каждое продолжение началось.")}
          </p>
          <label className="flex items-start gap-2 text-sm font-medium text-gray-900 dark:text-gray-100">
            <input type="checkbox" checked={autoSwitchEnabled} onChange={(event) => onAutoSwitchEnabledChange(event.target.checked)} disabled={!desktop} className="mt-0.5 h-4 w-4 shrink-0 accent-orange-600" />
            {t("Автопереключение, когда у активного аккаунта закончился лимит")}
          </label>
          <p className="text-sm text-gray-500 dark:text-gray-400">
            {t("Пока Switcher запущен, раз в минуту проверять лимит и брать следующий сохранённый аккаунт ChatGPT с подтверждённым запасом. Если запущены только поддерживаемые сессии приложения, автоматически закрывать и снова открывать Codex (даже если ручное повторное открытие выключено) и продолжать прерванные диалоги, если это включено выше. Используется обычное закрытие, если выше не выбрано принудительное; несохранённая работа может пропасть. Расширения Codex в VS Code и Antigravity тоже прерываются после переключения. Пауза пять минут после переключения или ошибки.")}
          </p>
        </div>
        <div className="flex justify-end p-5 border-t border-gray-100 dark:border-gray-800">
          <button onClick={onClose} disabled={saving} className="px-4 py-2 text-sm font-medium rounded-lg bg-gray-100 dark:bg-gray-800 hover:bg-gray-200 dark:hover:bg-gray-700 text-gray-700 dark:text-gray-200 disabled:opacity-50">{t("Готово")}</button>
        </div>
      </div>
    </div>
  );
}
