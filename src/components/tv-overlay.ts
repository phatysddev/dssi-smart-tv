import { LitElement, css, html } from "lit";
import { customElement, query, state } from "lit/decorators.js";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  closeOverlaySettings,
  isTauriRuntime,
  onAudioStateChanged,
  onOsdHud,
  onOverlaySettingsChanged,
  onRemoteCommand,
  onRemoteTextInput,
} from "../services/ipc.ts";
import { shadowResetStyles } from "../styles/shared.ts";
import type { AudioStatus, NavKey, OsdHudPayload, RemoteAction } from "../types/index.ts";
import type { SettingsView } from "./settings-view.ts";

import "./osd-hud.ts";
import "./settings-view.ts";

const DEFAULT_AUDIO: AudioStatus = {
  volume: 70,
  muted: false,
  sinks: [],
  inputVolume: 70,
  inputMuted: false,
  sources: [],
};

const REMOTE_TO_NAV: Partial<Record<RemoteAction, NavKey>> = {
  up: "ArrowUp",
  down: "ArrowDown",
  left: "ArrowLeft",
  right: "ArrowRight",
  select: "Enter",
  back: "Escape",
  home: "Home",
};

@customElement("tv-overlay")
export class TvOverlay extends LitElement {
  @state()
  private hudVisible = false;

  @state()
  private hudPayload: OsdHudPayload | null = null;

  @state()
  private settingsOpen = false;

  @state()
  private audio: AudioStatus = DEFAULT_AUDIO;

  @query("settings-view")
  private settingsView?: SettingsView;

  private hudTimer: number | null = null;
  private unlistenHud: UnlistenFn | null = null;
  private unlistenSettings: UnlistenFn | null = null;
  private unlistenRemoteCmd: UnlistenFn | null = null;
  private unlistenAudio: UnlistenFn | null = null;
  private unlistenTextInput: UnlistenFn | null = null;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
        width: 100vw;
        height: 100vh;
        background: transparent;
      }
    `,
  ];

  connectedCallback(): void {
    super.connectedCallback();
    window.addEventListener("keydown", this.handleKeyDown);
    void this.bindListeners();
  }

  disconnectedCallback(): void {
    super.disconnectedCallback();
    window.removeEventListener("keydown", this.handleKeyDown);
    if (this.hudTimer !== null) {
      window.clearTimeout(this.hudTimer);
      this.hudTimer = null;
    }
    this.unlistenHud?.();
    this.unlistenSettings?.();
    this.unlistenRemoteCmd?.();
    this.unlistenAudio?.();
    this.unlistenTextInput?.();
  }

  private async bindListeners(): Promise<void> {
    if (!isTauriRuntime()) return;

    this.unlistenHud = await onOsdHud((payload) => {
      this.hudPayload = payload;
      this.hudVisible = true;
      if (this.hudTimer !== null) {
        window.clearTimeout(this.hudTimer);
      }
      this.hudTimer = window.setTimeout(() => {
        this.hudVisible = false;
      }, 1800);
    });

    this.unlistenSettings = await onOverlaySettingsChanged(({ open }) => {
      this.settingsOpen = open;
    });

    this.unlistenAudio = await onAudioStateChanged((status) => {
      this.audio = {
        ...status,
        sinks: status.sinks.length > 0 ? status.sinks : this.audio.sinks,
        sources: status.sources.length > 0 ? status.sources : this.audio.sources,
      };
    });

    this.unlistenRemoteCmd = await onRemoteCommand(({ action }) => {
      if (!this.settingsOpen) return;
      const navKey = REMOTE_TO_NAV[action];
      if (navKey) {
        this.settingsView?.handleNav(navKey);
      }
    });

    this.unlistenTextInput = await onRemoteTextInput(({ text }) => {
      if (!this.settingsOpen) return;
      this.settingsView?.handleTextInput(text);
    });
  }

  private readonly handleKeyDown = (e: KeyboardEvent): void => {
    if (!this.settingsOpen) return;

    if (e.key === "Tab") {
      e.preventDefault();
      return;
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
      const navKey = e.key === " " ? "Enter" : (e.key as NavKey);
      this.settingsView?.handleNav(navKey);
    }
  };

  private async handleSettingsClose(): Promise<void> {
    this.settingsOpen = false;
    await closeOverlaySettings();
  }

  render() {
    return html`
      <osd-hud .visible=${this.hudVisible} .payload=${this.hudPayload}></osd-hud>
      <settings-view
        mode="overlay"
        .open=${this.settingsOpen}
        .audio=${this.audio}
        @settings-close=${() => void this.handleSettingsClose()}
      ></settings-view>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "tv-overlay": TvOverlay;
  }
}
