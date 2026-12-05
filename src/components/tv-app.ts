import { LitElement, css, html } from "lit";
import { customElement, query, state } from "lit/decorators.js";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { env } from "../config/env.ts";
import { CursorIdleController } from "../controllers/cursor-idle-controller.ts";
import { SpatialNavController } from "../controllers/spatial-nav-controller.ts";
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
  onRemoteInfoChanged,
  onRemoteTextInput,
  onSettingsToggle,
  quitLauncher,
  regenerateRemoteToken,
  setAudioSink,
  setMute,
  setVolume,
} from "../services/ipc.ts";
import { shadowResetStyles } from "../styles/shared.ts";
import type { AppId, AudioStatus, FocusTarget, RemoteServerInfo } from "../types/index.ts";
import type { GameHub } from "./game-hub.ts";
import type { SettingsView } from "./settings-view.ts";

import "./status-bar.ts";
import "./app-card.ts";
import "./remote-sheet.ts";
import "./audio-sheet.ts";
import "./settings-view.ts";
import "./exit-dialog.ts";
import "./game-hub.ts";
import "./toast-banner.ts";

const DEFAULT_AUDIO: AudioStatus = {
  volume: 70,
  muted: false,
  sinks: [],
  inputVolume: 70,
  inputMuted: false,
  sources: [],
};

@customElement("tv-app")
export class TvApp extends LitElement {
  @state()
  private launchingApp: AppId | null = null;

  @state()
  private activeApp: AppId | null = null;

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

  @state()
  private documentHidden = typeof document !== "undefined" ? document.hidden : false;

  @query("settings-view")
  private settingsView?: SettingsView;

  @query("game-hub")
  private gameHub?: GameHub;

  private toastTimer: number | null = null;
  private unlistenAppState: UnlistenFn | null = null;
  private unlistenRemoteClients: UnlistenFn | null = null;
  private unlistenRemoteInfo: UnlistenFn | null = null;
  private unlistenRemoteCommand: UnlistenFn | null = null;
  private unlistenAudioState: UnlistenFn | null = null;
  private unlistenSettingsToggle: UnlistenFn | null = null;
  private unlistenRemoteTextInput: UnlistenFn | null = null;

  private readonly handleVisibilityChange = (): void => {
    this.documentHidden = document.hidden;
  };

  private readonly cursorController = new CursorIdleController(this, {
    idleMs: env.cursorIdleMs,
    shouldHide: () => !this.activeApp,
  });

  private readonly nav: SpatialNavController = new SpatialNavController(this, {
    isBusy: () => this.isBusy,
    isTextEntryActive: (): boolean =>
      this.nav.overlay === "settings" && Boolean(this.settingsView?.isPasswordModalOpen),
    getAudio: () => this.audio,
    onLaunch: (appId) => void this.handleLaunch(appId),
    onForceCloseActiveApp: () => void this.handleForceCloseActiveApp(),
    onRemoteOpened: () => void this.refreshRemoteInfo(),
    onAudioOpened: () => void this.refreshAudio(),
    onSettingsOpened: () => {
      void this.refreshAudio();
      void this.refreshRemoteInfo();
    },
    onSettingsNav: (key) => this.settingsView?.handleNav(key) ?? false,
    onGamesNav: (key) => this.gameHub?.handleNav(key) ?? false,
    onRegenerateRemoteToken: () => void this.handleRegenerateRemoteToken(),
    onVolumeChange: (next) => void this.applyVolume(next),
    onMuteToggle: () => void this.toggleMute(),
    onSinkSelect: (sinkId) => void this.applySink(sinkId),
    onConfirmExit: () => void this.confirmExit(),
  });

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

