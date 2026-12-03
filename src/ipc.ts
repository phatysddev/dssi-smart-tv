import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export type AppId = "youtube" | "netflix";

export interface AudioSink {
  id: string;
  name: string;
  short: string;
  isDefault: boolean;
}

export interface AudioStatus {
  volume: number;
  muted: boolean;
  sinks: AudioSink[];
}

export interface AppStateChangedPayload {
  activeApp: AppId | null;
}

export const APP_STATE_CHANGED_EVENT = "app-state-changed";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function launchApp(appId: AppId): Promise<void> {
  await invoke<void>("launch_app", { appId });
}

export async function closeActiveApp(): Promise<void> {
  await invoke<void>("close_active_app");
}

export async function getActiveApp(): Promise<AppId | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<AppId | null>("get_active_app");
}

export async function getAudioStatus(): Promise<AudioStatus> {
  return invoke<AudioStatus>("get_audio_status");
}

export async function setVolume(volume: number): Promise<void> {
  const clamped = Math.max(0, Math.min(100, Math.round(volume)));
  await invoke<void>("set_volume", { volume: clamped });
}

export async function setMute(muted: boolean): Promise<void> {
  await invoke<void>("set_mute", { muted });
}

export async function setAudioSink(sinkId: string): Promise<void> {
  await invoke<void>("set_audio_sink", { sinkId });
}

export async function quitLauncher(): Promise<void> {
  await invoke<void>("quit_launcher");
}

export async function setWindowCursorVisible(visible: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  try {
    await getCurrentWindow().setCursorVisible(visible);
  } catch {
    // CSS cursor hiding remains active as fallback
  }
}

export async function onAppStateChanged(
  handler: (payload: AppStateChangedPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<AppStateChangedPayload>(APP_STATE_CHANGED_EVENT, (event) => {
    handler(event.payload);
  });
}
