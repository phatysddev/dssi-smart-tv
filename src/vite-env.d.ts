/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_CURSOR_IDLE_MS?: string;
  readonly VITE_APP_TITLE?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
