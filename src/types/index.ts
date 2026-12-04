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

export type OverlayMode = null | "remote" | "audio" | "exit";

export type NavKey =
  | "ArrowUp"
  | "ArrowDown"
  | "ArrowLeft"
  | "ArrowRight"
  | "Enter"
  | "Escape"
  | "Home";

export type FocusRow = 0 | 1;
export type FocusCol = 0 | 1 | 2;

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
}

export interface RemoteServerInfo {
  url: string;
  qrSvg: string;
  ip: string;
  port: number;
  token: string;
  connectedCount: number;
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
