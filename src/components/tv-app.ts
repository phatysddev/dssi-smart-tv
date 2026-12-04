import { LitElement, css, html } from "lit";
import { customElement, state } from "lit/decorators.js";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  closeActiveApp,
  getActiveApp,
  getAudioStatus,
  getRemoteInfo,
  isTauriRuntime,
  launchApp,
  onAppStateChanged,
  onAudioStateChanged,
  onRemoteClientsChanged,
  onRemoteCommand,
  quitLauncher,
  regenerateRemoteToken,
  setAudioSink,
  setMute,
  setVolume,
  setWindowCursorVisible,
  type AppId,
  type AudioStatus,
  type RemoteAction,
  type RemoteServerInfo,
} from "../ipc.ts";
import { shadowResetStyles } from "../styles/shared.ts";

import "./status-bar.ts";
import "./app-card.ts";
import "./remote-sheet.ts";
import "./audio-sheet.ts";
import "./exit-dialog.ts";
import "./toast-banner.ts";

type OverlayMode = null | "remote" | "audio" | "exit";
type NavKey = "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Enter" | "Escape" | "Home";

const DEFAULT_AUDIO: AudioStatus = {
  volume: 70,
  muted: false,
  sinks: [],
};

@customElement("tv-app")
export class TvApp extends LitElement {
  // 2D Spatial Navigation:
  // Row 0 = [0: Remote, 1: Audio, 2: Exit]
  // Row 1 = [0: YouTube, 1: Netflix]
  @state()
  private row: 0 | 1 = 1;

  @state()
  private col: 0 | 1 | 2 = 0;

  @state()
  private launchingApp: AppId | null = null;

  @state()
  private activeApp: AppId | null = null;

  @state()
  private overlay: OverlayMode = null;

  @state()
  private remoteIdx: 0 | 1 = 1;

  @state()
  private audioIdx = 0;

  @state()
  private exitIdx: 0 | 1 = 0;

  @state()
  private audio: AudioStatus = DEFAULT_AUDIO;

  @state()
  private remoteInfo: RemoteServerInfo | null = null;

  @state()
  private remoteConnectedCount = 0;

  @state()
  private toastMessage = "";

  @state()
  private toastVisible = false;

