export type DssiButton =
  | "up"
  | "down"
  | "left"
  | "right"
  | "a"
  | "b"
  | "x"
  | "y"
  | "start";

export interface DssiPlayer {
  slot: number;
  connected: boolean;
}

export interface DssiButtonEvent {
  slot: number;
  button: DssiButton;
  pressed: boolean;
}

export interface DssiAxisEvent {
  slot: number;
  x: number;
  y: number;
}

export interface DssiGameManifest {
  id: string;
  name: string;
  description: string;
  minPlayers: number;
  maxPlayers: number;
  entry: string;
  cover?: string | null;
  controller: {
    stick: "dpad" | "joystick";
    buttons: DssiButton[];
  };
  sdk: number;
}

export interface DssiEventMap {
  init: (game: DssiGameManifest | null) => void;
  players: (players: DssiPlayer[]) => void;
  playerJoin: (player: DssiPlayer) => void;
  playerLeave: (player: DssiPlayer) => void;
  input: (event: DssiButtonEvent) => void;
  press: (event: DssiButtonEvent) => void;
  release: (event: DssiButtonEvent) => void;
  axis: (event: DssiAxisEvent) => void;
  pause: () => void;
  resume: () => void;
}

export interface DssiSdk {
  readonly version: 1;
  readonly hosted: boolean;
  game: DssiGameManifest | null;
  on<K extends keyof DssiEventMap>(event: K, listener: DssiEventMap[K]): () => void;
  off<K extends keyof DssiEventMap>(event: K, listener: DssiEventMap[K]): void;
  players(): DssiPlayer[];
  connectedCount(): number;
  isDown(slot: number, button: DssiButton): boolean;
  axis(slot: number): { x: number; y: number };
  ready(): void;
  vibrate(slot: number, ms?: number): void;
  showJoin(visible?: boolean): void;
  exit(): void;
}

declare global {
  const DSSI: DssiSdk;
  interface Window {
    DSSI: DssiSdk;
  }
}
