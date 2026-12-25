import { useCallback, useEffect, useState } from "react";
import { invokeBackend } from "../lib/platform";
import { t, useLang } from "../lib/i18n";

interface GrokBotAccount {
  id: string;
  email: string | null;
  name: string | null;
  is_active: boolean;
}

interface GrokBotAccountList {
  accounts: GrokBotAccount[];
  app_running: boolean;
  secrets_found: boolean;
}

export function GrokBotPanel() {
  useLang();
  const [list, setList] = useState<GrokBotAccountList | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const next = await invokeBackend<GrokBotAccountList>("list_grok_bot_accounts");
      setList(next);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const handleSwitch = async (accountId: string) => {
    setBusyId(accountId);
    try {
      await invokeBackend("switch_grok_bot_account", { accountId });
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyId(null);
    }
  };

  const handleOpen = async () => {
    try {
      await invokeBackend("open_grok_bot_app");
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <section id="grok-bot-accounts" className="mt-8 rounded-2xl border border-gray-200 bg-white p-5 dark:border-gray-800 dark:bg-gray-900">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-sm font-medium uppercase tracking-wider text-gray-500 dark:text-gray-400">
            Grok Bot
          </h2>
          <p className="mt-2 max-w-2xl text-sm text-gray-600 dark:text-gray-300">
            {t("Аккаунты берутся из входа самого Grok Bot. Чтобы добавить ещё один, откройте Grok Bot, войдите во второй аккаунт и нажмите «Забрать аккаунты». Переключение работает только при закрытом Grok Bot.")}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => void handleOpen()}
            className="rounded-lg border border-gray-300 px-3 py-2 text-sm text-gray-800 hover:bg-gray-50 dark:border-gray-700 dark:text-gray-100 dark:hover:bg-gray-800"
          >
            {t("Открыть Grok Bot")}
          </button>
          <button
            type="button"
            onClick={() => void load()}
            disabled={loading}
            className="rounded-lg bg-gray-900 px-3 py-2 text-sm text-white hover:bg-gray-800 disabled:opacity-50 dark:bg-gray-100 dark:text-gray-900"
          >
            {loading ? t("Читаю...") : t("Забрать аккаунты")}
          </button>
        </div>
      </div>

      {list?.app_running && (
        <p className="mt-3 text-sm text-amber-700 dark:text-amber-300">
          {t("Grok Bot сейчас запущен. Переключить аккаунт можно после закрытия приложения.")}
        </p>
      )}
      {list && !list.secrets_found && (
        <p className="mt-3 text-sm text-gray-600 dark:text-gray-300">
          {t("Grok Bot ещё не сохранил вход. Откройте приложение и войдите.")}
        </p>
      )}
      {error && (
        <p className="mt-3 text-sm text-red-600 dark:text-red-300">{error}</p>
      )}

      <div className="mt-4 grid grid-cols-1 gap-3 md:grid-cols-2">
        {list?.accounts.map((account) => (
          <div
            key={account.id}
            className="rounded-xl border border-gray-200 p-4 dark:border-gray-700"
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <div className="font-medium text-gray-900 dark:text-gray-100">
                  {account.name || account.email || t("Аккаунт {id}", { id: account.id.slice(-8) })}
                </div>
                {account.email && account.name && account.name !== account.email && (
                  <div className="text-sm text-gray-500 dark:text-gray-400">{account.email}</div>
                )}
              </div>
              {account.is_active && (
                <span className="rounded-full bg-green-50 px-2 py-1 text-xs text-green-700 dark:bg-green-900/30 dark:text-green-300">
                  {t("Активный")}
                </span>
              )}
            </div>
            {!account.is_active && (
              <button
                type="button"
                onClick={() => void handleSwitch(account.id)}
                disabled={busyId !== null || list.app_running}
                className="mt-3 rounded-lg bg-gray-900 px-3 py-2 text-sm text-white hover:bg-gray-800 disabled:opacity-50 dark:bg-gray-100 dark:text-gray-900"
              >
                {busyId === account.id ? t("Переключаю...") : t("Переключить")}
              </button>
            )}
          </div>
        ))}
      </div>
    </section>
  );
}
