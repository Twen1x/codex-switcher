import { useCallback, useState } from "react";
import type { CodexProcessInfo } from "../types";
import { invokeBackend } from "../lib/platform";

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
        showToast("Не удалось подтвердить закрытие Codex. Переключение аккаунта и повторное открытие пропущены.", true);
      } else if (result.targeted_count === 0) {
        showToast("Запущенные процессы Codex не найдены.");
      } else if (remainingCount === 0) {
        showToast(
          `${forceClose ? "Принудительно закрыто" : "Закрыто"} процессов Codex: ${processCount}.`
        );
      } else if (closedCount > 0) {
        showToast(
          `${forceClose ? "Принудительно закрыто" : "Закрыто"} ${closedCount}/${processCount} процессов Codex. Ещё запущено: ${remainingCount}.`,
          true
        );
      } else {
        showToast(
          `Не удалось ${forceClose ? "принудительно закрыть" : "закрыть"} процессы Codex: ${remainingCount}.`,
          true
        );
      }

      return { processInfo: latestProcessInfo, reopenToken: result.reopen_token ?? null };
    } catch (err) {
      console.error("Failed to close Codex processes:", err);
      if (requireAllDesktops) throw err;
      showToast(`Не удалось закрыть Codex: ${formatError(err)}`, true);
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
