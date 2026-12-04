const DEFAULT_CURSOR_IDLE_MS = 3000;
const MIN_CURSOR_IDLE_MS = 500;
const DEFAULT_APP_TITLE = "DSSI TV";

function parsePositiveMs(raw: string | undefined, fallback: number, min: number): number {
  if (!raw) return fallback;
  const parsed = Number.parseInt(raw.trim(), 10);
  if (!Number.isFinite(parsed) || parsed < min) {
    return fallback;
  }
  return parsed;
}

function parseTitle(raw: string | undefined, fallback: string): string {
  const trimmed = raw?.trim();
  return trimmed && trimmed.length > 0 ? trimmed : fallback;
}

export interface FrontendEnvConfig {
  readonly cursorIdleMs: number;
  readonly appTitle: string;
}

/**
 * Typed access to build-time `VITE_*` UI settings with safe defaults.
 * Non-secret UI configuration only — never store tokens or credentials in `VITE_*`.
 */
export const env: FrontendEnvConfig = Object.freeze({
  cursorIdleMs: parsePositiveMs(
    import.meta.env.VITE_CURSOR_IDLE_MS,
    DEFAULT_CURSOR_IDLE_MS,
    MIN_CURSOR_IDLE_MS,
  ),
  appTitle: parseTitle(import.meta.env.VITE_APP_TITLE, DEFAULT_APP_TITLE),
});
