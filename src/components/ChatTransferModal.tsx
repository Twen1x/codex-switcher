import { useEffect, useMemo, useState } from "react";

import type { AccountInfo } from "../types";
import { invokeBackend } from "../lib/platform";
import { dateLocale, t, useLang } from "../lib/i18n";

interface CodexChat {
  id: string;
  title: string;
  cwd: string | null;
  updated_at: number | null;
  creator_account_id: string | null;
  account_id: string | null;
  account_label: string | null;
}

interface ChatTransferResult {
  thread_id: string;
  updated_threads: number;
  updated_files: number;
  target_label: string;
}

interface ChatTransferModalProps {
  isOpen: boolean;
  accounts: AccountInfo[];
  codexRunning: boolean;
  onClose: () => void;
}

function formatUpdatedAt(timestamp: number | null): string {
  if (!timestamp) return "";
  return new Intl.DateTimeFormat(dateLocale(), {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(timestamp * 1000));
}

function cleanCwd(cwd: string | null): string {
  if (!cwd) return "";
  return cwd.replace(/^\\\\\?\\/, "");
}

export function ChatTransferModal({
  isOpen,
  accounts,
  codexRunning,
  onClose,
}: ChatTransferModalProps) {
  useLang();
  const [chats, setChats] = useState<CodexChat[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [targetAccountId, setTargetAccountId] = useState("");
  const [transferring, setTransferring] = useState(false);
  const [result, setResult] = useState<string | null>(null);

  const chatAccounts = useMemo(
    () => accounts.filter((account) => account.auth_mode === "chat_g_p_t"),
    [accounts]
  );

  useEffect(() => {
    if (!isOpen) return;
    setError(null);
    setResult(null);
    setSelectedId(null);
    setLoading(true);
    void invokeBackend<CodexChat[]>("list_codex_chats")
      .then((items) => setChats(items))
      .catch((err) => setError(err instanceof Error ? err.message : String(err)))
      .finally(() => setLoading(false));
  }, [isOpen]);

  const selected = chats.find((chat) => chat.id === selectedId) ?? null;
  const targetOptions = useMemo(
    () => chatAccounts.filter((account) => account.id !== selected?.account_id),
    [chatAccounts, selected?.account_id]
  );

  useEffect(() => {
    if (!selected) {
      setTargetAccountId("");
      return;
    }
    setTargetAccountId((current) =>
      targetOptions.some((account) => account.id === current)
        ? current
        : (targetOptions[0]?.id ?? "")
    );
  }, [selected, targetOptions]);

  if (!isOpen) return null;

  const handleTransfer = async () => {
    if (!selected || !targetAccountId) return;
    setTransferring(true);
    setError(null);
    setResult(null);
    try {
      const transferred = await invokeBackend<ChatTransferResult>("transfer_codex_chat", {
        threadId: selected.id,
        targetAccountId,
      });
      setResult(
        t("Чат перенесён на {target}. Обновлено записей: {threads}, файлов: {files}.", { target: transferred.target_label, threads: transferred.updated_threads, files: transferred.updated_files })
      );
      const items = await invokeBackend<CodexChat[]>("list_codex_chats");
      setChats(items);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setTransferring(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4">
      <div className="flex max-h-[85vh] w-full max-w-2xl flex-col rounded-2xl bg-white p-5 shadow-xl dark:bg-gray-900">
        <div className="mb-3 flex items-start justify-between gap-3">
          <div>
            <h2 className="text-lg font-semibold text-gray-900 dark:text-gray-100">{t("Перенос чата Codex")}</h2>
            <p className="mt-1 text-sm text-gray-500 dark:text-gray-400">
              {t("Переносится локальный чат Codex. Чаты сайта ChatGPT сюда не входят.")}
            </p>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg px-2 py-1 text-sm text-gray-500 hover:bg-gray-100 dark:hover:bg-gray-800"
          >
            {t("Закрыть")}
          </button>
        </div>

        {codexRunning && (
          <div className="mb-3 rounded-lg bg-amber-50 px-3 py-2 text-sm text-amber-800 dark:bg-amber-900/20 dark:text-amber-200">
            {t("Codex сейчас запущен. Список можно смотреть, а перенос станет доступен после закрытия Codex.")}
          </div>
        )}

        <div className="min-h-0 flex-1 overflow-y-auto rounded-xl border border-gray-200 dark:border-gray-700">
          {loading ? (
            <div className="px-3 py-6 text-sm text-gray-500">{t("Загрузка чатов...")}</div>
          ) : chats.length === 0 ? (
            <div className="px-3 py-6 text-sm text-gray-500">{t("Локальные чаты Codex не найдены")}</div>
          ) : (
            chats.map((chat) => (
              <button
                key={chat.id}
                onClick={() => setSelectedId(chat.id)}
                className={`block w-full border-b border-gray-100 px-3 py-2 text-left last:border-b-0 dark:border-gray-800 ${
                  selectedId === chat.id
                    ? "bg-gray-100 dark:bg-gray-800"
                    : "hover:bg-gray-50 dark:hover:bg-gray-800/60"
                }`}
              >
                <div className="text-sm font-medium text-gray-900 dark:text-gray-100">{chat.title}</div>
                <div className="mt-0.5 text-xs text-gray-500 dark:text-gray-400">
                  {chat.account_label ?? t("Аккаунт не из Switcher")}
                  {chat.updated_at ? ` · ${formatUpdatedAt(chat.updated_at)}` : ""}
                  {chat.cwd ? ` · ${cleanCwd(chat.cwd)}` : ""}
                </div>
              </button>
            ))
          )}
        </div>

        <div className="mt-3 flex flex-wrap items-center gap-2">
          <select
            value={targetAccountId}
            onChange={(event) => setTargetAccountId(event.target.value)}
            disabled={!selected || targetOptions.length === 0}
            className="h-10 min-w-56 flex-1 rounded-lg border border-gray-300 bg-white px-3 text-sm dark:border-gray-600 dark:bg-gray-800"
          >
            {targetOptions.length === 0 ? (
              <option value="">{t("Нет другого аккаунта")}</option>
            ) : (
              targetOptions.map((account) => (
                <option key={account.id} value={account.id}>
                  {account.email ?? account.name}
                </option>
              ))
            )}
          </select>
          <button
            onClick={() => void handleTransfer()}
            disabled={!selected || !targetAccountId || transferring || codexRunning}
            className="h-10 rounded-lg bg-gray-900 px-4 text-sm font-medium text-white disabled:opacity-50 dark:bg-black"
          >
            {transferring ? t("Перенос...") : t("Перенести")}
          </button>
        </div>

        {error && <div className="mt-3 text-sm text-red-600 dark:text-red-400">{error}</div>}
        {result && <div className="mt-3 text-sm text-emerald-700 dark:text-emerald-300">{result}</div>}
      </div>
    </div>
  );
}