      .ambient.is-suspended {
        transition: none;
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

      .shell.is-suspended,
      .shell.is-suspended * {
        animation: none !important;
        transition: none !important;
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
        grid-template-columns: repeat(4, minmax(190px, 340px));
        gap: clamp(18px, 2.2vw, 32px);
        width: 100%;
        max-width: 1460px;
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

      /* Backdrop Scrim (no blur rendered while closed) */
      .scrim {
        position: fixed;
        inset: 0;
        z-index: 20;
        background: rgba(0, 0, 0, 0.68);
        backdrop-filter: none;
        -webkit-backdrop-filter: none;
        opacity: 0;
        visibility: hidden;
        pointer-events: none;
        transition:
          opacity 200ms ease,
          visibility 0s linear 200ms;
      }

      .scrim.is-open {
        opacity: 1;
        visibility: visible;
        pointer-events: auto;
        backdrop-filter: blur(8px);
        -webkit-backdrop-filter: blur(8px);
        transition:
          opacity 200ms ease,
          visibility 0s linear 0s;
      }

      @media (max-width: 1100px) {
        .app-row {
          grid-template-columns: repeat(2, minmax(200px, 360px));
          max-width: 760px;
        }
      }

      @media (max-width: 640px) {
        .app-row {
          grid-template-columns: 1fr;
          max-width: 420px;
        }
      }
    `,
  ];

  connectedCallback(): void {
    super.connectedCallback();
    document.addEventListener("visibilitychange", this.handleVisibilityChange);
    void this.initBackend();
  }

  disconnectedCallback(): void {
    super.disconnectedCallback();
    document.removeEventListener("visibilitychange", this.handleVisibilityChange);
    if (this.toastTimer !== null) {
      window.clearTimeout(this.toastTimer);
      this.toastTimer = null;
    }
    this.unlistenAppState?.();
    this.unlistenAppState = null;
    this.unlistenRemoteClients?.();
    this.unlistenRemoteClients = null;
    this.unlistenRemoteInfo?.();
    this.unlistenRemoteInfo = null;
    this.unlistenRemoteCommand?.();
    this.unlistenRemoteCommand = null;
    this.unlistenAudioState?.();
    this.unlistenAudioState = null;
    this.unlistenSettingsToggle?.();
    this.unlistenSettingsToggle = null;
    this.unlistenRemoteTextInput?.();
    this.unlistenRemoteTextInput = null;
  }

  private get isBusy(): boolean {
    return this.launchingApp !== null || this.activeApp !== null;
  }

  private get isSuspended(): boolean {
    return this.activeApp !== null || this.documentHidden;
  }

  private async initBackend(): Promise<void> {
    this.unlistenAppState = await onAppStateChanged(({ activeApp }) => {
      this.activeApp = activeApp;
      this.launchingApp = null;
      if (activeApp) {
        this.nav.closeOverlays();
        this.cursorController.show();
      } else {
        this.nav.updateAmbientLight();
        this.cursorController.wake();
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

    this.unlistenRemoteInfo = await onRemoteInfoChanged((info) => {
      this.remoteInfo = info;
      this.remoteConnectedCount = info.connectedCount;
    });

    this.unlistenRemoteCommand = await onRemoteCommand(({ action }) => {
      this.nav.handleRemoteAction(action);
    });

    this.unlistenAudioState = await onAudioStateChanged((status) => {
      this.audio = {
        volume: status.volume,
        muted: status.muted,
        sinks: status.sinks.length > 0 ? status.sinks : this.audio.sinks,
        inputVolume: status.inputVolume,
        inputMuted: status.inputMuted,
        sources: status.sources.length > 0 ? status.sources : this.audio.sources,
      };
      this.nav.clampAudioIdx(this.audio.sinks.length);
    });

    this.unlistenSettingsToggle = await onSettingsToggle(() => {
      this.nav.toggleSettings();
    });

    this.unlistenRemoteTextInput = await onRemoteTextInput(({ text }) => {
      if (this.nav.overlay === "settings") {
        this.settingsView?.handleTextInput(text);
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
      this.nav.clampAudioIdx(next.sinks.length);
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
      if (this.nav.overlay === "remote") {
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
    this.nav.closeOverlays();
    this.nav.focusAppCard(appId);
    this.launchingApp = appId;
    this.cursorController.show();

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
      this.cursorController.wake();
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
      this.cursorController.wake();
    }
  }

  private async confirmExit(): Promise<void> {
    this.nav.closeOverlays();
    this.cursorController.show();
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

  private handleFocusTarget(e: CustomEvent<FocusTarget>): void {
    this.nav.setFocusTarget(e.detail.row, e.detail.col);
  }

  render() {
    const ytLaunching = this.launchingApp === "youtube" || this.activeApp === "youtube";
    const nfLaunching = this.launchingApp === "netflix" || this.activeApp === "netflix";
    const musicLaunching = this.launchingApp === "music" || this.activeApp === "music";
    const ytLocked = this.isBusy && !ytLaunching;
    const nfLocked = this.isBusy && !nfLaunching;
    const musicLocked = this.isBusy && !musicLaunching;

    const suspended = this.isSuspended;

    return html`
      <div class="ambient ${suspended ? "is-suspended" : ""}"></div>

      <div
        class="shell ${suspended ? "is-suspended" : ""}"
        @focus-target=${this.handleFocusTarget}
        @open-remote=${() => this.nav.openRemote()}
        @open-audio=${() => this.nav.openAudio()}
        @open-settings=${() => this.nav.openSettings()}
        @open-exit=${() => this.nav.openExit()}
        @open-games=${() => this.nav.openGames()}
        @launch-request=${(e: CustomEvent<{ appId: AppId }>) => void this.handleLaunch(e.detail.appId)}
      >
        <status-bar
          .appTitle=${env.appTitle}
          .audio=${this.audio}
          .remoteFocused=${this.nav.row === 0 && this.nav.col === 0}
          .remoteConnectedCount=${this.remoteConnectedCount}
          .audioFocused=${this.nav.row === 0 && this.nav.col === 1}
          .settingsFocused=${this.nav.row === 0 && this.nav.col === 2}
          .exitFocused=${this.nav.row === 0 && this.nav.col === 3}
          .paused=${suspended}
        ></status-bar>

        <main class="stage">
          <div class="app-row">
            <app-card
              appId="youtube"
              .focused=${this.nav.row === 1 && this.nav.col === 0}
              .launching=${ytLaunching}
              .locked=${ytLocked}
              .paused=${suspended}
            ></app-card>

            <app-card
              appId="netflix"
              .focused=${this.nav.row === 1 && this.nav.col === 1}
              .launching=${nfLaunching}
              .locked=${nfLocked}
              .paused=${suspended}
            ></app-card>

            <app-card
              appId="music"
              .focused=${this.nav.row === 1 && this.nav.col === 2}
              .launching=${musicLaunching}
              .locked=${musicLocked}
              .paused=${suspended}
            ></app-card>

            <app-card
              appId="games"
              .focused=${this.nav.row === 1 && this.nav.col === 3}
              .locked=${this.isBusy}
              .paused=${suspended}
            ></app-card>
          </div>
        </main>

        <footer class="footer-hints">
          <div class="hint-group">
            <span class="hint"><span class="key">F12</span> กลับหน้าหลัก</span>
            <span class="hint"><span class="key">R</span> รีโมท</span>
            <span class="hint"><span class="key">S</span> ตั้งค่า</span>
            <span class="hint"><span class="key">Q</span> ออก</span>
          </div>
          <div class="hint-group">
            <span class="hint"><span class="key">←</span><span class="key">→</span> เลื่อน</span>
            <span class="hint"><span class="key">Enter</span> เปิด</span>
          </div>
        </footer>
      </div>

      <div
        class="scrim ${this.nav.overlay !== null ? "is-open" : ""}"
        @click=${() => this.nav.closeOverlays()}
      ></div>

      <remote-sheet
        .open=${this.nav.overlay === "remote"}
        .info=${this.remoteInfo}
        .connectedCount=${this.remoteConnectedCount}
        .focusIdx=${this.nav.remoteIdx}
        @remote-focus-change=${(e: CustomEvent<{ idx: 0 | 1 }>) => this.nav.setRemoteIdx(e.detail.idx)}
        @remote-regenerate=${() => void this.handleRegenerateRemoteToken()}
        @remote-close=${() => this.nav.closeOverlays()}
      ></remote-sheet>

      <audio-sheet
        .open=${this.nav.overlay === "audio"}
        .audio=${this.audio}
        .focusIdx=${this.nav.audioIdx}
        @audio-focus-change=${(e: CustomEvent<{ idx: number }>) => this.nav.setAudioIdx(e.detail.idx)}
        @volume-change=${(e: CustomEvent<{ volume: number }>) => void this.applyVolume(e.detail.volume)}
        @mute-toggle=${() => void this.toggleMute()}
        @sink-select=${(e: CustomEvent<{ sinkId: string }>) => void this.applySink(e.detail.sinkId)}
      ></audio-sheet>

      <settings-view
        mode="fullscreen"
        .open=${this.nav.overlay === "settings"}
        .audio=${this.audio}
        .remoteInfo=${this.remoteInfo}
        .remoteConnectedCount=${this.remoteConnectedCount}
        @settings-close=${() => this.nav.closeOverlays()}
      ></settings-view>

      <exit-dialog
        .open=${this.nav.overlay === "exit"}
        .focusIdx=${this.nav.exitIdx}
        @exit-focus-change=${(e: CustomEvent<{ idx: 0 | 1 }>) => this.nav.setExitIdx(e.detail.idx)}
        @exit-cancel=${() => this.nav.closeOverlays()}
        @exit-confirm=${() => void this.confirmExit()}
      ></exit-dialog>

      <game-hub
        .open=${this.nav.overlay === "games"}
        @games-close=${() => this.nav.closeOverlays()}
      ></game-hub>

      <toast-banner .message=${this.toastMessage} .visible=${this.toastVisible}></toast-banner>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "tv-app": TvApp;
  }
}
