/** An access-token or usage error does not by itself prove a revoked saved login. */
import { t } from "./i18n.ts";
export function needsRelogin(error: string | null | undefined): boolean {
  if (!error) return false;
  return /refresh_token_(?:reused|expired|invalidated)|\binvalid_grant\b|missing refresh token|нет refresh token/i.test(error);
}

/** Use only messages emitted by the upstream token refresh and usage backends. */
export function formatUsageError(error: string): { title: string; message: string } {
  if (needsRelogin(error)) {
    return {
      title: t("Нужно обновить вход в Switcher"),
      message: t("Нажмите «Повторный вход» на этой карточке, чтобы обновить сохранённый вход. Другие приложения могут оставаться в системе."),
    };
  }
  if (/\b429\b|too many requests/i.test(error)) {
    return {
      title: t("Слишком много запросов, повторите позже"),
      message: t("Сервис лимитов ограничивает запросы. Сохранённый вход не обязательно недействителен."),
    };
  }
  if (/failed to parse usage response|не удалось разобрать ответ об использовании/i.test(error)) {
    return {
      title: t("Изменился формат данных об использовании"),
      message: t("Аккаунт может быть в системе, но Switcher не смог прочитать ответ об использовании."),
    };
  }
  if (/error sending request|operation timed out|connection refused|dns error|token refresh returned an invalid or expired id_token|refresh response did not include id_token|failed to parse token refresh response|обновление токена вернуло недействительный|не удалось разобрать ответ обновления токена|\b401\b/i.test(error)) {
    return {
      title: t("Не удалось проверить использование"),
      message: t("Запрос не удался, но это не доказывает, что сохранённый вход недействителен. Сначала повторите проверку."),
    };
  }
  return { title: t("Данные об использовании недоступны"), message: error };
}
