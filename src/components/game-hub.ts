import { LitElement, css, html, nothing } from "lit";
import { customElement, property, query, state } from "lit/decorators.js";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  endGameSession,
  gamePadVibrate,
  gameSaveData,
  gameSetController,
  gameSetPadHud,
  isTauriRuntime,
  listGames,
  onGameInput,
  onGamePlayers,
  startGameSession,
} from "../services/ipc.ts";
import { shadowResetStyles } from "../styles/shared.ts";
import type {
  GameControllerSpec,
  GameInputPayload,
  GameManifest,
  GamePlayerSlot,
  GameSessionInfo,
  NavKey,
  PadButton,
} from "../types/index.ts";

const SDK_VERSION = 1;
const DEFAULT_ACCENT = "#8b5cf6";

function svgToSafeDataUri(svgMarkup: string | undefined): string | null {
  if (!svgMarkup) return null;
  const trimmed = svgMarkup.trim();
  if (!trimmed.startsWith("<svg") && !trimmed.startsWith("<?xml")) return null;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(trimmed)}`;
}

function safeAccent(raw: string | null | undefined): string {
  if (raw && /^#[0-9a-f]{6}$/i.test(raw.trim())) {
    return raw.trim().toLowerCase();
  }
  return DEFAULT_ACCENT;
}

function hexToRgb(hex: string): string {
  const clean = safeAccent(hex).slice(1);
  const r = Number.parseInt(clean.slice(0, 2), 16);
  const g = Number.parseInt(clean.slice(2, 4), 16);
  const b = Number.parseInt(clean.slice(4, 6), 16);
  return `${r}, ${g}, ${b}`;
}

function fallbackCoverUri(game: GameManifest): string {
  const accent = safeAccent(game.accent);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 540"><defs><radialGradient id="g" cx="65%" cy="40%" r="70%"><stop offset="0%" stop-color="${accent}" stop-opacity="0.38"/><stop offset="100%" stop-color="#0a0b12"/></radialGradient></defs><rect width="960" height="540" fill="#0a0b12"/><rect width="960" height="540" fill="url(#g)"/><g stroke="rgba(255,255,255,0.06)" stroke-width="1"><path d="M0 135H960M0 270H960M0 405H960M240 0V540M480 0V540M720 0V540"/></g><circle cx="620" cy="255" r="128" fill="none" stroke="${accent}" stroke-width="3" opacity="0.55"/><circle cx="620" cy="255" r="72" fill="${accent}" opacity="0.18"/></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function stickLabel(stick: GameControllerSpec["stick"]): string {
  if (stick === "joystick") return "จอยอนาล็อก 360°";
  if (stick === "none") return "ปุ่มปาร์ตี้";
  return "D-Pad ทิศทาง";
}

function buttonChips(spec: GameControllerSpec): string[] {
  const labels = spec.labels ?? {};
  return spec.buttons.map((b) => {
    const key = b.toUpperCase();
    const custom = labels[b as keyof typeof labels];
    return custom ? `${key}: ${custom}` : key;
  });
}

type Phase = "list" | "starting" | "playing";

/**
 * DSSI Game Hub (FR-6): 10-foot Arcade Hub with cover spotlight, phone-gamepad QR lobby,
 * and sandboxed Game Host.
 */
@customElement("game-hub")
export class GameHub extends LitElement {
  @property({ type: Boolean })
  open = false;

  @state() private phase: Phase = "list";
  @state() private games: GameManifest[] = [];
  @state() private loading = false;
  @state() private focusIdx = 0;
  @state() private session: GameSessionInfo | null = null;
  @state() private players: GamePlayerSlot[] = [];
  @state() private gameReady = false;
  @state() private joinRequested = false;
  @state() private lobbyDismissed = false;
  @state() private error = "";

  @query("iframe")
  private frame?: HTMLIFrameElement;

  private readyTimer: number | null = null;
  private unlistenInput: UnlistenFn | null = null;
  private unlistenPlayers: UnlistenFn | null = null;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        position: fixed;
        inset: 0;
        z-index: 40;
        display: none;
        background: #07080d;
        color: var(--text-1);
        --hub-accent: #8b5cf6;
        --hub-accent-rgb: 139, 92, 246;
      }
      :host([open]) {
        display: block;
      }

      /* ---- Ambient Cover Backdrop ---- */
      .backdrop {
        position: fixed;
        inset: 0;
        z-index: 0;
        overflow: hidden;
        pointer-events: none;
        background: #07080d;
      }
      .backdrop img.bg-art {
        position: absolute;
        inset: -8%;
        width: 116%;
        height: 116%;
        object-fit: cover;
        filter: blur(44px) saturate(1.25) brightness(0.45);
        opacity: 0.55;
        transition: opacity 420ms ease;
      }
      .backdrop::after {
        content: "";
        position: absolute;
        inset: 0;
        background:
          radial-gradient(62% 55% at 72% 34%, rgba(var(--hub-accent-rgb), 0.2), transparent 72%),
          linear-gradient(180deg, rgba(7, 8, 13, 0.72) 0%, rgba(7, 8, 13, 0.88) 65%, #07080d 100%);
      }

      /* ---- Main Hub Shell ---- */
      .hub {
        position: relative;
        z-index: 1;
        height: 100%;
        display: flex;
        flex-direction: column;
        padding: clamp(22px, 3.4vh, 42px) clamp(32px, 5vw, 76px);
        gap: clamp(14px, 2.2vh, 26px);
      }

      .topbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 16px;
      }
      .topbar-left {
        display: flex;
        align-items: center;
        gap: 14px;
      }
      .back-btn {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        height: 36px;
        padding: 0 14px;
        border-radius: 999px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.06);
        color: var(--text-1);
        font: inherit;
        font-size: 13px;
        font-weight: 600;
        cursor: var(--cursor-pointer, pointer);
        transition: background 180ms ease, border-color 180ms ease;
      }
      .back-btn:hover {
        background: rgba(255, 255, 255, 0.12);
        border-color: rgba(255, 255, 255, 0.35);
      }
      .back-btn svg,
      .cap-pill svg,
      .badge svg,
      .cta svg,
      .btn-action svg {
        width: 15px;
        height: 15px;
        stroke: currentColor;
        stroke-width: 1.8;
        fill: none;
        stroke-linecap: round;
        stroke-linejoin: round;
        flex-shrink: 0;
      }
      .brand-title {
        font-size: 15px;
        font-weight: 800;
        letter-spacing: 0.14em;
        color: rgba(244, 244, 246, 0.88);
      }
      .count-pill,
      .cap-pill {
        display: inline-flex;
        align-items: center;
        gap: 7px;
        height: 30px;
        padding: 0 12px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.06);
        border: 1px solid rgba(255, 255, 255, 0.09);
        font-size: 12px;
        font-weight: 600;
        color: var(--text-2);
      }

      /* ---- Hero Spotlight ---- */
      .hero {
        display: grid;
        grid-template-columns: minmax(0, 1.05fr) minmax(280px, 0.95fr);
        align-items: center;
        gap: clamp(24px, 3.6vw, 54px);
        padding: clamp(16px, 2.2vh, 26px) clamp(20px, 2.6vw, 34px);
        border-radius: 24px;
        background: rgba(15, 17, 26, 0.56);
        border: 1px solid rgba(255, 255, 255, 0.1);
        backdrop-filter: blur(14px);
      }
      .hero-info {
        display: flex;
        flex-direction: column;
        gap: 12px;
        min-width: 0;
      }
      .badges {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
      }
      .badge {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        height: 26px;
        padding: 0 11px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.1);
        font-size: 12px;
        font-weight: 600;
        color: rgba(244, 244, 246, 0.88);
      }
      .badge.genre {
        background: rgba(var(--hub-accent-rgb), 0.22);
        border-color: rgba(var(--hub-accent-rgb), 0.5);
        color: #ffffff;
      }
      .badge.record {
        background: rgba(255, 214, 10, 0.14);
        border-color: rgba(255, 214, 10, 0.45);
        color: #ffd60a;
      }
      .badge.chip {
        background: rgba(255, 255, 255, 0.04);
        color: var(--text-2);
        font-family: ui-monospace, monospace;
        font-size: 11px;
      }

      .hero-title {
        font-size: clamp(28px, 3.3vw, 46px);
        font-weight: 800;
        letter-spacing: -0.025em;
        line-height: 1.1;
        color: #ffffff;
      }
      .hero-desc {
        font-size: clamp(14px, 1.3vw, 17px);
        line-height: 1.5;
        color: rgba(244, 244, 246, 0.72);
        max-width: 58ch;
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
      }
      .hero-actions {
        display: flex;
        align-items: center;
        gap: 12px;
        margin-top: 4px;
      }
      .cta {
        display: inline-flex;
        align-items: center;
        gap: 10px;
        height: 46px;
        padding: 0 22px;
        border-radius: 14px;
        border: 1px solid rgba(255, 255, 255, 0.28);
        background: rgb(var(--hub-accent-rgb));
        color: #08090e;
        font: inherit;
        font-size: 16px;
        font-weight: 800;
        cursor: var(--cursor-pointer, pointer);
        box-shadow: 0 12px 32px rgba(var(--hub-accent-rgb), 0.34);
        transition: transform 200ms var(--ease-out), filter 180ms ease;
      }
      .cta:hover {
        transform: scale(1.03);
        filter: brightness(1.08);
      }
      .cta .keycap {
        font-size: 11px;
        font-weight: 700;
        padding: 2px 7px;
        border-radius: 6px;
        background: rgba(0, 0, 0, 0.22);
        color: #08090e;
      }

      .hero-art {
        position: relative;
        aspect-ratio: 16 / 9;
        width: 100%;
        border-radius: 18px;
        overflow: hidden;
        border: 1px solid rgba(255, 255, 255, 0.16);
        background: #0b0c13;
        box-shadow:
          0 24px 56px rgba(0, 0, 0, 0.65),
          0 0 0 1px rgba(var(--hub-accent-rgb), 0.24);
      }
      .hero-art img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
      }
      .hero-art::after {
        content: "";
        position: absolute;
        inset: 0;
        background: linear-gradient(180deg, rgba(255, 255, 255, 0.08) 0%, transparent 32%);
        pointer-events: none;
      }

      /* ---- Cover Shelf Grid ---- */
      .shelf-label {
        font-size: 12px;
        font-weight: 700;
        letter-spacing: 0.1em;
        text-transform: uppercase;
        color: var(--text-3);
        margin-bottom: -6px;
      }
      .grid {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(245px, 1fr));
        gap: clamp(14px, 1.8vw, 24px);
        align-content: start;
        overflow-y: auto;
        padding: 10px 6px 14px;
        scrollbar-width: none;
      }
      .grid::-webkit-scrollbar {
        display: none;
      }

      .card {
        position: relative;
        aspect-ratio: 16 / 10;
        border-radius: 18px;
        border: 1.5px solid rgba(255, 255, 255, 0.1);
        background: #101118;
        display: flex;
        flex-direction: column;
        justify-content: flex-end;
        padding: 16px 18px;
        gap: 6px;
        opacity: 0.72;
        transform: scale(0.985);
        transition:
          transform 280ms var(--ease-out),
          opacity 200ms ease,
          border-color 200ms ease,
          box-shadow 280ms var(--ease-out);
        cursor: var(--cursor-pointer, pointer);
        overflow: hidden;
      }
      .card.is-focused {
        opacity: 1;
        transform: scale(1.045);
        border-color: rgba(255, 255, 255, 0.92);
        box-shadow:
          0 0 0 1px rgba(255, 255, 255, 0.85),
          0 20px 44px rgba(0, 0, 0, 0.68),
          0 8px 28px rgba(var(--card-accent-rgb, 139, 92, 246), 0.34);
        z-index: 2;
      }
      .card img.cover {
        position: absolute;
        inset: 0;
        width: 100%;
        height: 100%;
        object-fit: cover;
        transition: transform 360ms var(--ease-out);
      }
      .card.is-focused img.cover {
        transform: scale(1.06);
      }
      .card::after {
        content: "";
        position: absolute;
        inset: 0;
        background: linear-gradient(
          180deg,
          rgba(7, 8, 13, 0.05) 0%,
          rgba(7, 8, 13, 0.38) 46%,
          rgba(7, 8, 13, 0.92) 100%
        );
        pointer-events: none;
      }
      .card .name {
        position: relative;
        z-index: 1;
        font-size: 20px;
        font-weight: 800;
        letter-spacing: -0.015em;
        color: #ffffff;
        text-shadow: 0 2px 8px rgba(0, 0, 0, 0.7);
      }
      .card .meta {
        position: relative;
        z-index: 1;
        display: flex;
        gap: 8px;
        align-items: center;
        font-size: 12px;
        color: rgba(244, 244, 246, 0.84);
      }
      .pill {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        height: 22px;
        padding: 0 9px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.14);
        backdrop-filter: blur(6px);
      }
      .pill svg,
      .empty svg {
        width: 13px;
        height: 13px;
        stroke: currentColor;
        stroke-width: 1.8;
        fill: none;
        stroke-linecap: round;
        stroke-linejoin: round;
      }

      .empty {
        margin: auto;
        text-align: center;
        color: var(--text-2);
        display: flex;
        flex-direction: column;
        gap: 10px;
        align-items: center;
        max-width: 540px;
        line-height: 1.6;
      }
      .empty svg {
        width: 52px;
        height: 52px;
      }
      code {
        font-family: ui-monospace, monospace;
        color: var(--text-1);
      }
      .hints {
        display: flex;
        align-items: center;
        justify-content: space-between;
        font-size: 13px;
        color: var(--text-3);
      }
      .hints-group {
        display: flex;
        gap: 20px;
      }
      .key {
        display: inline-flex;
        align-items: center;
        height: 22px;
        padding: 0 7px;
        margin-right: 6px;
        border-radius: 6px;
        background: rgba(255, 255, 255, 0.06);
        border: 1px solid rgba(255, 255, 255, 0.1);
        color: var(--text-2);
        font-size: 11px;
        font-weight: 600;
      }

      /* ---- Game Host & QR Pairing Lobby ---- */
      .stage {
        position: absolute;
        inset: 0;
        background: #000;
      }
      iframe {
        width: 100%;
        height: 100%;
        border: 0;
        display: block;
        background: #000;
      }
      .loading {
        position: absolute;
        inset: 0;
        display: flex;
        align-items: center;
        justify-content: center;
        color: var(--text-2);
        font-size: 16px;
        pointer-events: none;
      }

      .lobby {
        position: absolute;
        inset: 0;
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 28px;
        background: rgba(6, 7, 12, 0.78);
        backdrop-filter: blur(12px);
        overflow: hidden;
      }
      .lobby img.lobby-bg {
        position: absolute;
        inset: -8%;
        width: 116%;
        height: 116%;
        object-fit: cover;
        filter: blur(36px) brightness(0.32);
        pointer-events: none;
      }
      .lobby-card {
        position: relative;
        z-index: 1;
        width: min(880px, 94vw);
        border-radius: 26px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(14, 16, 24, 0.86);
        padding: clamp(22px, 3.2vh, 34px) clamp(24px, 3.4vw, 40px);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: clamp(18px, 2.4vh, 26px);
        box-shadow: 0 32px 80px rgba(0, 0, 0, 0.72);
      }
      .lobby-head {
        display: flex;
        align-items: center;
        gap: 18px;
        width: 100%;
      }
      .lobby-thumb {
        width: 132px;
        aspect-ratio: 16 / 9;
        border-radius: 12px;
        object-fit: cover;
        border: 1px solid rgba(255, 255, 255, 0.16);
        flex-shrink: 0;
      }
      .lobby-title-wrap {
        display: flex;
        flex-direction: column;
        gap: 5px;
        min-width: 0;
      }
      .lobby-title-wrap h2 {
        font-size: clamp(22px, 2.4vw, 30px);
        font-weight: 800;
        color: #ffffff;
      }
      .lobby-title-wrap p {
        font-size: 14px;
        color: var(--text-2);
      }

      .slots {
        display: flex;
        gap: clamp(20px, 3.5vw, 48px);
        justify-content: center;
        flex-wrap: wrap;
      }
      .slot {
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 12px;
        padding: 16px 20px;
        border-radius: 20px;
        background: rgba(255, 255, 255, 0.035);
        border: 1px solid rgba(255, 255, 255, 0.09);
      }
      .slot .tag {
        font-weight: 800;
        font-size: 15px;
        padding: 4px 14px;
        border-radius: 999px;
        color: #0a0a0c;
      }
      .slot[data-slot="1"] .tag {
        background: #4f9dff;
      }
      .slot[data-slot="2"] .tag {
        background: #ff5f6d;
      }
      .qr {
        width: clamp(156px, 16vw, 210px);
        aspect-ratio: 1;
        border-radius: 16px;
        background: #fff;
        padding: 10px;
        display: flex;
        align-items: center;
        justify-content: center;
      }
      .qr img {
        width: 100%;
        height: 100%;
        image-rendering: pixelated;
      }
      .qr.done {
        flex-direction: column;
        gap: 8px;
        background: rgba(50, 215, 75, 0.12);
        border: 1px solid rgba(50, 215, 75, 0.55);
        color: var(--live-green);
        font-weight: 700;
        font-size: 16px;
      }
      .qr.done svg {
        width: 38px;
        height: 38px;
        stroke: currentColor;
        stroke-width: 2;
        fill: none;
        stroke-linecap: round;
        stroke-linejoin: round;
      }
      .slot .state {
        font-size: 13px;
        color: var(--text-2);
      }

      .lobby-actions {
        display: flex;
        gap: 12px;
        flex-wrap: wrap;
        justify-content: center;
      }
      .btn-action {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        height: 40px;
        padding: 0 18px;
        border-radius: 12px;
        border: 1px solid rgba(255, 255, 255, 0.14);
        background: rgba(255, 255, 255, 0.06);
        color: var(--text-1);
        font: inherit;
        font-size: 14px;
        font-weight: 600;
        cursor: var(--cursor-pointer, pointer);
      }
      .btn-action.primary {
        background: #4f9dff;
        border-color: transparent;
        color: #07090f;
        font-weight: 800;
      }

      .corner {
        position: absolute;
        right: 20px;
        bottom: 20px;
        display: flex;
        gap: 12px;
        pointer-events: none;
      }
      .mini {
        display: flex;
        align-items: center;
        gap: 10px;
        padding: 8px 12px 8px 8px;
        border-radius: 14px;
        background: rgba(10, 10, 12, 0.8);
        border: 1px solid var(--hairline);
        font-size: 13px;
        color: var(--text-2);
      }
      .mini .qr {
        width: 72px;
        padding: 5px;
        border-radius: 8px;
      }
      .error {
        color: #ff6b6b;
        font-size: 14px;
      }

      @media (max-width: 860px) {
        .hero {
          grid-template-columns: 1fr;
        }
      }
    `,
  ];

  connectedCallback(): void {
    super.connectedCallback();
    window.addEventListener("message", this.handleFrameMessage);
    void this.bindEvents();
  }

  disconnectedCallback(): void {
    super.disconnectedCallback();
    this.clearReadyTimer();
    window.removeEventListener("message", this.handleFrameMessage);
    this.unlistenInput?.();
    this.unlistenPlayers?.();
    this.unlistenInput = null;
    this.unlistenPlayers = null;
  }

  protected updated(changed: Map<string, unknown>): void {
    if (changed.has("open")) {
      this.toggleAttribute("open", this.open);
      if (this.open) {
        void this.refreshGames();
      } else if (changed.get("open") === true) {
        void this.stopGame();
      }
    }
    if (this.open && this.phase === "list" && (changed.has("focusIdx") || changed.has("games"))) {
      const focused = this.renderRoot.querySelector(".card.is-focused");
      focused?.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
    }
  }

  private async bindEvents(): Promise<void> {
    this.unlistenInput = await onGameInput((payload) => this.forwardInput(payload));
    this.unlistenPlayers = await onGamePlayers((payload) => {
      if (!this.session || payload.gameId !== this.session.game.id) return;
      const wasLobby = this.isLobbyVisible();
      this.players = payload.players;
      this.postToGame({ type: "players", players: payload.players });
      if (wasLobby && !this.isLobbyVisible() && this.gameReady) {
        this.focusGameFrame();
      }
    });
  }

  private async refreshGames(): Promise<void> {
    this.phase = "list";
    this.error = "";
    if (!isTauriRuntime()) {
      this.games = [];
      return;
    }
    this.loading = true;
    try {
      this.games = await listGames();
      this.focusIdx = Math.min(this.focusIdx, Math.max(0, this.games.length - 1));
    } catch (err) {
      this.error = String(err);
    } finally {
      this.loading = false;
    }
  }

  // ---- Navigation (driven by SpatialNavController while this overlay is open) ----

  /** Returns `true` when the key was consumed. */
  handleNav(key: NavKey): boolean {
    if (this.phase !== "list") {
      if (key === "Escape") {
        void this.stopGame();
        return true;
      }
      if (
        key === "Enter" &&
        this.gameReady &&
        this.session?.game.minPlayers === 1 &&
        this.isLobbyVisible()
      ) {
        this.dismissLobby();
        return true;
      }
      // Regular TV remote D-pad drives P1 as a convenience.
      const map: Partial<Record<NavKey, GameInputPayload["button"]>> = {
        ArrowUp: "up",
        ArrowDown: "down",
        ArrowLeft: "left",
        ArrowRight: "right",
        Enter: "a",
      };
      const button = map[key];
      if (button) {
        this.forwardInput({ slot: 1, kind: "button", button, pressed: true });
        window.setTimeout(() => this.forwardInput({ slot: 1, kind: "button", button, pressed: false }), 90);
      }
      return true;
    }

    if (key === "Escape") return false; // let controller close the overlay
    const cols = this.columnCount();
    const n = this.games.length;
    if (n === 0) return key !== "Enter";
    if (key === "ArrowRight") this.focusIdx = (this.focusIdx + 1) % n;
    else if (key === "ArrowLeft") this.focusIdx = (this.focusIdx - 1 + n) % n;
    else if (key === "ArrowDown") this.focusIdx = Math.min(n - 1, this.focusIdx + cols);
    else if (key === "ArrowUp") this.focusIdx = Math.max(0, this.focusIdx - cols);
    else if (key === "Enter") void this.startGame(this.games[this.focusIdx]);
    return true;
  }

  private columnCount(): number {
    const grid = this.renderRoot.querySelector(".grid");
    if (!grid) return 1;
    const cols = getComputedStyle(grid).gridTemplateColumns.split(" ").filter(Boolean).length;
    return Math.max(1, cols);
  }

  // ---- Session lifecycle ----

  private clearReadyTimer(): void {
    if (this.readyTimer !== null) {
      window.clearTimeout(this.readyTimer);
      this.readyTimer = null;
    }
  }

  private isLobbyVisible(): boolean {
    const s = this.session;
    if (!s) return false;
    const connected = this.players.filter((p) => p.connected).length;
    return (connected < s.game.minPlayers && !this.lobbyDismissed) || this.joinRequested;
  }

  private dismissLobby(): void {
    this.lobbyDismissed = true;
    this.joinRequested = false;
    this.focusGameFrame();
  }

  private focusGameFrame(): void {
    void this.updateComplete.then(() => {
      if (this.phase === "playing" && this.gameReady && !this.isLobbyVisible()) {
        this.frame?.focus();
      }
    });
  }

  private async startGame(game: GameManifest | undefined): Promise<void> {
    if (!game || this.phase !== "list") return;
    this.clearReadyTimer();
    this.phase = "starting";
    this.error = "";
    this.gameReady = false;
    this.joinRequested = false;
    this.lobbyDismissed = false;
    try {
      const session = await startGameSession(game.id);
      this.session = session;
      this.players = session.slots.map((s) => ({ slot: s.slot, connected: s.connected }));
      this.phase = "playing";
      this.readyTimer = window.setTimeout(() => {
        if (this.phase === "playing" && !this.gameReady) {
          this.error = "เกมไม่ตอบสนอง (ตรวจสอบการเรียก DSSI.ready() ในเกม)";
          void this.stopGame();
        }
      }, 6000);
    } catch (err) {
      this.phase = "list";
      this.error = `เปิดเกมไม่สำเร็จ: ${String(err)}`;
    }
  }

  private async stopGame(): Promise<void> {
    this.clearReadyTimer();
    const wasActive = this.session !== null;
    this.session = null;
    this.players = [];
    this.gameReady = false;
    this.joinRequested = false;
    this.lobbyDismissed = false;
    this.phase = "list";
    window.focus();
    if (wasActive) {
      try {
        await endGameSession();
      } catch {
        // Session already gone
      }
      if (this.open) {
        void this.refreshGames();
      }
    }
  }

  private close(): void {
    this.dispatchEvent(new CustomEvent("games-close", { bubbles: true, composed: true }));
  }

  // ---- Host <-> Game bridge ----

  private postToGame(msg: Record<string, unknown>): void {
    const win = this.frame?.contentWindow;
    if (!win || this.phase !== "playing") return;
    // Sandboxed iframe has an opaque origin, so "*" is required; payloads carry no secrets.
    win.postMessage({ ...msg, __dssi: SDK_VERSION }, "*");
  }

  private forwardInput(payload: GameInputPayload): void {
    if (this.phase !== "playing") return;
    this.postToGame({ type: "input", ...payload });
  }

  private readonly handleFrameMessage = (ev: MessageEvent): void => {
    const win = this.frame?.contentWindow;
    if (!win || ev.source !== win || this.phase !== "playing") return;
    const d = ev.data as Record<string, unknown> | null;
    if (!d || d.__dssi !== SDK_VERSION || typeof d.type !== "string") return;

    switch (d.type) {
      case "hello": {
        const gameMeta = this.session
          ? (({ coverDataUrl: _cover, ...rest }) => rest)(this.session.game)
          : null;
        this.postToGame({
          type: "init",
          game: gameMeta,
          players: this.players,
          storage: this.session?.saveData ?? {},
        });
        break;
      }
      case "ready":
        this.clearReadyTimer();
        this.gameReady = true;
        if (!this.isLobbyVisible()) {
          this.focusGameFrame();
        }
        break;
      case "vibrate": {
        const slot = Number(d.slot);
        if (!Number.isInteger(slot) || slot < 0 || slot > 2) break;
        if (Array.isArray(d.pattern)) {
          const pattern = d.pattern.map(Number).filter(Number.isFinite);
          if (pattern.length > 0) {
            void gamePadVibrate(slot, pattern).catch(() => {});
          }
        } else {
          const ms = Number(d.ms);
          if (Number.isFinite(ms)) {
            void gamePadVibrate(slot, ms).catch(() => {});
          }
        }
        break;
      }
      case "save_storage": {
        if (d.data && typeof d.data === "object" && !Array.isArray(d.data)) {
          const next = d.data as Record<string, unknown>;
          if (this.session) {
            this.session = { ...this.session, saveData: next };
          }
          void gameSaveData(next).catch(() => {});
        }
        break;
      }
      case "set_controller": {
        const slot = Number(d.slot ?? 0);
        const raw = d.controller as Partial<GameControllerSpec> | undefined;
        if (!Number.isInteger(slot) || slot < 0 || slot > 2 || !raw || typeof raw !== "object") break;
        const stick =
          raw.stick === "joystick" || raw.stick === "none" || raw.stick === "dpad"
            ? raw.stick
            : "dpad";
        const buttons = Array.isArray(raw.buttons)
          ? raw.buttons.filter((b): b is PadButton => ["a", "b", "x", "y"].includes(String(b)))
          : (["a", "b"] as PadButton[]);
        const labels =
          raw.labels && typeof raw.labels === "object" && !Array.isArray(raw.labels)
            ? (raw.labels as GameControllerSpec["labels"])
            : undefined;
        void gameSetController(slot, { stick, buttons, labels }).catch(() => {});
        break;
      }
      case "set_pad_hud": {
        const slot = Number(d.slot ?? 0);
        if (!Number.isInteger(slot) || slot < 0 || slot > 2) break;
        const text = typeof d.text === "string" ? d.text : "";
        const accent = typeof d.accent === "string" ? d.accent : null;
        void gameSetPadHud(slot, text, accent).catch(() => {});
        break;
      }
      case "show_join": {
        const wasLobby = this.isLobbyVisible();
        this.joinRequested = d.visible !== false;
        if (wasLobby && !this.isLobbyVisible() && this.gameReady) {
          this.focusGameFrame();
        }
        break;
      }
      case "exit":
        void this.stopGame();
        break;
      case "key":
        if (d.key === "Escape") void this.stopGame();
        else if (d.key === "F12" || d.key === "Home") this.close();
        break;
      default:
        break;
    }
  };

  // ---- Cover & Render Helpers ----

  private coverUriFor(game: GameManifest): string {
    return game.coverDataUrl || fallbackCoverUri(game);
  }

  private renderPlayersIcon() {
    return html`
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="9" cy="8" r="3.5"></circle>
        <path d="M2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6M16 4.8a3.5 3.5 0 0 1 0 6.4M18 14.4c2 .8 3.5 2.8 3.5 5.6"></path>
      </svg>
    `;
  }

  private renderPadIcon() {
    return html`
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <rect x="2.5" y="7" width="19" height="10" rx="5"></rect>
        <path d="M7 10.5v3M5.5 12h3M15.5 11h.01M17.5 13h.01"></path>
      </svg>
    `;
  }

  private renderList() {
    const focusedGame = this.games[this.focusIdx] ?? null;
    const accent = safeAccent(focusedGame?.accent);
    const accentRgb = hexToRgb(accent);
    const bgCover = focusedGame ? this.coverUriFor(focusedGame) : null;

    return html`
      <div class="backdrop" style="--hub-accent: ${accent}; --hub-accent-rgb: ${accentRgb}">
        ${bgCover ? html`<img class="bg-art" src=${bgCover} alt="" />` : nothing}
      </div>

      <div class="hub" style="--hub-accent: ${accent}; --hub-accent-rgb: ${accentRgb}">
        <header class="topbar">
          <div class="topbar-left">
            <button class="back-btn" @click=${() => this.close()}>
              <svg viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6"></path></svg>
              หน้าหลัก
            </button>
            <span class="brand-title">DSSI ARCADE</span>
            ${this.games.length > 0
              ? html`<span class="count-pill">${this.games.length} เกม</span>`
              : nothing}
          </div>
          <span class="cap-pill">
            <svg viewBox="0 0 24 24">
              <rect x="3" y="3" width="7" height="7" rx="1"></rect>
              <rect x="14" y="3" width="7" height="7" rx="1"></rect>
              <rect x="3" y="14" width="7" height="7" rx="1"></rect>
              <path d="M14 14h3v3h-3zM19 19h2v2h-2z"></path>
            </svg>
            ใช้มือถือเป็นจอยผ่าน QR Code (1-2 คน)
          </span>
        </header>

        ${this.error ? html`<div class="error">${this.error}</div>` : nothing}

        ${this.games.length === 0
          ? html`
              <div class="empty">
                ${this.renderPadIcon()}
                ${this.loading
                  ? html`<span>กำลังโหลดรายการเกม...</span>`
                  : html`<span>
                      ยังไม่มีเกมติดตั้ง วางโฟลเดอร์เกมที่มี <code>manifest.json</code> ไว้ใน
                      <code>~/.local/share/smarttv-launcher/games/</code> หรือกำหนด <code>DSSI_GAMES_DIR</code>
                    </span>`}
              </div>
            `
          : html`
              ${focusedGame
                ? html`
                    <section class="hero">
                      <div class="hero-info">
                        <div class="badges">
                          ${focusedGame.genre
                            ? html`<span class="badge genre">${focusedGame.genre}</span>`
                            : nothing}
                          <span class="badge">
                            ${this.renderPlayersIcon()}
                            ${focusedGame.minPlayers === focusedGame.maxPlayers
                              ? focusedGame.maxPlayers
                              : `${focusedGame.minPlayers}-${focusedGame.maxPlayers}`} คน
                          </span>
                          <span class="badge">
                            ${this.renderPadIcon()}
                            ${stickLabel(focusedGame.controller.stick)}
                          </span>
                          ${buttonChips(focusedGame.controller).map(
                            (chip) => html`<span class="badge chip">${chip}</span>`,
                          )}
                          ${(focusedGame.bestScore ?? 0) > 0
                            ? html`
                                <span class="badge record">
                                  <svg viewBox="0 0 24 24" aria-hidden="true">
                                    <path d="M6 4h12v4a6 6 0 0 1-12 0V4zM6 6H3v2a3 3 0 0 0 3 3M18 6h3v2a3 3 0 0 1-3 3M12 14v5M8 19h8"></path>
                                  </svg>
                                  สถิติสูงสุด: ${focusedGame.bestScore}
                                </span>
                              `
                            : nothing}
                        </div>

                        <h1 class="hero-title">${focusedGame.name}</h1>
                        <p class="hero-desc">
                          ${focusedGame.description || "สแกน QR Code ด้วยสมาร์ทโฟนเพื่อเข้าเป็นจอยเล่นบนทีวี"}
                        </p>

                        <div class="hero-actions">
                          <button class="cta" @click=${() => void this.startGame(focusedGame)}>
                            <svg viewBox="0 0 24 24"><polygon points="6 4 20 12 6 20 6 4"></polygon></svg>
                            เล่นเกมนี้
                            <span class="keycap">Enter</span>
                          </button>
                        </div>
                      </div>

                      <div class="hero-art">
                        <img src=${this.coverUriFor(focusedGame)} alt=${focusedGame.name} />
                      </div>
                    </section>
                  `
                : nothing}

              <span class="shelf-label">คลังเกมทั้งหมด</span>
              <div class="grid">
                ${this.games.map((g, i) => {
                  const cardRgb = hexToRgb(safeAccent(g.accent));
                  return html`
                    <article
                      class="card ${i === this.focusIdx ? "is-focused" : ""}"
                      style="--card-accent-rgb: ${cardRgb}"
                      @mouseenter=${() => (this.focusIdx = i)}
                      @click=${() => void this.startGame(g)}
                    >
                      <img class="cover" src=${this.coverUriFor(g)} alt=${g.name} />
                      <span class="name">${g.name}</span>
                      <span class="meta">
                        <span class="pill">
                          ${this.renderPlayersIcon()}
                          ${g.minPlayers === g.maxPlayers ? g.maxPlayers : `${g.minPlayers}-${g.maxPlayers}`} คน
                        </span>
                        ${g.genre ? html`<span class="pill">${g.genre}</span>` : nothing}
                      </span>
                    </article>
                  `;
                })}
              </div>
            `}

        <footer class="hints">
          <div class="hints-group">
            <span><span class="key">←</span><span class="key">→</span>เลือกเกม</span>
            <span><span class="key">Enter</span>เริ่มเล่น</span>
            <span><span class="key">Esc</span>กลับหน้าหลัก</span>
          </div>
          <span>รองรับจอยมือถือ คีย์บอร์ด และจอย USB / Bluetooth</span>
        </footer>
      </div>
    `;
  }

  private renderQr(url: string | undefined, svg: string | undefined) {
    const uri = svgToSafeDataUri(svg);
    return uri ? html`<img src=${uri} alt=${url ?? ""} />` : nothing;
  }

  private renderPlaying() {
    const s = this.session;
    if (!s) return nothing;
    const isConnected = (slot: number) => this.players.some((p) => p.slot === slot && p.connected);
    const showLobby = this.isLobbyVisible();
    const openSlots = s.slots.filter((slot) => !isConnected(slot.slot));
    const cover = this.coverUriFor(s.game);
    const ctrlSummary = [stickLabel(s.game.controller.stick), ...buttonChips(s.game.controller)].join("  •  ");

    return html`
      <div class="stage">
        <iframe
          src=${s.gameUrl}
          sandbox="allow-scripts"
          allow="autoplay; gamepad"
          referrerpolicy="no-referrer"
          title=${s.game.name}
        ></iframe>
        ${!this.gameReady ? html`<div class="loading">กำลังโหลด ${s.game.name}...</div>` : nothing}
        ${showLobby
          ? html`
              <div class="lobby">
                <img class="lobby-bg" src=${cover} alt="" />
                <div class="lobby-card">
                  <div class="lobby-head">
                    <img class="lobby-thumb" src=${cover} alt=${s.game.name} />
                    <div class="lobby-title-wrap">
                      <h2>${s.game.name}</h2>
                      <p>สแกน QR Code ด้วยสมาร์ทโฟนเพื่อเข้าเป็นจอย • ${ctrlSummary}</p>
                    </div>
                  </div>

                  <div class="slots">
                    ${s.slots.map(
                      (slot) => html`
                        <div class="slot" data-slot=${slot.slot}>
                          <span class="tag">P${slot.slot}</span>
                          ${isConnected(slot.slot)
                            ? html`
                                <div class="qr done">
                                  <svg viewBox="0 0 24 24"><path d="M5 13l4 4L19 7"></path></svg>
                                  พร้อมแล้ว
                                </div>
                              `
                            : html`<div class="qr">${this.renderQr(slot.url, slot.qrSvg)}</div>`}
                          <span class="state">${isConnected(slot.slot) ? "เชื่อมต่อแล้ว" : "รอผู้เล่นสแกน"}</span>
                        </div>
                      `,
                    )}
                  </div>

                  <div class="lobby-actions">
                    ${s.game.minPlayers === 1 && this.gameReady
                      ? html`
                          <button class="btn-action primary" @click=${() => this.dismissLobby()}>
                            <svg viewBox="0 0 24 24"><polygon points="6 4 20 12 6 20 6 4"></polygon></svg>
                            เริ่มเล่นด้วยรีโมท / คีย์บอร์ด (Enter)
                          </button>
                        `
                      : nothing}
                    <button class="btn-action" @click=${() => void this.stopGame()}>
                      <svg viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6"></path></svg>
                      กลับหน้ารายการเกม (Esc)
                    </button>
                  </div>
                </div>
              </div>
            `
          : openSlots.length > 0
            ? html`
                <div class="corner">
                  ${openSlots.map(
                    (slot) => html`
                      <div class="mini">
                        <div class="qr">${this.renderQr(slot.url, slot.qrSvg)}</div>
                        <span>P${slot.slot} สแกนเพื่อเข้าร่วม</span>
                      </div>
                    `,
                  )}
                </div>
              `
            : nothing}
      </div>
    `;
  }

  render() {
    if (!this.open) return nothing;
    if (this.phase === "list") return this.renderList();
    if (this.phase === "starting") return html`<div class="loading">กำลังเตรียมเกม...</div>`;
    return this.renderPlaying();
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "game-hub": GameHub;
  }
}
