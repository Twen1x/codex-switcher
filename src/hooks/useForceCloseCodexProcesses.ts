import { useCallback, useState } from "react";
import type { CodexProcessInfo } from "../types";
import { invokeBackend } from "../lib/platform";
import { t } from "../lib/i18n";

interface KillCodexProcessesResult {
  targeted_count: number;
  killed_pids: number[];
  failed_pids: number[];
  reopen_token?: string | null;
}

interface UseForceCloseCodexProcessesOptions {
  processCount: number;
  checkProcesses: () => Promise<CodexProcessInfo | null>;
  showToast: (message: string, isError?: boolean) => void;
  formatError: (err: unknown) => string;
}

export function useForceCloseCodexProcesses({
  processCount,
  checkProcesses,
  showToast,
  formatError,
}: UseForceCloseCodexProcessesOptions) {
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [isForceClosing, setIsForceClosing] = useState(false);

  const closeCodexProcesses = useCallback(async (
    reopenDesktop = false,
    forceClose = false,
    requireAllDesktops = false,
  ) => {
    try {
      setIsForceClosing(true);

      const result = await invokeBackend<KillCodexProcessesResult>(
        "kill_codex_processes",
        { reopenDesktop, forceClose, ...(requireAllDesktops ? { requireAllDesktops: true } : {}) }
      );
      const latestProcessInfo = await checkProcesses();
      const remainingCount = latestProcessInfo?.count ?? processCount;
      const closedCount = Math.max(0, processCount - remainingCount);

      if (!latestProcessInfo) {
        showToast(t("Не удалось подтвердить закрытие Codex. Переключение аккаунта и повторное открытие пропущены."), true);
      } else if (result.targeted_count === 0) {
        showToast(t("Запущенные процессы Codex не найдены."));
      } else if (remainingCount === 0) {
        showToast(
          forceClose
            ? t("Принудительно закрыто процессов Codex: {count}.", { count: processCount })
            : t("Закрыто процессов Codex: {count}.", { count: processCount })
        );
      } else if (closedCount > 0) {
        showToast(
          forceClose
            ? t("Принудительно закрыто {closed}/{total} процессов Codex. Ещё запущено: {remaining}.", { closed: closedCount, total: processCount, remaining: remainingCount })
            : t("Закрыто {closed}/{total} процессов Codex. Ещё запущено: {remaining}.", { closed: closedCount, total: processCount, remaining: remainingCount }),
          true
        );
      } else {
        showToast(
          forceClose
            ? t("Не удалось принудительно закрыть процессы Codex: {count}.", { count: remainingCount })
            : t("Не удалось закрыть процессы Codex: {count}.", { count: remainingCount }),
          true
        );
      }

      return { processInfo: latestProcessInfo, reopenToken: result.reopen_token ?? null };
    } catch (err) {
      console.error("Failed to close Codex processes:", err);
      if (requireAllDesktops) throw err;
      showToast(t("Не удалось закрыть Codex: {error}", { error: formatError(err) }), true);
      return null;
    } finally {
      setConfirmOpen(false);
      setIsForceClosing(false);
    }
  }, [checkProcesses, formatError, processCount, showToast]);

  return {
    forceCloseConfirmOpen: confirmOpen,
    setForceCloseConfirmOpen: setConfirmOpen,
    isForceClosingCodex: isForceClosing,
    closeCodexProcesses,
  };
}
