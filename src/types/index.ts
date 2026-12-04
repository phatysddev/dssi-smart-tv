export type AppId = "youtube" | "netflix" | "music";

export type RemoteAction =
  | "up"
  | "down"
  | "left"
  | "right"
  | "select"
  | "back"
  | "home"
  | "play_pause";

export type OverlayMode = null | "remote" | "audio" | "settings" | "exit";

export type SettingsTab = "audio" | "wifi" | "bluetooth" | "remote";

export type NavKey =
  | "ArrowUp"
  | "ArrowDown"
  | "ArrowLeft"
  | "ArrowRight"
  | "Enter"
  | "Escape"
  | "Home";

export type FocusRow = 0 | 1;
export type FocusCol = 0 | 1 | 2 | 3;

export interface FocusTarget {
  row: FocusRow;
  col: FocusCol;
}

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
  inputVolume: number;
  inputMuted: boolean;
  sources: AudioSink[];
}

export interface WifiNetwork {
  ssid: string;
  bssid: string;
  signal: number;
  bars: number;
  security: string;
  secured: boolean;
  connected: boolean;
  saved: boolean;
}

export interface WifiStatus {
  supported: boolean;
  enabled: boolean;
  currentSsid: string | null;
  ipAddress: string | null;
  networks: WifiNetwork[];
}

export interface BluetoothDevice {
  mac: string;
  name: string;
  paired: boolean;
  connected: boolean;
  deviceType: "audio" | "input" | "other";
}

export interface BluetoothStatus {
  supported: boolean;
  powered: boolean;
  scanning: boolean;
  devices: BluetoothDevice[];
}

export type OsdHudKind = "volume" | "mute" | "sink" | "remote" | "play_pause";

export interface OsdHudPayload {
  kind: OsdHudKind;
  volume: number;
  muted: boolean;
  label: string;
}

export interface OverlaySettingsChangedPayload {
  open: boolean;
}

export interface RemoteTextInputPayload {
  text: string;
}

export interface RemoteServerInfo {
  url: string;
  qrSvg: string;
  ip: string;
  port: number;
  token: string;
  connectedCount: number;
  publicUrl?: string | null;
  localUrl?: string;
  tunnelProvider?: "cloudflare" | "tailscale" | "custom" | null;
  tunnelStatus?: "ready" | "connecting" | "disabled" | "unavailable";
}

export interface AppStateChangedPayload {
  activeApp: AppId | null;
}

export interface RemoteClientsChangedPayload {
  connectedCount: number;
}

export interface RemoteCommandPayload {
  action: RemoteAction;
}
