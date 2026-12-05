import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AppId,
  AppStateChangedPayload,
  AudioStatus,
  BluetoothStatus,
  GameControllerSpec,
  GameInputPayload,
  GameManifest,
  GamePlayersPayload,
  GameSessionInfo,
  OsdHudPayload,
  OverlaySettingsChangedPayload,
  RemoteClientsChangedPayload,
  RemoteCommandPayload,
  RemoteServerInfo,
  RemoteTextInputPayload,
  WifiStatus,
} from "../types/index.ts";

export const APP_STATE_CHANGED_EVENT = "app-state-changed";
export const REMOTE_CLIENTS_CHANGED_EVENT = "remote-clients-changed";
export const REMOTE_INFO_CHANGED_EVENT = "remote-info-changed";
export const REMOTE_COMMAND_EVENT = "remote-command";
export const AUDIO_STATE_CHANGED_EVENT = "audio-state-changed";
export const OSD_HUD_EVENT = "osd-hud";
export const OVERLAY_SETTINGS_CHANGED_EVENT = "overlay-settings-changed";
export const SETTINGS_TOGGLE_EVENT = "settings-toggle";
export const REMOTE_TEXT_INPUT_EVENT = "remote-text-input";
export const GAME_INPUT_EVENT = "game-input";
export const GAME_PLAYERS_EVENT = "game-players";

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

export async function setInputVolume(volume: number): Promise<void> {
  const clamped = Math.max(0, Math.min(100, Math.round(volume)));
  await invoke<void>("set_input_volume", { volume: clamped });
}

export async function setInputMute(muted: boolean): Promise<void> {
  await invoke<void>("set_input_mute", { muted });
}

export async function setAudioSource(sourceId: string): Promise<void> {
  await invoke<void>("set_audio_source", { sourceId });
}

export async function getWifiStatus(rescan = false): Promise<WifiStatus> {
  return invoke<WifiStatus>("get_wifi_status", { rescan });
}

export async function setWifiEnabled(enabled: boolean): Promise<void> {
  await invoke<void>("set_wifi_enabled", { enabled });
}

export async function connectWifi(ssid: string, password?: string): Promise<void> {
  await invoke<void>("connect_wifi", { ssid, password: password ?? null });
}

export async function disconnectWifi(ssid: string): Promise<void> {
  await invoke<void>("disconnect_wifi", { ssid });
}

export async function getBluetoothStatus(): Promise<BluetoothStatus> {
  return invoke<BluetoothStatus>("get_bluetooth_status");
}

export async function setBluetoothPower(powered: boolean): Promise<void> {
  await invoke<void>("set_bluetooth_power", { powered });
}

export async function scanBluetoothDevices(): Promise<BluetoothStatus> {
  return invoke<BluetoothStatus>("scan_bluetooth_devices");
}

export async function connectBluetoothDevice(mac: string): Promise<void> {
  await invoke<void>("connect_bluetooth_device", { mac });
}

export async function disconnectBluetoothDevice(mac: string): Promise<void> {
  await invoke<void>("disconnect_bluetooth_device", { mac });
}

export async function closeOverlaySettings(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("close_overlay_settings");
}

export async function toggleSettings(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("toggle_settings");
}

export async function getRemoteInfo(): Promise<RemoteServerInfo> {
  return invoke<RemoteServerInfo>("get_remote_info");
}

export async function regenerateRemoteToken(): Promise<RemoteServerInfo> {
  return invoke<RemoteServerInfo>("regenerate_remote_token");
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

export async function onRemoteClientsChanged(
  handler: (payload: RemoteClientsChangedPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<RemoteClientsChangedPayload>(REMOTE_CLIENTS_CHANGED_EVENT, (event) => {
    handler(event.payload);
  });
}

export async function onRemoteInfoChanged(
  handler: (payload: RemoteServerInfo) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<RemoteServerInfo>(REMOTE_INFO_CHANGED_EVENT, (event) => {
    handler(event.payload);
  });
}

export async function onRemoteCommand(
  handler: (payload: RemoteCommandPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<RemoteCommandPayload>(REMOTE_COMMAND_EVENT, (event) => {
    handler(event.payload);
  });
}

export async function onAudioStateChanged(
  handler: (payload: AudioStatus) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<AudioStatus>(AUDIO_STATE_CHANGED_EVENT, (event) => {
    handler(event.payload);
  });
}

export async function onOsdHud(
  handler: (payload: OsdHudPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<OsdHudPayload>(OSD_HUD_EVENT, (event) => {
    handler(event.payload);
  });
}

export async function onOverlaySettingsChanged(
  handler: (payload: OverlaySettingsChangedPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<OverlaySettingsChangedPayload>(OVERLAY_SETTINGS_CHANGED_EVENT, (event) => {
    handler(event.payload);
  });
}

export async function onSettingsToggle(handler: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen(SETTINGS_TOGGLE_EVENT, () => {
    handler();
  });
}

export async function onRemoteTextInput(
  handler: (payload: RemoteTextInputPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<RemoteTextInputPayload>(REMOTE_TEXT_INPUT_EVENT, (event) => {
    handler(event.payload);
  });
}

// ---------------------------------------------------------------------------
// DSSI Game Hub (FR-6)
// ---------------------------------------------------------------------------

export async function listGames(): Promise<GameManifest[]> {
  if (!isTauriRuntime()) return [];
  return invoke<GameManifest[]>("list_games");
}

export async function startGameSession(gameId: string): Promise<GameSessionInfo> {
  return invoke<GameSessionInfo>("start_game_session", { gameId });
}

export async function getGameSession(): Promise<GameSessionInfo> {
  return invoke<GameSessionInfo>("get_game_session");
}

export async function endGameSession(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("end_game_session");
}

export async function gamePadVibrate(
  slot: number,
  msOrPattern: number | number[],
): Promise<void> {
  if (!isTauriRuntime()) return;
  if (Array.isArray(msOrPattern)) {
    const pattern = msOrPattern
      .slice(0, 8)
      .map((n) => Math.max(1, Math.min(600, Math.round(n))));
    if (pattern.length === 0) return;
    await invoke<void>("game_pad_vibrate", { slot, pattern });
    return;
  }
  await invoke<void>("game_pad_vibrate", {
    slot,
    ms: Math.max(1, Math.min(600, Math.round(msOrPattern))),
  });
}

export async function gameSaveData(data: Record<string, unknown>): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("game_save_data", { data });
}

export async function gameSetController(
  slot: number,
  controller: GameControllerSpec,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("game_set_controller", { slot, controller });
}

export async function gameSetPadHud(
  slot: number,
  text: string,
  accent?: string | null,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("game_set_pad_hud", { slot, text, accent: accent ?? null });
}

export async function onGameInput(handler: (payload: GameInputPayload) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<GameInputPayload>(GAME_INPUT_EVENT, (event) => handler(event.payload));
}

export async function onGamePlayers(
  handler: (payload: GamePlayersPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<GamePlayersPayload>(GAME_PLAYERS_EVENT, (event) => handler(event.payload));
}
