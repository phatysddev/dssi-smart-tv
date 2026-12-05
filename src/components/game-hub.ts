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

function svgToSafeDataUri(svgMarkup: string | undefined): string | null {
  if (!svgMarkup) return null;
  const trimmed = svgMarkup.trim();
  if (!trimmed.startsWith("<svg") && !trimmed.startsWith("<?xml")) return null;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(trimmed)}`;
}

type Phase = "list" | "starting" | "playing";

/**
 * DSSI Game Hub (FR-6): game picker, phone-gamepad QR lobby and sandboxed Game Host.
 *
 * Games run in `<iframe sandbox="allow-scripts">` loaded from the loopback-only Game Hub server,
 * so they get an opaque origin and NO access to Tauri IPC. All host <-> game traffic is
 * `postMessage` validated by `event.source === iframe.contentWindow`.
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
        background: var(--bg, #08080a);
        color: var(--text-1);
      }
      :host([open]) {
        display: block;
      }

      .hub {
        height: 100%;
        display: flex;
        flex-direction: column;
        padding: clamp(28px, 4vh, 52px) clamp(36px, 5.5vw, 84px);
        gap: clamp(20px, 3vh, 36px);
      }
      .head {
        display: flex;
        align-items: baseline;
        justify-content: space-between;
      }
      h1 {
        font-size: clamp(28px, 3vw, 40px);
        font-weight: 700;
        letter-spacing: -0.02em;
      }
      .sub {
        color: var(--text-2);
        font-size: 15px;
      }
      .grid {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
        gap: clamp(18px, 2.4vw, 32px);
        align-content: start;
        overflow: hidden;
        padding: 12px;
      }
      .card {
        position: relative;
        aspect-ratio: 16 / 10;
        border-radius: 22px;
        border: 1px solid var(--hairline);
        background: radial-gradient(90% 90% at 50% 100%, rgba(140, 92, 255, 0.18), #111114 72%);
        display: flex;
        flex-direction: column;
        justify-content: flex-end;
        padding: 20px 22px;
        gap: 6px;
        opacity: 0.72;
        transform: scale(0.985);
        transition:
          transform 300ms var(--ease-out),
          opacity 200ms ease,
          border-color 200ms ease;
        cursor: var(--cursor-pointer, pointer);
        overflow: hidden;
      }
      .card.is-focused {
        opacity: 1;
        transform: scale(1.04);
        border-color: rgba(255, 255, 255, 0.85);
        box-shadow: 0 18px 50px rgba(0, 0, 0, 0.5);
      }
      .card img.cover {
        position: absolute;
        inset: 0;
        width: 100%;
        height: 100%;
        object-fit: cover;
        opacity: 0.5;
      }
      .card .name {
        position: relative;
        font-size: 24px;
        font-weight: 700;
      }
      .card .meta {
        position: relative;
        display: flex;
        gap: 10px;
        align-items: center;
        font-size: 13px;
        color: var(--text-2);
      }
      .pill {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        height: 24px;
        padding: 0 10px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.08);
      }
      .pill svg,
      .empty svg {
        width: 14px;
        height: 14px;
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
        max-width: 520px;
        line-height: 1.6;
      }
      .empty svg {
        width: 48px;
        height: 48px;
      }
      code {
        font-family: ui-monospace, monospace;
        color: var(--text-1);
      }
      .hints {
        display: flex;
        gap: 22px;
        font-size: 13px;
        color: var(--text-3);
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

      /* ---- Game Host ---- */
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
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 28px;
        background: rgba(6, 6, 8, 0.86);
        backdrop-filter: blur(10px);
      }
      .lobby h2 {
        font-size: clamp(26px, 2.6vw, 36px);
        font-weight: 700;
      }
      .lobby p {
        color: var(--text-2);
        font-size: 16px;
      }
      .slots {
        display: flex;
        gap: clamp(24px, 4vw, 60px);
      }
      .slot {
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 14px;
      }
      .slot .tag {
        font-weight: 800;
        font-size: 18px;
        padding: 4px 14px;
        border-radius: 10px;
        color: #0a0a0c;
      }
      .slot[data-slot="1"] .tag {
        background: #4f9dff;
      }
      .slot[data-slot="2"] .tag {
        background: #ff5f6d;
      }
      .qr {
        width: clamp(180px, 18vw, 260px);
        aspect-ratio: 1;
        border-radius: 18px;
        background: #fff;
        padding: 12px;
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
        background: rgba(50, 215, 75, 0.12);
        border: 1px solid rgba(50, 215, 75, 0.5);
        color: var(--live-green);
        font-weight: 700;
        font-size: 18px;
      }
      .slot .state {
        font-size: 14px;
        color: var(--text-2);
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
        background: rgba(10, 10, 12, 0.78);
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
        this.lobbyDismissed = true;
        this.joinRequested = false;
        this.focusGameFrame();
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
      case "hello":
        this.postToGame({
          type: "init",
          game: this.session?.game ?? null,
          players: this.players,
          storage: this.session?.saveData ?? {},
        });
        break;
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
          ? raw.buttons.filter((b): b is PadButton =>
              ["a", "b", "x", "y"].includes(String(b)),
            )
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

  // ---- Render ----

  private renderList() {
    return html`
      <div class="hub">
        <div class="head">
          <h1>เกม</h1>
          <span class="sub">ใช้มือถือเป็นจอย สแกน QR Code บนจอเพื่อเข้าร่วม (1-2 คน)</span>
        </div>
        ${this.error ? html`<div class="error">${this.error}</div>` : nothing}
        ${this.games.length === 0
          ? html`
              <div class="empty">
                <svg viewBox="0 0 24 24">
                  <rect x="2.5" y="7" width="19" height="10" rx="5"></rect>
                  <path d="M7 10.5v3M5.5 12h3M15.5 11h.01M17.5 13h.01"></path>
                </svg>
                ${this.loading
                  ? html`<span>กำลังโหลดรายการเกม...</span>`
                  : html`<span>
                      ยังไม่มีเกมติดตั้ง วางโฟลเดอร์เกมที่มี <code>manifest.json</code> ไว้ใน
                      <code>~/.local/share/smarttv-launcher/games/</code> หรือกำหนด <code>DSSI_GAMES_DIR</code>
                    </span>`}
              </div>
            `
          : html`
              <div class="grid">
                ${this.games.map(
                  (g, i) => html`
                    <article
                      class="card ${i === this.focusIdx ? "is-focused" : ""}"
                      @mouseenter=${() => (this.focusIdx = i)}
                      @click=${() => void this.startGame(g)}
                    >
                      <span class="name">${g.name}</span>
                      <span class="meta">
                        <span class="pill">
                          <svg viewBox="0 0 24 24">
                            <circle cx="9" cy="8" r="3.5"></circle>
                            <path d="M2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6M16 4.8a3.5 3.5 0 0 1 0 6.4M18 14.4c2 .8 3.5 2.8 3.5 5.6"></path>
                          </svg>
                          ${g.minPlayers === g.maxPlayers ? g.maxPlayers : `${g.minPlayers}-${g.maxPlayers}`} คน
                        </span>
                        ${g.description ? html`<span>${g.description}</span>` : nothing}
                      </span>
                    </article>
                  `,
                )}
              </div>
            `}
        <div class="hints">
          <span><span class="key">Enter</span>เล่น</span>
          <span><span class="key">Esc</span>กลับ</span>
        </div>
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
                <h2>${s.game.name}</h2>
                <p>สแกน QR Code ด้วยมือถือเพื่อใช้เป็นจอย</p>
                <div class="slots">
                  ${s.slots.map(
                    (slot) => html`
                      <div class="slot" data-slot=${slot.slot}>
                        <span class="tag">P${slot.slot}</span>
                        ${isConnected(slot.slot)
                          ? html`<div class="qr done">พร้อมแล้ว</div>`
                          : html`<div class="qr">${this.renderQr(slot.url, slot.qrSvg)}</div>`}
                        <span class="state">${isConnected(slot.slot) ? "เชื่อมต่อแล้ว" : "รอผู้เล่น"}</span>
                      </div>
                    `,
                  )}
                </div>
                ${s.game.minPlayers === 1 && this.gameReady
                  ? html`<p>หรือกด Enter เพื่อเล่นด้วยรีโมท/คีย์บอร์ด</p>`
                  : nothing}
                <p>กด Esc หรือปุ่ม Back บนรีโมทเพื่อออก</p>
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
