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

export type OverlayMode = null | "remote" | "audio" | "settings" | "exit" | "games";

/** Home tiles: streaming apps plus the built-in Game Hub. */
export type CardId = AppId | "games";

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

// ---------------------------------------------------------------------------
// DSSI Game Hub (FR-6)
// ---------------------------------------------------------------------------

export type PadButton = "up" | "down" | "left" | "right" | "a" | "b" | "x" | "y" | "start";

export interface GameControllerSpec {
  stick: "dpad" | "joystick" | "none";
  buttons: PadButton[];
  labels?: Partial<Record<"a" | "b" | "x" | "y", string>>;
}

export interface GameManifest {
  id: string;
  name: string;
  description: string;
  genre?: string | null;
  accent?: string | null;
  minPlayers: number;
  maxPlayers: number;
  entry: string;
  cover?: string | null;
  coverDataUrl?: string | null;
  bestScore?: number | null;
  controller: GameControllerSpec;
  sdk: number;
}

export interface GameJoinSlot {
  slot: number;
  url: string;
  qrSvg: string;
  connected: boolean;
}

export interface GameSessionInfo {
  game: GameManifest;
  gameUrl: string;
  gameOrigin: string;
  slots: GameJoinSlot[];
  saveData?: Record<string, unknown>;
}

export interface GameInputPayload {
  slot: number;
  kind: "button" | "axis";
  button?: PadButton;
  pressed?: boolean;
  x?: number;
  y?: number;
}

export interface GamePlayerSlot {
  slot: number;
  connected: boolean;
}

export interface GamePlayersPayload {
  gameId: string | null;
  players: GamePlayerSlot[];
}