  private cursorTimer: number | null = null;
  private toastTimer: number | null = null;
  private unlistenAppState: UnlistenFn | null = null;
  private unlistenRemoteClients: UnlistenFn | null = null;
  private unlistenRemoteCommand: UnlistenFn | null = null;
  private unlistenAudioState: UnlistenFn | null = null;
  private isCursorCurrentlyHidden = false;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
        width: 100vw;
        height: 100vh;
      }

      /* Subtle Cinema Ambient Light */
      .ambient {
        position: fixed;
        inset: 0;
        z-index: 0;
        pointer-events: none;
        background:
          radial-gradient(65% 50% at 50% 48%, rgba(var(--ambient-rgb), var(--ambient-alpha)), transparent 75%),
          radial-gradient(100% 80% at 50% 0%, rgba(255, 255, 255, 0.025), transparent 60%);
        transition: background 600ms ease;
      }

      /* Main 10-Foot Viewport */
      .shell {
        position: relative;
        z-index: 1;
        width: 100vw;
        height: 100vh;
        display: flex;
        flex-direction: column;
        justify-content: space-between;
        padding: clamp(28px, 4vh, 52px) clamp(36px, 5.5vw, 84px);
      }

      /* Center Stage: App Tiles (FR-1.1) */
      .stage {
        flex: 1;
        display: flex;
        align-items: center;
        justify-content: center;
      }

      .app-row {
        display: grid;
        grid-template-columns: repeat(2, minmax(280px, 440px));
        gap: clamp(28px, 4vw, 52px);
        width: 100%;
        max-width: 932px;
        justify-content: center;
      }

      /* Bottom Shortcut Hints (FR-1.2, FR-1.5, FR-2.5, FR-4.2) */
      .footer-hints {
        display: flex;
        align-items: center;
        justify-content: space-between;
        font-size: 13px;
        color: var(--text-3);
        letter-spacing: 0.01em;
      }

      .hint-group {
        display: flex;
        align-items: center;
        gap: 22px;
        flex-wrap: wrap;
      }

      .hint {
        display: inline-flex;
        align-items: center;
        gap: 7px;
      }

      .key {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        height: 22px;
        padding: 0 7px;
        border-radius: 6px;
        background: rgba(255, 255, 255, 0.06);
        border: 1px solid rgba(255, 255, 255, 0.1);
        color: var(--text-2);
        font-size: 11px;
        font-weight: 600;
        letter-spacing: 0.02em;
      }

      /* Backdrop Scrim */
      .scrim {
        position: fixed;
        inset: 0;
        z-index: 20;
        background: rgba(0, 0, 0, 0.54);
        backdrop-filter: blur(12px);
        -webkit-backdrop-filter: blur(12px);
        opacity: 0;
        pointer-events: none;
        transition: opacity 240ms ease;
      }

      .scrim.is-open {
        opacity: 1;
        pointer-events: auto;
      }

      @media (max-width: 780px) {
        .app-row {
          grid-template-columns: 1fr;
          max-width: 420px;
        }
      }
    `,
  ];

  private dispatchNavigation(key: NavKey): void {
    if (key === "Home") {
      if (this.isBusy) {
        void this.handleForceCloseActiveApp();
      } else if (this.overlay !== null) {
        this.closeOverlays();
      } else {
        this.row = 1;
        this.col = 0;
        this.updateAmbientLight();
      }
      return;
    }

    // Remote QR Modal overlay
    if (this.overlay === "remote") {
      if (key === "Escape") {
        this.closeOverlays();
      } else if (key === "ArrowLeft" || key === "ArrowRight") {
        this.remoteIdx = this.remoteIdx === 0 ? 1 : 0;
      } else if (key === "Enter") {
        if (this.remoteIdx === 0) {
          void this.handleRegenerateRemoteToken();
        } else {
          this.closeOverlays();
        }
      }
      return;
    }

    // Audio Sheet overlay
    if (this.overlay === "audio") {
      const max = this.audio.sinks.length;
      if (key === "Escape") {
        this.closeOverlays();
      } else if (key === "ArrowDown") {
        this.audioIdx = Math.min(max, this.audioIdx + 1);
      } else if (key === "ArrowUp") {
        this.audioIdx = Math.max(0, this.audioIdx - 1);
      } else if (key === "ArrowLeft" && this.audioIdx === 0) {
        void this.applyVolume(this.audio.volume - 5);
      } else if (key === "ArrowRight" && this.audioIdx === 0) {
        void this.applyVolume(this.audio.volume + 5);
      } else if (key === "Enter") {
        if (this.audioIdx === 0) {
          void this.toggleMute();
        } else {
          const sink = this.audio.sinks[this.audioIdx - 1];
          if (sink) {
            void this.applySink(sink.id);
          }
        }
      }
      return;
    }

    // Exit Dialog overlay
    if (this.overlay === "exit") {
      if (key === "Escape") {
        this.closeOverlays();
      } else if (key === "ArrowLeft" || key === "ArrowRight") {
        this.exitIdx = this.exitIdx === 0 ? 1 : 0;
      } else if (key === "Enter") {
        if (this.exitIdx === 0) {
          this.closeOverlays();
        } else {
          void this.confirmExit();
        }
      }
      return;
    }

    // Home Launcher (locked while launching or active)
    if (this.isBusy) return;

    const rowLen = this.row === 0 ? 3 : 2;
    if (key === "ArrowRight") {
      this.col = ((this.col + 1) % rowLen) as 0 | 1 | 2;
      this.updateAmbientLight();
    } else if (key === "ArrowLeft") {
      this.col = ((this.col - 1 + rowLen) % rowLen) as 0 | 1 | 2;
      this.updateAmbientLight();
    } else if (key === "ArrowUp") {
      if (this.row === 1) {
        this.row = 0;
        this.col = this.col === 0 ? 0 : 1;
        this.updateAmbientLight();
      }
    } else if (key === "ArrowDown") {
      if (this.row === 0) {
        this.row = 1;
        this.col = (this.col >= 2 ? 1 : this.col) as 0 | 1;
        this.updateAmbientLight();
      }
    } else if (key === "Enter") {
      this.activateFocused();
    }
  }

  private handleRemoteAction(action: RemoteAction): void {
    // If QR modal is open and the user starts controlling from the phone, close QR modal automatically
    // so they can immediately navigate the Home Launcher.
    if (this.overlay === "remote") {
      this.closeOverlays();
      if (action === "back" || action === "home") {
        return;
      }
    }

    const map: Partial<Record<RemoteAction, NavKey>> = {
      up: "ArrowUp",
      down: "ArrowDown",
      left: "ArrowLeft",
      right: "ArrowRight",
      select: "Enter",
      back: "Escape",
      home: "Home",
    };

    const navKey = map[action];
    if (navKey) {
      this.dispatchNavigation(navKey);
    }
  }

  private readonly handleKeyDown = (e: KeyboardEvent): void => {
    // Prevent Tab from moving native DOM focus independently of 10-foot spatial focus
    if (e.key === "Tab") {
      e.preventDefault();
      return;
    }

    const lowerKey = e.key.toLowerCase();

    // Ignore key auto-repeat on action/trigger keys to avoid accidental double toggles
    if (
      e.repeat &&
      (e.key === "Enter" ||
        e.key === " " ||
        e.key === "Escape" ||
        e.key === "F12" ||
        lowerKey === "q" ||
        lowerKey === "r" ||
        lowerKey === "m")
    ) {
      e.preventDefault();
      return;
    }

    // Local fallback for F12 / Alt+Home if launcher window itself has focus while an app is active
    if (e.key === "F12" || (e.altKey && e.key === "Home")) {
      e.preventDefault();
      this.dispatchNavigation("Home");
      return;
    }

    if (this.overlay === "audio" && !e.ctrlKey && !e.altKey && !e.metaKey && lowerKey === "m") {
      e.preventDefault();
      void this.toggleMute();
      return;
    }

    // Local Home Shortcuts: Q / Ctrl+Q (Exit) and R (Remote QR) — NEVER global shortcuts
    if (!this.isBusy && this.overlay === null) {
      if (
        (e.ctrlKey && lowerKey === "q") ||
        (!e.ctrlKey && !e.altKey && !e.metaKey && lowerKey === "q")
      ) {
        e.preventDefault();
        this.openExit();
        return;
      }
      if (!e.ctrlKey && !e.altKey && !e.metaKey && lowerKey === "r") {
        e.preventDefault();
        this.openRemote();
        return;
      }
    }

    if (
      e.key === "ArrowUp" ||
      e.key === "ArrowDown" ||
      e.key === "ArrowLeft" ||
      e.key === "ArrowRight" ||
      e.key === "Enter" ||
      e.key === " " ||
      e.key === "Escape"
    ) {
      e.preventDefault();
      this.dispatchNavigation(e.key === " " ? "Enter" : (e.key as NavKey));
    }
  };

  private setCursorHiddenState(hidden: boolean): void {
    if (this.isCursorCurrentlyHidden === hidden) return;
    this.isCursorCurrentlyHidden = hidden;
    document.body.classList.toggle("cursor-hidden", hidden);
    void setWindowCursorVisible(!hidden);
  }

  private readonly wakeCursor = (): void => {
    this.setCursorHiddenState(false);
    if (this.cursorTimer !== null) {
      window.clearTimeout(this.cursorTimer);
    }
    this.cursorTimer = window.setTimeout(() => {
      if (!this.activeApp) {
        this.setCursorHiddenState(true);
      }
    }, 3000);
  };

  connectedCallback(): void {
    super.connectedCallback();
    window.addEventListener("keydown", this.handleKeyDown);
    window.addEventListener("mousemove", this.wakeCursor, { passive: true });
    window.addEventListener("mousedown", this.wakeCursor, { passive: true });
    this.wakeCursor();
    this.updateAmbientLight();
    void this.initBackend();
  }

  disconnectedCallback(): void {
    super.disconnectedCallback();
    window.removeEventListener("keydown", this.handleKeyDown);
    window.removeEventListener("mousemove", this.wakeCursor);
    window.removeEventListener("mousedown", this.wakeCursor);
    this.setCursorHiddenState(false);
    if (this.cursorTimer !== null) {
      window.clearTimeout(this.cursorTimer);
      this.cursorTimer = null;
    }
    if (this.toastTimer !== null) {
      window.clearTimeout(this.toastTimer);
      this.toastTimer = null;
    }
    if (this.unlistenAppState) {
      this.unlistenAppState();
      this.unlistenAppState = null;
    }
    if (this.unlistenRemoteClients) {
      this.unlistenRemoteClients();
      this.unlistenRemoteClients = null;
    }
    if (this.unlistenRemoteCommand) {
      this.unlistenRemoteCommand();
      this.unlistenRemoteCommand = null;
    }
    if (this.unlistenAudioState) {
      this.unlistenAudioState();
      this.unlistenAudioState = null;
    }
  }

  private get isBusy(): boolean {
    return this.launchingApp !== null || this.activeApp !== null;
  }

  private async initBackend(): Promise<void> {
    this.unlistenAppState = await onAppStateChanged(({ activeApp }) => {
      this.activeApp = activeApp;
      this.launchingApp = null;
      if (activeApp) {
        this.overlay = null;
        this.setCursorHiddenState(false);
      } else {
        this.updateAmbientLight();
        this.wakeCursor();
      }
    });

    this.unlistenRemoteClients = await onRemoteClientsChanged(({ connectedCount }) => {
      const prev = this.remoteConnectedCount;
      this.remoteConnectedCount = connectedCount;
      if (this.remoteInfo) {
        this.remoteInfo = { ...this.remoteInfo, connectedCount };
      }
      if (connectedCount > prev) {
        this.showToast("เชื่อมต่อรีโมทแล้ว");
      }
    });

    this.unlistenRemoteCommand = await onRemoteCommand(({ action }) => {
      this.handleRemoteAction(action);
    });

    this.unlistenAudioState = await onAudioStateChanged((status) => {
      this.audio = {
        volume: status.volume,
        muted: status.muted,
        sinks: status.sinks.length > 0 ? status.sinks : this.audio.sinks,
      };
      if (this.audioIdx > this.audio.sinks.length) {
        this.audioIdx = this.audio.sinks.length;
      }
    });

    if (isTauriRuntime()) {
      try {
        const current = await getActiveApp();
        if (current) {
          this.activeApp = current;
          this.launchingApp = null;
        }
      } catch {
        // Ignore initial state query errors
      }
    }

    await Promise.all([this.refreshAudio(), this.refreshRemoteInfo()]);
  }

  private async refreshAudio(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const next = await getAudioStatus();
      this.audio = next;
      if (this.audioIdx > next.sinks.length) {
        this.audioIdx = next.sinks.length;
      }
    } catch (err) {
      this.showToast(`ไม่สามารถอ่านสถานะเสียงได้: ${String(err)}`);
    }
  }

  private async refreshRemoteInfo(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const info = await getRemoteInfo();
      this.remoteInfo = info;
      this.remoteConnectedCount = info.connectedCount;
    } catch (err) {
      if (this.overlay === "remote") {
        this.showToast(`ไม่สามารถโหลดข้อมูลรีโมทได้: ${String(err)}`);
      }
    }
  }

  private async handleRegenerateRemoteToken(): Promise<void> {
    if (!isTauriRuntime()) {
      this.showToast("คำสั่งรีเซ็ตรหัสทำงานเฉพาะในแอป Tauri");
      return;
    }
    try {
      const info = await regenerateRemoteToken();
      this.remoteInfo = info;
      this.remoteConnectedCount = info.connectedCount;
      this.showToast("สร้างรหัสเชื่อมต่อใหม่แล้ว");
    } catch (err) {
      this.showToast(`สร้างรหัสเชื่อมต่อใหม่ไม่สำเร็จ: ${String(err)}`);
    }
  }

  private updateAmbientLight(): void {
    if (this.row === 1 && this.col === 0) {
      document.documentElement.style.setProperty("--ambient-rgb", "255, 0, 51");
      document.documentElement.style.setProperty("--ambient-alpha", "0.13");
    } else if (this.row === 1 && this.col === 1) {
      document.documentElement.style.setProperty("--ambient-rgb", "229, 9, 20");
      document.documentElement.style.setProperty("--ambient-alpha", "0.14");
    } else {
      document.documentElement.style.setProperty("--ambient-rgb", "255, 255, 255");
      document.documentElement.style.setProperty("--ambient-alpha", "0.05");
    }
  }

  private showToast(msg: string): void {
    this.toastMessage = msg;
    this.toastVisible = true;
    if (this.toastTimer !== null) {
      window.clearTimeout(this.toastTimer);
    }
    this.toastTimer = window.setTimeout(() => {
      this.toastVisible = false;
    }, 3200);
  }

  private activateFocused(): void {
    if (this.row === 0 && this.col === 0) {
      this.openRemote();
    } else if (this.row === 0 && this.col === 1) {
      this.openAudio();
    } else if (this.row === 0 && this.col === 2) {
      this.openExit();
    } else if (this.row === 1 && this.col === 0) {
      void this.handleLaunch("youtube");
    } else {
      void this.handleLaunch("netflix");
    }
  }

  private openRemote(): void {
    if (this.isBusy) return;
    this.overlay = "remote";
    this.remoteIdx = 1;
    void this.refreshRemoteInfo();
  }

  private openAudio(): void {
    if (this.isBusy) return;
    this.overlay = "audio";
    this.audioIdx = 0;
    void this.refreshAudio();
  }

  private openExit(): void {
    if (this.isBusy) return;
    this.overlay = "exit";
    this.exitIdx = 0;
  }

  private closeOverlays(): void {
    this.overlay = null;
    this.updateAmbientLight();
  }

  private async applyVolume(next: number): Promise<void> {
    const clamped = Math.max(0, Math.min(100, Math.round(next)));
    this.audio = { ...this.audio, volume: clamped, muted: false };
    if (!isTauriRuntime()) return;
    try {
      await setVolume(clamped);
    } catch (err) {
      this.showToast(`ปรับระดับเสียงไม่สำเร็จ: ${String(err)}`);
    }
  }

  private async toggleMute(): Promise<void> {
    const nextMuted = !this.audio.muted;
    this.audio = { ...this.audio, muted: nextMuted };
    if (!isTauriRuntime()) return;
    try {
      await setMute(nextMuted);
    } catch (err) {
      this.showToast(`สลับสถานะปิดเสียงไม่สำเร็จ: ${String(err)}`);
    }
  }

  private async applySink(sinkId: string): Promise<void> {
    this.audio = {
      ...this.audio,
      sinks: this.audio.sinks.map((s) => ({ ...s, isDefault: s.id === sinkId })),
    };
    if (!isTauriRuntime()) return;
    try {
      await setAudioSink(sinkId);
      await this.refreshAudio();
    } catch (err) {
      this.showToast(`สลับช่องสัญญาณเสียงไม่สำเร็จ: ${String(err)}`);
    }
  }

  private async handleLaunch(appId: AppId): Promise<void> {
    if (this.isBusy) return;
    this.closeOverlays();
    this.row = 1;
    this.col = appId === "youtube" ? 0 : 1;
    this.updateAmbientLight();
    this.launchingApp = appId;
    this.setCursorHiddenState(false);

    if (!isTauriRuntime()) {
      this.showToast("โหมดพรีวิวเบราว์เซอร์ (กรุณารันผ่าน Tauri เพื่อเปิดแอปจริง)");
      window.setTimeout(() => {
        this.launchingApp = null;
      }, 900);
      return;
    }

    try {
      await launchApp(appId);
    } catch (err) {
      this.launchingApp = null;
      this.activeApp = null;
      this.wakeCursor();
      this.showToast(String(err));
    }
  }

  private async handleForceCloseActiveApp(): Promise<void> {
    if (!isTauriRuntime()) {
      this.launchingApp = null;
      this.activeApp = null;
      return;
    }
    try {
      await closeActiveApp();
    } catch (err) {
      this.showToast(`ไม่สามารถปิดแอปได้: ${String(err)}`);
    } finally {
      this.launchingApp = null;
      this.activeApp = null;
      this.wakeCursor();
    }
  }

  private async confirmExit(): Promise<void> {
    this.closeOverlays();
    this.setCursorHiddenState(false);
    if (!isTauriRuntime()) {
      this.showToast("คำสั่ง quit_launcher ทำงานเฉพาะในแอป Tauri");
      return;
    }
    try {
      await quitLauncher();
    } catch (err) {
      this.showToast(`ไม่สามารถปิดโปรแกรมได้: ${String(err)}`);
    }
  }

  private handleFocusTarget(e: CustomEvent<{ row: 0 | 1; col: 0 | 1 | 2 }>): void {
    if (this.overlay || this.isBusy) return;
    this.row = e.detail.row;
    this.col = e.detail.col;
    this.updateAmbientLight();
  }

  render() {
    const ytLaunching = this.launchingApp === "youtube" || this.activeApp === "youtube";
    const nfLaunching = this.launchingApp === "netflix" || this.activeApp === "netflix";
    const ytLocked = this.isBusy && !ytLaunching;
    const nfLocked = this.isBusy && !nfLaunching;

    return html`
      <div class="ambient"></div>

      <div
        class="shell"
        @focus-target=${this.handleFocusTarget}
        @open-remote=${() => this.openRemote()}
        @open-audio=${() => this.openAudio()}
        @open-exit=${() => this.openExit()}
        @launch-request=${(e: CustomEvent<{ appId: AppId }>) => void this.handleLaunch(e.detail.appId)}
      >
        <status-bar
          .audio=${this.audio}
          .remoteFocused=${this.row === 0 && this.col === 0}
          .remoteConnectedCount=${this.remoteConnectedCount}
          .audioFocused=${this.row === 0 && this.col === 1}
          .exitFocused=${this.row === 0 && this.col === 2}
        ></status-bar>

        <main class="stage">
          <div class="app-row">
            <app-card
              appId="youtube"
              .focused=${this.row === 1 && this.col === 0}
              .launching=${ytLaunching}
              .locked=${ytLocked}
            ></app-card>

            <app-card
              appId="netflix"
              .focused=${this.row === 1 && this.col === 1}
              .launching=${nfLaunching}
              .locked=${nfLocked}
            ></app-card>
          </div>
        </main>

        <footer class="footer-hints">
          <div class="hint-group">
            <span class="hint"><span class="key">F12</span> กลับหน้าหลัก</span>
            <span class="hint"><span class="key">R</span> รีโมท</span>
            <span class="hint"><span class="key">Q</span> ออก</span>
          </div>
          <div class="hint-group">
            <span class="hint"><span class="key">←</span><span class="key">→</span> เลื่อน</span>
            <span class="hint"><span class="key">Enter</span> เปิด</span>
          </div>
        </footer>
      </div>

      <div class="scrim ${this.overlay !== null ? "is-open" : ""}" @click=${() => this.closeOverlays()}></div>

      <remote-sheet
        .open=${this.overlay === "remote"}
        .info=${this.remoteInfo}
        .connectedCount=${this.remoteConnectedCount}
        .focusIdx=${this.remoteIdx}
        @remote-focus-change=${(e: CustomEvent<{ idx: 0 | 1 }>) => {
          this.remoteIdx = e.detail.idx;
        }}
        @remote-regenerate=${() => void this.handleRegenerateRemoteToken()}
        @remote-close=${() => this.closeOverlays()}
      ></remote-sheet>

      <audio-sheet
        .open=${this.overlay === "audio"}
        .audio=${this.audio}
        .focusIdx=${this.audioIdx}
        @audio-focus-change=${(e: CustomEvent<{ idx: number }>) => {
          this.audioIdx = e.detail.idx;
        }}
        @volume-change=${(e: CustomEvent<{ volume: number }>) => void this.applyVolume(e.detail.volume)}
        @mute-toggle=${() => void this.toggleMute()}
        @sink-select=${(e: CustomEvent<{ sinkId: string }>) => void this.applySink(e.detail.sinkId)}
      ></audio-sheet>

      <exit-dialog
        .open=${this.overlay === "exit"}
        .focusIdx=${this.exitIdx}
        @exit-focus-change=${(e: CustomEvent<{ idx: 0 | 1 }>) => {
          this.exitIdx = e.detail.idx;
        }}
        @exit-cancel=${() => this.closeOverlays()}
        @exit-confirm=${() => void this.confirmExit()}
      ></exit-dialog>

      <toast-banner .message=${this.toastMessage} .visible=${this.toastVisible}></toast-banner>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "tv-app": TvApp;
  }
}
