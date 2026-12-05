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

export type DssiMenuAction =
  | "up"
  | "down"
  | "left"
  | "right"
  | "confirm"
  | "cancel"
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

export interface DssiMenuEvent {
  slot: number;
  action: DssiMenuAction;
}

export interface DssiVec {
  x: number;
  y: number;
  mag: number;
  angle: number;
  active: boolean;
}

export interface DssiControllerSpec {
  stick: "dpad" | "joystick" | "none";
  buttons: Array<"a" | "b" | "x" | "y">;
  labels?: Partial<Record<"a" | "b" | "x" | "y", string>>;
}

export interface DssiGameManifest {
  id: string;
  name: string;
  description: string;
  minPlayers: number;
  maxPlayers: number;
  entry: string;
  cover?: string | null;
  controller: DssiControllerSpec;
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

export interface DssiStorage {
  get<T = unknown>(key: string, fallback?: T): T;
  set(key: string, value: unknown): void;
  remove(key: string): void;
  clear(): void;
  all(): Record<string, unknown>;
  flush(): void;
}

export interface DssiFxPool {
  burst(x: number, y: number, color?: string, count?: number, speed?: number): void;
  ring(x: number, y: number, maxR?: number, color?: string, dur?: number): void;
  popup(x: number, y: number, text: string, color?: string, dur?: number): void;
  update(dt: number): void;
  draw(ctx: CanvasRenderingContext2D): void;
  clear(): void;
}

export interface DssiStage {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D;
  width: number;
  height: number;
  pointer: { x: number; y: number; down: boolean; clicked: boolean };
  shake(mag?: number, dur?: number): void;
  flash(color?: string, dur?: number): void;
  hitStop(ms?: number): void;
  stepTimers(dt: number): boolean;
  begin(bg?: string): void;
  end(): void;
}

export interface DssiGameContext {
  stage: DssiStage;
  ctx: CanvasRenderingContext2D;
  width: number;
  height: number;
  fx: DssiFxPool;
  time: number;
  isPaused(): boolean;
  setPaused(paused: boolean): void;
}

export interface DssiCreateGameOptions {
  canvas?: HTMLCanvasElement | string;
  width?: number;
  height?: number;
  bg?: string;
  pauseMenu?: boolean;
  init?: (ctx: DssiGameContext) => void;
  update?: (dt: number, ctx: DssiGameContext) => void;
  draw?: (ctx: DssiGameContext) => void;
  onJoin?: (player: DssiPlayer) => void;
  onLeave?: (player: DssiPlayer) => void;
  onPause?: (paused: boolean) => void;
}

export interface DssiSdk {
  readonly version: 1;
  readonly hosted: boolean;
  game: DssiGameManifest | null;
  on<K extends keyof DssiEventMap>(event: K, listener: DssiEventMap[K]): () => void;
  off<K extends keyof DssiEventMap>(event: K, listener: DssiEventMap[K]): void;
  onMenu(listener: (event: DssiMenuEvent) => void): () => void;
  players(): DssiPlayer[];
  connectedCount(): number;
  stepInput(dt?: number): void;
  isDown(slot: number, button: DssiButton): boolean;
  pressed(slot: number, button: DssiButton): boolean;
  released(slot: number, button: DssiButton): boolean;
  anyPressed(button: DssiButton): boolean;
  axis(slot: number): { x: number; y: number };
  vec(slot: number, deadzone?: number): DssiVec;
  ready(): void;
  vibrate(slot: number, msOrPattern?: number | number[]): void;
  readonly haptic: {
    tap(slot: number): void;
    heavy(slot: number): void;
    explosion(slot: number): void;
    powerup(slot: number): void;
    error(slot: number): void;
  };
  setController(spec: DssiControllerSpec, slot?: number): void;
  setPadHud(slot: number, text: string, accent?: string | null): void;
  showJoin(visible?: boolean): void;
  exit(): void;
  readonly storage: DssiStorage;
  readonly sfx: {
    tone(freq: number, dur?: number, wave?: OscillatorType, gain?: number, slideTo?: number): void;
    blip(): void;
    coin(): void;
    laser(): void;
    boom(): void;
    hit(): void;
    jump(): void;
    powerup(): void;
    countdown(n?: number): void;
    win(): void;
    lose(): void;
    uiMove(): void;
    uiSelect(): void;
    uiBack(): void;
  };
  readonly audio: {
    unlock(): AudioContext | null;
    setSfxVolume(vol: number): void;
    getSfxVolume(): number;
    setBgmVolume(vol: number): void;
    getBgmVolume(): number;
    startArp(opts?: { notes?: number[]; bass?: number[]; bpm?: number; wave?: OscillatorType }): void;
    setBgmBpm(bpm: number): void;
    stopBgm(): void;
  };
  readonly math: {
    clamp(v: number, lo: number, hi: number): number;
    lerp(a: number, b: number, t: number): number;
    damp(a: number, b: number, lambda: number, dt: number): number;
    dist(x1: number, y1: number, x2: number, y2: number): number;
    angle(x1: number, y1: number, x2: number, y2: number): number;
    angleDiff(from: number, to: number): number;
    rand(lo: number, hi: number): number;
    randInt(lo: number, hi: number): number;
    pick<T>(arr: readonly T[]): T;
    chance(probability: number): boolean;
    circleHit(x1: number, y1: number, r1: number, x2: number, y2: number, r2: number): boolean;
    rectHit(a: { x: number; y: number; w: number; h: number }, b: { x: number; y: number; w: number; h: number }): boolean;
    circleRectHit(cx: number, cy: number, r: number, rect: { x: number; y: number; w: number; h: number }): boolean;
  };
  readonly fx: DssiFxPool & { create(): DssiFxPool };
  readonly draw: {
    panel(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, opts?: { bg?: string; border?: string; accent?: string; focused?: boolean; radius?: number }): void;
    pill(ctx: CanvasRenderingContext2D, x: number, y: number, text: string, color?: string, bg?: string): void;
    bar(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, pct: number, color?: string, track?: string): void;
    glowCircle(ctx: CanvasRenderingContext2D, x: number, y: number, r: number, color: string, blur?: number): void;
    text(ctx: CanvasRenderingContext2D, str: string, x: number, y: number, opts?: { font?: string; color?: string; align?: CanvasTextAlign; baseline?: CanvasTextBaseline }): void;
  };
  createStage(opts?: { canvas?: HTMLCanvasElement | string; width?: number; height?: number }): DssiStage;
  createGame(opts: DssiCreateGameOptions): DssiGameContext;
}

declare global {
  const DSSI: DssiSdk;
  interface Window {
    DSSI: DssiSdk;
  }
}
