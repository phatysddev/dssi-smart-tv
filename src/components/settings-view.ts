import { LitElement, css, html, nothing, type PropertyValues } from "lit";
import { customElement, property, state } from "lit/decorators.js";
import {
  connectBluetoothDevice,
  connectWifi,
  disconnectBluetoothDevice,
  disconnectWifi,
  getAudioStatus,
  getBluetoothStatus,
  getRemoteInfo,
  getWifiStatus,
  isTauriRuntime,
  regenerateRemoteToken,
  scanBluetoothDevices,
  setAudioSink,
  setAudioSource,
  setBluetoothPower,
  setInputMute,
  setInputVolume,
  setMute,
  setVolume,
  setWifiEnabled,
} from "../services/ipc.ts";
import { shadowResetStyles } from "../styles/shared.ts";
import type {
  AudioStatus,
  BluetoothDevice,
  BluetoothStatus,
  NavKey,
  RemoteServerInfo,
  SettingsTab,
  WifiNetwork,
  WifiStatus,
} from "../types/index.ts";
import {
  iconArrowLeft,
  iconBluetooth,
  iconCheck,
  iconEye,
  iconKeyboard,
  iconLock,
  iconMic,
  iconRefresh,
  iconSmartphone,
  iconSpeaker,
  iconWifiBars,
} from "./icons.ts";

type FocusZone = "nav" | "content" | "password";

type ContentItem =
  | { kind: "out-vol" }
  | { kind: "sink"; id: string }
  | { kind: "in-vol" }
  | { kind: "source"; id: string }
  | { kind: "wifi-toggle" }
  | { kind: "wifi-rescan" }
  | { kind: "wifi-net"; network: WifiNetwork }
  | { kind: "bt-toggle" }
  | { kind: "bt-scan" }
  | { kind: "bt-dev"; device: BluetoothDevice }
  | { kind: "remote-regen" };

const OSK_LOWER: string[][] = [
  ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
  ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
  ["a", "s", "d", "f", "g", "h", "j", "k", "l", "-"],
  ["SHIFT", "z", "x", "c", "v", "b", "n", "m", "_", "DEL"],
  ["SYM", "SPACE", ".", "@", "SHOW", "CANCEL", "CONNECT"],
];

const OSK_UPPER: string[][] = [
  ["!", "@", "#", "$", "%", "^", "&", "*", "(", ")"],
  ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
  ["A", "S", "D", "F", "G", "H", "J", "K", "L", "+"],
  ["SHIFT", "Z", "X", "C", "V", "B", "N", "M", "/", "DEL"],
  ["SYM", "SPACE", ":", "?", "SHOW", "CANCEL", "CONNECT"],
];

const DEFAULT_AUDIO: AudioStatus = {
  volume: 70,
  muted: false,
  sinks: [],
  inputVolume: 70,
  inputMuted: false,
  sources: [],
};

const DEFAULT_WIFI: WifiStatus = {
  supported: true,
  enabled: false,
  currentSsid: null,
  ipAddress: null,
  networks: [],
};

const DEFAULT_BLUETOOTH: BluetoothStatus = {
  supported: true,
  powered: false,
  scanning: false,
  devices: [],
};

@customElement("settings-view")
export class SettingsView extends LitElement {
  @property({ type: Boolean })
  open = false;

  @property({ type: String })
  mode: "fullscreen" | "overlay" = "fullscreen";

  @property({ type: Object })
  audio: AudioStatus = DEFAULT_AUDIO;

  @property({ type: Object })
  remoteInfo: RemoteServerInfo | null = null;

  @property({ type: Number })
  remoteConnectedCount = 0;

  @state()
  private activeTab: SettingsTab = "audio";

  @state()
  private focusZone: FocusZone = "nav";

  @state()
  private navIdx = 0; // -1 = Back button in fullscreen mode, 0..N = categories/tabs

  @state()
  private contentIdx = 0;

  @state()
  private wifi: WifiStatus = DEFAULT_WIFI;

  @state()
  private bluetooth: BluetoothStatus = DEFAULT_BLUETOOTH;

  @state()
  private wifiLoading = false;

  @state()
  private wifiConnectingSsid: string | null = null;

  @state()
  private btLoading = false;

  @state()
  private btScanning = false;

  @state()
  private btBusyMac: string | null = null;

  @state()
  private statusMessage = "";

  // Wi-Fi Password Dialog State
  @state()
  private passwordSsid: string | null = null;

  @state()
  private passwordValue = "";

  @state()
  private passwordVisible = false;

  @state()
  private oskUpper = false;

  @state()
  private oskRow = 4;

  @state()
  private oskCol = 6; // Default focus on CONNECT when password arrives

  private statusTimer: number | null = null;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
      }

      /* ---------------- Fullscreen 10-Foot Settings ---------------- */
      .fs-root {
        position: fixed;
        inset: 0;
        z-index: 30;
        background: #08080a;
        color: #f5f5f7;
        display: flex;
        flex-direction: column;
        padding: clamp(28px, 4vh, 48px) clamp(36px, 5vw, 76px);
        opacity: 0;
        visibility: hidden;
        pointer-events: none;
        transform: scale(0.985);
        transition:
          opacity 220ms ease,
          transform 260ms var(--ease-out, cubic-bezier(0.19, 1, 0.22, 1)),
          visibility 0s linear 220ms;
      }

      .fs-root.is-open {
        opacity: 1;
        visibility: visible;
        pointer-events: auto;
        transform: scale(1);
        transition:
          opacity 220ms ease,
          transform 260ms var(--ease-out, cubic-bezier(0.19, 1, 0.22, 1)),
          visibility 0s linear 0s;
      }

      .fs-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding-bottom: 24px;
        border-bottom: 1px solid rgba(255, 255, 255, 0.09);
        margin-bottom: 28px;
      }

      .fs-header-left {
        display: flex;
        align-items: center;
        gap: 18px;
      }

      .back-btn {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        height: 44px;
        padding: 0 18px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.05);
        border: 1px solid rgba(255, 255, 255, 0.09);
        color: #f5f5f7;
        font-family: inherit;
        font-size: 14px;
        font-weight: 500;
        cursor: pointer;
        outline: none;
        transition: transform 200ms ease, background 160ms ease, color 160ms ease;
      }

      .back-btn.is-focused {
        background: #f5f5f7;
        border-color: #f5f5f7;
        color: #08080a;
        transform: scale(1.04);
      }

      .fs-title {
        font-size: 26px;
        font-weight: 600;
        letter-spacing: -0.025em;
      }

      .fs-hint {
        font-size: 13px;
        color: rgba(245, 245, 247, 0.45);
      }

      .fs-body {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: 280px 1fr;
        gap: 44px;
      }

      .fs-sidebar {
        display: flex;
        flex-direction: column;
        gap: 8px;
      }

      .cat-btn {
        display: flex;
        align-items: center;
        justify-content: space-between;
        height: 58px;
        padding: 0 20px;
        border-radius: 16px;
        background: transparent;
        border: 1px solid transparent;
        color: rgba(245, 245, 247, 0.62);
        font-family: inherit;
        font-size: 17px;
        font-weight: 500;
        cursor: pointer;
        outline: none;
        transition:
          transform 200ms var(--ease-out, cubic-bezier(0.19, 1, 0.22, 1)),
          background 160ms ease,
          color 160ms ease,
          border-color 160ms ease;
      }

      .cat-btn.is-active {
        background: rgba(255, 255, 255, 0.07);
        border-color: rgba(255, 255, 255, 0.09);
        color: #f5f5f7;
      }

      .cat-btn.is-focused {
        background: #f5f5f7;
        border-color: #f5f5f7;
        color: #08080a;
        transform: scale(1.025);
      }

      .cat-left {
        display: inline-flex;
        align-items: center;
        gap: 14px;
      }

      .fs-content {
        min-height: 0;
        overflow-y: auto;
        padding: 4px 10px 24px 4px;
        max-width: 780px;
      }

      /* ---------------- Slide-Over Overlay Settings ---------------- */
      .ov-backdrop {
        position: fixed;
        inset: 0;
        z-index: 28;
        background: rgba(0, 0, 0, 0.38);
        opacity: 0;
        visibility: hidden;
        pointer-events: none;
        transition: opacity 220ms ease, visibility 0s linear 220ms;
      }

      .ov-backdrop.is-open {
        opacity: 1;
        visibility: visible;
        pointer-events: auto;
        transition: opacity 220ms ease, visibility 0s linear 0s;
      }

      .ov-sheet {
        position: fixed;
        top: 20px;
        right: 20px;
        bottom: 20px;
        width: min(420px, calc(100vw - 40px));
        z-index: 32;
        border-radius: 26px;
        background: rgba(20, 20, 24, 0.92);
        border: 1px solid rgba(255, 255, 255, 0.11);
        box-shadow: 0 28px 80px rgba(0, 0, 0, 0.72);
        backdrop-filter: blur(28px);
        -webkit-backdrop-filter: blur(28px);
        color: #f5f5f7;
        padding: 24px;
        display: flex;
        flex-direction: column;
        gap: 18px;
        visibility: hidden;
        pointer-events: none;
        transform: translateX(calc(100% + 40px));
        transition:
          transform 320ms var(--ease-out, cubic-bezier(0.19, 1, 0.22, 1)),
          visibility 0s linear 320ms;
      }

      .ov-sheet.is-open {
        visibility: visible;
        pointer-events: auto;
        transform: translateX(0);
        transition:
          transform 320ms var(--ease-out, cubic-bezier(0.19, 1, 0.22, 1)),
          visibility 0s linear 0s;
      }

      .ov-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
      }

      .ov-title {
        font-size: 20px;
        font-weight: 600;
        letter-spacing: -0.02em;
      }

      .ov-close-pill {
        font-size: 12px;
        color: rgba(245, 245, 247, 0.56);
        padding: 5px 11px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.05);
        border: 1px solid rgba(255, 255, 255, 0.09);
        cursor: pointer;
      }

      .ov-tabs {
        display: grid;
        grid-template-columns: repeat(3, 1fr);
        gap: 6px;
        padding: 4px;
        border-radius: 14px;
        background: #121215;
        border: 1px solid rgba(255, 255, 255, 0.09);
      }

      .ov-tab {
        height: 38px;
        border-radius: 10px;
        border: none;
        background: transparent;
        color: rgba(245, 245, 247, 0.56);
        font-family: inherit;
        font-size: 13px;
        font-weight: 500;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 7px;
        cursor: pointer;
        outline: none;
        transition: background 150ms ease, color 150ms ease;
      }

      .ov-tab.is-active {
        background: rgba(255, 255, 255, 0.1);
        color: #f5f5f7;
      }

      .ov-tab.is-focused {
        background: #f5f5f7;
        color: #08080a;
        font-weight: 600;
      }

      .ov-content {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 2px 4px 12px;
      }

      /* ---------------- Shared Settings Controls ---------------- */
      .panel {
        display: flex;
        flex-direction: column;
        gap: 22px;
      }

      .section-block {
        display: flex;
        flex-direction: column;
        gap: 10px;
      }

      .section-label {
        font-size: 12px;
        font-weight: 600;
        letter-spacing: 0.08em;
        text-transform: uppercase;
        color: rgba(245, 245, 247, 0.42);
      }

      .vol-card {
        padding: 16px 18px;
        border-radius: 16px;
        background: #121215;
        border: 1px solid rgba(255, 255, 255, 0.09);
        display: flex;
        flex-direction: column;
        gap: 12px;
        transition: background 160ms ease, border-color 160ms ease, color 160ms ease;
      }

      .vol-card.is-focused {
        background: #f5f5f7;
        border-color: #f5f5f7;
        color: #08080a;
      }

      .vol-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        cursor: pointer;
      }

      .vol-title-group {
        display: inline-flex;
        align-items: center;
        gap: 10px;
        font-size: 15px;
        font-weight: 500;
      }

      .vol-right {
        display: inline-flex;
        align-items: center;
        gap: 10px;
      }

      .vol-val {
        font-size: 20px;
        font-weight: 600;
        font-variant-numeric: tabular-nums;
      }

      .vol-hint {
        font-size: 12px;
        color: rgba(245, 245, 247, 0.5);
      }

      .vol-card.is-focused .vol-hint {
        color: rgba(8, 8, 10, 0.62);
      }

      .vol-track {
        height: 7px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.14);
        overflow: hidden;
        cursor: pointer;
      }

      .vol-card.is-focused .vol-track {
        background: rgba(8, 8, 10, 0.18);
      }

      .vol-fill {
        height: 100%;
        border-radius: 999px;
        background: #f5f5f7;
        transition: width 90ms ease;
      }

      .vol-card.is-focused .vol-fill {
        background: #08080a;
      }

      .list-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 14px;
        padding: 14px 16px;
        border-radius: 14px;
        background: #121215;
        border: 1px solid rgba(255, 255, 255, 0.09);
        color: #f5f5f7;
        cursor: pointer;
        transition:
          transform 180ms var(--ease-out, cubic-bezier(0.19, 1, 0.22, 1)),
          background 150ms ease,
          border-color 150ms ease,
          color 150ms ease;
      }

      .list-row.is-focused {
        background: #f5f5f7;
        border-color: #f5f5f7;
        color: #08080a;
        transform: scale(1.015);
      }

      .row-main {
        display: flex;
        align-items: center;
        gap: 12px;
        min-width: 0;
        flex: 1;
      }

      .row-text {
        display: flex;
        flex-direction: column;
        gap: 2px;
        min-width: 0;
      }

      .row-title {
        font-size: 15px;
        font-weight: 500;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }

      .row-sub {
        font-size: 12px;
        color: rgba(245, 245, 247, 0.5);
        font-variant-numeric: tabular-nums;
      }

      .list-row.is-focused .row-sub {
        color: rgba(8, 8, 10, 0.65);
      }

      .row-right {
        display: inline-flex;
        align-items: center;
        gap: 10px;
        flex-shrink: 0;
        font-size: 13px;
        font-variant-numeric: tabular-nums;
      }

      .switch-pill {
        width: 44px;
        height: 24px;
        border-radius: 999px;
        padding: 2px;
        background: rgba(255, 255, 255, 0.16);
        display: flex;
        align-items: center;
        transition: background 180ms ease;
      }

      .switch-pill.is-on {
        background: #32d74b;
      }

      .switch-knob {
        width: 20px;
        height: 20px;
        border-radius: 50%;
        background: #f5f5f7;
        transform: translateX(0);
        transition: transform 180ms ease;
      }

      .switch-pill.is-on .switch-knob {
        transform: translateX(20px);
      }

      .badge {
        font-size: 11px;
        font-weight: 600;
        padding: 3px 9px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.12);
      }

      .list-row.is-focused .badge {
        background: rgba(8, 8, 10, 0.1);
        border-color: rgba(8, 8, 10, 0.2);
      }

      .empty-note {
        font-size: 14px;
        color: rgba(245, 245, 247, 0.45);
        padding: 12px 4px;
      }

      .status-banner {
        padding: 10px 14px;
        border-radius: 12px;
        background: rgba(255, 255, 255, 0.06);
        border: 1px solid rgba(255, 255, 255, 0.1);
        font-size: 13px;
        color: #f5f5f7;
      }

      .remote-card {
        padding: 22px;
        border-radius: 18px;
        background: #121215;
        border: 1px solid rgba(255, 255, 255, 0.09);
        display: flex;
        align-items: center;
        gap: 24px;
      }

      .qr-box {
        width: 156px;
        height: 156px;
        padding: 10px;
        border-radius: 16px;
        background: #ffffff;
        flex-shrink: 0;
        display: flex;
        align-items: center;
        justify-content: center;
      }

      .qr-box img {
        width: 100%;
        height: 100%;
        display: block;
      }

      .remote-meta {
        display: flex;
        flex-direction: column;
        gap: 8px;
        min-width: 0;
      }

      .remote-url {
        font-size: 13px;
        color: rgba(245, 245, 247, 0.62);
        word-break: break-all;
        font-variant-numeric: tabular-nums;
      }

      .remote-token {
        font-size: 20px;
        font-weight: 600;
        letter-spacing: 0.16em;
        font-variant-numeric: tabular-nums;
      }

      .ov-footer {
        margin-top: auto;
        padding-top: 8px;
        border-top: 1px solid rgba(255, 255, 255, 0.09);
        display: flex;
        justify-content: space-between;
        font-size: 12px;
        color: rgba(245, 245, 247, 0.42);
      }

      /* ---------------- Wi-Fi Password Modal + OSK ---------------- */
      .pw-backdrop {
        position: fixed;
        inset: 0;
        z-index: 50;
        background: rgba(0, 0, 0, 0.78);
        backdrop-filter: blur(12px);
        -webkit-backdrop-filter: blur(12px);
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 24px;
      }

      .pw-dialog {
        width: min(560px, 100%);
        border-radius: 24px;
        background: #121215;
        border: 1px solid rgba(255, 255, 255, 0.14);
        box-shadow: 0 32px 90px rgba(0, 0, 0, 0.85);
        padding: 24px;
        display: flex;
        flex-direction: column;
        gap: 16px;
        color: #f5f5f7;
      }

      .pw-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
      }

      .pw-title {
        font-size: 18px;
        font-weight: 600;
      }

      .pw-remote-tip {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        font-size: 12px;
        color: rgba(245, 245, 247, 0.56);
      }

      .pw-input-row {
        display: flex;
        align-items: center;
        gap: 10px;
        padding: 0 14px;
        height: 48px;
        border-radius: 14px;
        background: #08080a;
        border: 1px solid rgba(255, 255, 255, 0.16);
      }

      .pw-input {
        flex: 1;
        min-width: 0;
        border: none;
        background: transparent;
        color: #f5f5f7;
        font-family: inherit;
        font-size: 16px;
        outline: none;
        user-select: text;
        -webkit-user-select: text;
      }

      .osk-grid {
        display: flex;
        flex-direction: column;
        gap: 6px;
      }

      .osk-row {
        display: grid;
        grid-template-columns: repeat(10, 1fr);
        gap: 6px;
      }

      .osk-row.is-actions {
        grid-template-columns: 1.2fr 1.6fr 0.8fr 0.8fr 1.1fr 1.4fr 1.6fr;
      }

      .osk-key {
        height: 38px;
        border-radius: 10px;
        border: 1px solid rgba(255, 255, 255, 0.09);
        background: rgba(255, 255, 255, 0.05);
        color: #f5f5f7;
        font-family: inherit;
        font-size: 13px;
        font-weight: 500;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        outline: none;
      }

      .osk-key.is-focused {
        background: #f5f5f7;
        border-color: #f5f5f7;
        color: #08080a;
        font-weight: 600;
      }
    `,
  ];

  get isPasswordModalOpen(): boolean {
    return this.passwordSsid !== null;
  }

  protected updated(changed: PropertyValues<this>): void {
    if (changed.has("open")) {
      if (this.open) {
        this.focusZone = "nav";
        this.navIdx = 0;
        this.contentIdx = 0;
        this.passwordSsid = null;
        this.passwordValue = "";
        if (this.mode === "overlay" && this.activeTab === "remote") {
          this.activeTab = "audio";
        }
        void this.refreshAll();
      } else {
        this.passwordSsid = null;
        this.passwordValue = "";
      }
    }

    if (changed.has("mode") && this.mode === "overlay" && this.activeTab === "remote") {
      this.activeTab = "audio";
      this.navIdx = 0;
    }

    if (this.open && this.focusZone === "content") {
      const focused = this.renderRoot.querySelector<HTMLElement>(".is-focused");
      focused?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }

  private get tabs(): SettingsTab[] {
    return this.mode === "fullscreen"
      ? ["audio", "wifi", "bluetooth", "remote"]
      : ["audio", "wifi", "bluetooth"];
  }

  private get contentItems(): ContentItem[] {
    if (this.activeTab === "audio") {
      const items: ContentItem[] = [{ kind: "out-vol" }];
      for (const s of this.audio.sinks) {
        items.push({ kind: "sink", id: s.id });
      }
      items.push({ kind: "in-vol" });
      for (const s of this.audio.sources) {
        items.push({ kind: "source", id: s.id });
      }
      return items;
    }

    if (this.activeTab === "wifi") {
      const items: ContentItem[] = [{ kind: "wifi-toggle" }];
      if (this.wifi.enabled && this.wifi.supported) {
        items.push({ kind: "wifi-rescan" });
        for (const network of this.wifi.networks) {
          items.push({ kind: "wifi-net", network });
        }
      }
      return items;
    }

    if (this.activeTab === "bluetooth") {
      const items: ContentItem[] = [{ kind: "bt-toggle" }];
      if (this.bluetooth.powered && this.bluetooth.supported) {
        items.push({ kind: "bt-scan" });
        for (const device of this.bluetooth.devices) {
          items.push({ kind: "bt-dev", device });
        }
      }
      return items;
    }

    return [{ kind: "remote-regen" }];
  }

  private setNotice(msg: string): void {
    this.statusMessage = msg;
    if (this.statusTimer !== null) {
      window.clearTimeout(this.statusTimer);
    }
    this.statusTimer = window.setTimeout(() => {
      this.statusMessage = "";
    }, 3200);
  }

  private async refreshAll(): Promise<void> {
    await Promise.all([
      this.refreshAudio(),
      this.refreshWifi(false),
      this.refreshBluetooth(),
      this.mode === "fullscreen" ? this.refreshRemote() : Promise.resolve(),
    ]);
  }

  private async refreshAudio(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const next = await getAudioStatus();
      this.audio = next;
    } catch {
      // keep previous audio snapshot
    }
  }

  private async refreshRemote(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const info = await getRemoteInfo();
      this.remoteInfo = info;
      this.remoteConnectedCount = info.connectedCount;
    } catch {
      // ignore
    }
  }

  private async refreshWifi(rescan: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    this.wifiLoading = true;
    try {
      this.wifi = await getWifiStatus(rescan);
    } catch (err) {
      this.setNotice(String(err));
    } finally {
      this.wifiLoading = false;
      this.clampContentIndex();
    }
  }

  private async refreshBluetooth(): Promise<void> {
    if (!isTauriRuntime()) return;
    this.btLoading = true;
    try {
      this.bluetooth = await getBluetoothStatus();
    } catch (err) {
      this.setNotice(String(err));
    } finally {
      this.btLoading = false;
      this.clampContentIndex();
    }
  }

  private clampContentIndex(): void {
    const len = this.contentItems.length;
    if (len === 0) {
      this.contentIdx = 0;
    } else if (this.contentIdx >= len) {
      this.contentIdx = len - 1;
    }
  }

  private requestClose(): void {
    this.dispatchEvent(new CustomEvent("settings-close", { bubbles: true, composed: true }));
  }

  /** Receives text/password from Mobile Web Remote when Wi-Fi password modal is open. */
  public handleTextInput(text: string): void {
    if (!this.open || !this.passwordSsid) return;
    this.passwordValue = text;
    this.oskRow = 4;
    this.oskCol = 6; // Focus CONNECT
    this.setNotice("รับรหัสผ่านจากรีโมทมือถือแล้ว กด เชื่อมต่อ");
  }

  /** Handles 2D spatial navigation inside Settings (returns true if consumed). */
  public handleNav(key: NavKey): boolean {
    if (!this.open) return false;

    if (key === "Home") {
      this.requestClose();
      return true;
    }

    if (this.passwordSsid !== null) {
      this.handlePasswordNav(key);
      return true;
    }

    if (key === "Escape") {
      this.requestClose();
      return true;
    }

    const tabs = this.tabs;
    const items = this.contentItems;

    if (this.mode === "fullscreen") {
      if (this.focusZone === "nav") {
        if (key === "ArrowUp") {
          this.navIdx = Math.max(-1, this.navIdx - 1);
          if (this.navIdx >= 0) this.switchTab(tabs[this.navIdx]);
        } else if (key === "ArrowDown") {
          this.navIdx = Math.min(tabs.length - 1, this.navIdx + 1);
          if (this.navIdx >= 0) this.switchTab(tabs[this.navIdx]);
        } else if (key === "ArrowRight") {
          if (this.navIdx < 0) this.navIdx = 0;
          this.switchTab(tabs[this.navIdx]);
          this.focusZone = "content";
          this.contentIdx = 0;
        } else if (key === "Enter") {
          if (this.navIdx < 0) {
            this.requestClose();
          } else {
            this.switchTab(tabs[this.navIdx]);
            this.focusZone = "content";
            this.contentIdx = 0;
          }
        }
        return true;
      }

      // focusZone === "content" in fullscreen
      const current = items[this.contentIdx];
      if (key === "ArrowUp") {
        if (this.contentIdx > 0) {
          this.contentIdx -= 1;
        } else {
          this.focusZone = "nav";
        }
      } else if (key === "ArrowDown") {
        if (this.contentIdx + 1 < items.length) {
          this.contentIdx += 1;
        }
      } else if (key === "ArrowLeft") {
        if (current?.kind === "out-vol") {
          if (this.audio.volume > 0) {
            void this.applyOutputVolume(this.audio.volume - 5);
          } else {
            this.focusZone = "nav";
          }
        } else if (current?.kind === "in-vol") {
          if (this.audio.inputVolume > 0) {
            void this.applyInputVolume(this.audio.inputVolume - 5);
          } else {
            this.focusZone = "nav";
          }
        } else {
          this.focusZone = "nav";
        }
      } else if (key === "ArrowRight") {
        if (current?.kind === "out-vol") {
          void this.applyOutputVolume(this.audio.volume + 5);
        } else if (current?.kind === "in-vol") {
          void this.applyInputVolume(this.audio.inputVolume + 5);
        }
      } else if (key === "Enter" && current) {
        void this.activateContentItem(current);
      }
      return true;
    }

    // Overlay mode (horizontal tab bar + vertical list)
    if (this.focusZone === "nav") {
      if (key === "ArrowLeft") {
        this.navIdx = (this.navIdx - 1 + tabs.length) % tabs.length;
        this.switchTab(tabs[this.navIdx]);
      } else if (key === "ArrowRight") {
        this.navIdx = (this.navIdx + 1) % tabs.length;
        this.switchTab(tabs[this.navIdx]);
      } else if (key === "ArrowDown" || key === "Enter") {
        this.focusZone = "content";
        this.contentIdx = 0;
      }
      return true;
    }

    const current = items[this.contentIdx];
    if (key === "ArrowUp") {
      if (this.contentIdx > 0) {
        this.contentIdx -= 1;
      } else {
        this.focusZone = "nav";
      }
    } else if (key === "ArrowDown") {
      if (this.contentIdx + 1 < items.length) {
        this.contentIdx += 1;
      }
    } else if (key === "ArrowLeft") {
      if (current?.kind === "out-vol") {
        void this.applyOutputVolume(this.audio.volume - 5);
      } else if (current?.kind === "in-vol") {
        void this.applyInputVolume(this.audio.inputVolume - 5);
      }
    } else if (key === "ArrowRight") {
      if (current?.kind === "out-vol") {
        void this.applyOutputVolume(this.audio.volume + 5);
      } else if (current?.kind === "in-vol") {
        void this.applyInputVolume(this.audio.inputVolume + 5);
      }
    } else if (key === "Enter" && current) {
      void this.activateContentItem(current);
    }
    return true;
  }

  private handlePasswordNav(key: NavKey): void {
    if (key === "Escape") {
      this.closePasswordModal();
      return;
    }
    const rows = this.oskUpper ? OSK_UPPER : OSK_LOWER;
    if (key === "ArrowUp") {
      this.oskRow = (this.oskRow - 1 + rows.length) % rows.length;
      this.oskCol = Math.min(this.oskCol, rows[this.oskRow].length - 1);
    } else if (key === "ArrowDown") {
      this.oskRow = (this.oskRow + 1) % rows.length;
      this.oskCol = Math.min(this.oskCol, rows[this.oskRow].length - 1);
    } else if (key === "ArrowLeft") {
      const len = rows[this.oskRow].length;
      this.oskCol = (this.oskCol - 1 + len) % len;
    } else if (key === "ArrowRight") {
      const len = rows[this.oskRow].length;
      this.oskCol = (this.oskCol + 1) % len;
    } else if (key === "Enter") {
      const token = rows[this.oskRow]?.[this.oskCol];
      if (token) {
        this.pressOskKey(token);
      }
    }
  }

  private pressOskKey(token: string): void {
    if (token === "SHIFT" || token === "SYM") {
      this.oskUpper = !this.oskUpper;
      return;
    }
    if (token === "DEL") {
      this.passwordValue = this.passwordValue.slice(0, -1);
      return;
    }
    if (token === "SPACE") {
      if (this.passwordValue.length < 128) this.passwordValue += " ";
      return;
    }
    if (token === "SHOW") {
      this.passwordVisible = !this.passwordVisible;
      return;
    }
    if (token === "CANCEL") {
      this.closePasswordModal();
      return;
    }
    if (token === "CONNECT") {
      void this.submitWifiPassword();
      return;
    }
    if (this.passwordValue.length < 128) {
      this.passwordValue += token;
    }
  }

  private switchTab(tab: SettingsTab): void {
    if (this.activeTab === tab) return;
    this.activeTab = tab;
    this.contentIdx = 0;
    const idx = this.tabs.indexOf(tab);
    if (idx >= 0) this.navIdx = idx;

    if (tab === "audio") void this.refreshAudio();
    else if (tab === "wifi") void this.refreshWifi(false);
    else if (tab === "bluetooth") void this.refreshBluetooth();
    else if (tab === "remote") void this.refreshRemote();
  }

  private async activateContentItem(item: ContentItem): Promise<void> {
    switch (item.kind) {
      case "out-vol":
        await this.toggleOutputMute();
        break;
      case "sink":
        await this.selectSink(item.id);
        break;
      case "in-vol":
        await this.toggleInputMute();
        break;
      case "source":
        await this.selectSource(item.id);
        break;
      case "wifi-toggle":
        await this.toggleWifiPower();
        break;
      case "wifi-rescan":
        await this.refreshWifi(true);
        break;
      case "wifi-net":
        await this.handleWifiNetworkSelect(item.network);
        break;
      case "bt-toggle":
        await this.toggleBtPower();
        break;
      case "bt-scan":
        await this.runBluetoothScan();
        break;
      case "bt-dev":
        await this.handleBluetoothDeviceSelect(item.device);
        break;
      case "remote-regen":
        await this.handleRegenerateToken();
        break;
    }
  }

  private async applyOutputVolume(next: number): Promise<void> {
    const clamped = Math.max(0, Math.min(100, Math.round(next)));
    this.audio = { ...this.audio, volume: clamped, muted: false };
    if (!isTauriRuntime()) return;
    try {
      await setVolume(clamped);
    } catch (err) {
      this.setNotice(String(err));
    }
  }

  private async toggleOutputMute(): Promise<void> {
    const nextMuted = !this.audio.muted;
    this.audio = { ...this.audio, muted: nextMuted };
    if (!isTauriRuntime()) return;
    try {
      await setMute(nextMuted);
    } catch (err) {
      this.setNotice(String(err));
    }
  }

  private async selectSink(sinkId: string): Promise<void> {
    this.audio = {
      ...this.audio,
      sinks: this.audio.sinks.map((s) => ({ ...s, isDefault: s.id === sinkId })),
    };
    if (!isTauriRuntime()) return;
    try {
      await setAudioSink(sinkId);
      await this.refreshAudio();
    } catch (err) {
      this.setNotice(String(err));
    }
  }

  private async applyInputVolume(next: number): Promise<void> {
    const clamped = Math.max(0, Math.min(100, Math.round(next)));
    this.audio = { ...this.audio, inputVolume: clamped, inputMuted: false };
    if (!isTauriRuntime()) return;
    try {
      await setInputVolume(clamped);
    } catch (err) {
      this.setNotice(String(err));
    }
  }

  private async toggleInputMute(): Promise<void> {
    const nextMuted = !this.audio.inputMuted;
    this.audio = { ...this.audio, inputMuted: nextMuted };
    if (!isTauriRuntime()) return;
    try {
      await setInputMute(nextMuted);
    } catch (err) {
      this.setNotice(String(err));
    }
  }

  private async selectSource(sourceId: string): Promise<void> {
    this.audio = {
      ...this.audio,
      sources: this.audio.sources.map((s) => ({ ...s, isDefault: s.id === sourceId })),
    };
    if (!isTauriRuntime()) return;
    try {
      await setAudioSource(sourceId);
      await this.refreshAudio();
    } catch (err) {
      this.setNotice(String(err));
    }
  }

  private async toggleWifiPower(): Promise<void> {
    if (!isTauriRuntime() || !this.wifi.supported) return;
    const next = !this.wifi.enabled;
    this.wifiLoading = true;
    try {
      await setWifiEnabled(next);
      await this.refreshWifi(next);
    } catch (err) {
      this.setNotice(String(err));
      this.wifiLoading = false;
    }
  }

  private async handleWifiNetworkSelect(net: WifiNetwork): Promise<void> {
    if (!isTauriRuntime()) return;
    if (net.connected) {
      this.wifiConnectingSsid = net.ssid;
      try {
        await disconnectWifi(net.ssid);
        this.setNotice(`ตัดการเชื่อมต่อ ${net.ssid} แล้ว`);
        await this.refreshWifi(false);
      } catch (err) {
        this.setNotice(String(err));
      } finally {
        this.wifiConnectingSsid = null;
      }
      return;
    }

    if (net.saved || !net.secured) {
      this.wifiConnectingSsid = net.ssid;
      try {
        await connectWifi(net.ssid);
        this.setNotice(`เชื่อมต่อ ${net.ssid} สำเร็จ`);
        await this.refreshWifi(false);
      } catch (err) {
        this.setNotice(String(err));
        if (net.secured) {
          this.openPasswordModal(net.ssid);
        }
      } finally {
        this.wifiConnectingSsid = null;
      }
      return;
    }

    this.openPasswordModal(net.ssid);
  }

  private openPasswordModal(ssid: string): void {
    this.passwordSsid = ssid;
    this.passwordValue = "";
    this.passwordVisible = false;
    this.oskUpper = false;
    this.oskRow = 1;
    this.oskCol = 0;
  }

  private closePasswordModal(): void {
    this.passwordSsid = null;
    this.passwordValue = "";
    this.passwordVisible = false;
  }

  private async submitWifiPassword(): Promise<void> {
    const ssid = this.passwordSsid;
    const pw = this.passwordValue;
    if (!ssid || !pw) {
      this.setNotice("กรุณากรอกรหัสผ่าน Wi-Fi");
      return;
    }
    this.closePasswordModal();
    this.wifiConnectingSsid = ssid;
    try {
      await connectWifi(ssid, pw);
      this.setNotice(`เชื่อมต่อ ${ssid} สำเร็จ`);
      await this.refreshWifi(false);
    } catch (err) {
      this.setNotice(String(err));
    } finally {
      this.wifiConnectingSsid = null;
    }
  }

  private async toggleBtPower(): Promise<void> {
    if (!isTauriRuntime() || !this.bluetooth.supported) return;
    const next = !this.bluetooth.powered;
    this.btLoading = true;
    try {
      await setBluetoothPower(next);
      await this.refreshBluetooth();
    } catch (err) {
      this.setNotice(String(err));
      this.btLoading = false;
    }
  }

  private async runBluetoothScan(): Promise<void> {
    if (!isTauriRuntime() || !this.bluetooth.powered || this.btScanning) return;
    this.btScanning = true;
    try {
      this.bluetooth = await scanBluetoothDevices();
    } catch (err) {
      this.setNotice(String(err));
    } finally {
      this.btScanning = false;
      this.clampContentIndex();
    }
  }

  private async handleBluetoothDeviceSelect(dev: BluetoothDevice): Promise<void> {
    if (!isTauriRuntime() || this.btBusyMac) return;
    this.btBusyMac = dev.mac;
    try {
      if (dev.connected) {
        await disconnectBluetoothDevice(dev.mac);
        this.setNotice(`ยกเลิกเชื่อมต่อ ${dev.name} แล้ว`);
      } else {
        await connectBluetoothDevice(dev.mac);
        this.setNotice(`เชื่อมต่อ ${dev.name} สำเร็จ`);
      }
      await this.refreshBluetooth();
      await this.refreshAudio();
    } catch (err) {
      this.setNotice(String(err));
    } finally {
      this.btBusyMac = null;
    }
  }

  private async handleRegenerateToken(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const info = await regenerateRemoteToken();
      this.remoteInfo = info;
      this.remoteConnectedCount = info.connectedCount;
      this.setNotice("สร้างรหัสเชื่อมต่อใหม่แล้ว");
    } catch (err) {
      this.setNotice(String(err));
    }
  }

  private handleTrackClick(e: MouseEvent, isInput: boolean): void {
    e.stopPropagation();
    const track = e.currentTarget as HTMLElement;
    const rect = track.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = Math.max(0, Math.min(100, Math.round(((e.clientX - rect.left) / rect.width) * 100)));
    if (isInput) {
      void this.applyInputVolume(pct);
    } else {
      void this.applyOutputVolume(pct);
    }
  }

  private isContentFocused(idx: number): boolean {
    return this.focusZone === "content" && this.contentIdx === idx;
  }

  private renderTabLabel(tab: SettingsTab): string {
    switch (tab) {
      case "audio":
        return "เสียง";
      case "wifi":
        return "Wi-Fi";
      case "bluetooth":
        return "Bluetooth";
      case "remote":
        return "รีโมทมือถือ";
    }
  }

  private renderTabIcon(tab: SettingsTab) {
    switch (tab) {
      case "audio":
        return iconSpeaker(false, 17);
      case "wifi":
        return iconWifiBars(4, 17);
      case "bluetooth":
        return iconBluetooth(17);
      case "remote":
        return iconSmartphone(17);
    }
  }

  private renderAudioPanel() {
    let idx = 0;
    const outVolIdx = idx++;
    const outFill = this.audio.muted ? 0 : this.audio.volume;
    const outText = this.audio.muted ? "ปิดเสียง" : `${this.audio.volume}%`;

    const sinkStart = idx;
    idx += this.audio.sinks.length;

    const inVolIdx = idx++;
    const inFill = this.audio.inputMuted ? 0 : this.audio.inputVolume;
    const inText = this.audio.inputMuted ? "ปิดไมค์" : `${this.audio.inputVolume}%`;

    const sourceStart = idx;

    return html`
      <div class="panel">
        <div class="section-block">
          <div class="section-label">เสียงออก (Output)</div>
          <div
            class="vol-card ${this.isContentFocused(outVolIdx) ? "is-focused" : ""}"
            @mouseenter=${() => {
              this.focusZone = "content";
              this.contentIdx = outVolIdx;
            }}
          >
            <div class="vol-header" @click=${() => void this.toggleOutputMute()}>
              <span class="vol-title-group">
                ${iconSpeaker(this.audio.muted || this.audio.volume === 0, 18)}
                <span>ระดับเสียงหลัก</span>
              </span>
              <span class="vol-right">
                <span class="vol-hint">← → ปรับ · Enter ปิดเสียง</span>
                <span class="vol-val">${outText}</span>
              </span>
            </div>
            <div class="vol-track" @click=${(e: MouseEvent) => this.handleTrackClick(e, false)}>
              <div class="vol-fill" style="width: ${outFill}%;"></div>
            </div>
          </div>

          ${this.audio.sinks.length === 0
            ? html`<div class="empty-note">ไม่พบอุปกรณ์เสียงออก</div>`
            : this.audio.sinks.map((sink, i) => {
                const rowIdx = sinkStart + i;
                return html`
                  <div
                    class="list-row ${this.isContentFocused(rowIdx) ? "is-focused" : ""}"
                    @mouseenter=${() => {
                      this.focusZone = "content";
                      this.contentIdx = rowIdx;
                    }}
                    @click=${() => void this.selectSink(sink.id)}
                  >
                    <div class="row-main">
                      <div class="row-text">
                        <span class="row-title">${sink.name}</span>
                        <span class="row-sub">${sink.short}</span>
                      </div>
                    </div>
                    <div class="row-right">
                      ${sink.isDefault ? iconCheck(18) : nothing}
                    </div>
                  </div>
                `;
              })}
        </div>

        <div class="section-block">
          <div class="section-label">ไมโครโฟน (Input)</div>
          <div
            class="vol-card ${this.isContentFocused(inVolIdx) ? "is-focused" : ""}"
            @mouseenter=${() => {
              this.focusZone = "content";
              this.contentIdx = inVolIdx;
            }}
          >
            <div class="vol-header" @click=${() => void this.toggleInputMute()}>
              <span class="vol-title-group">
                ${iconMic(this.audio.inputMuted || this.audio.inputVolume === 0, 18)}
                <span>ความไวไมโครโฟน</span>
              </span>
              <span class="vol-right">
                <span class="vol-hint">← → ปรับ · Enter ปิดไมค์</span>
                <span class="vol-val">${inText}</span>
              </span>
            </div>
            <div class="vol-track" @click=${(e: MouseEvent) => this.handleTrackClick(e, true)}>
              <div class="vol-fill" style="width: ${inFill}%;"></div>
            </div>
          </div>

          ${this.audio.sources.length === 0
            ? html`<div class="empty-note">ไม่พบอุปกรณ์ไมโครโฟน</div>`
            : this.audio.sources.map((src, i) => {
                const rowIdx = sourceStart + i;
                return html`
                  <div
                    class="list-row ${this.isContentFocused(rowIdx) ? "is-focused" : ""}"
                    @mouseenter=${() => {
                      this.focusZone = "content";
                      this.contentIdx = rowIdx;
                    }}
                    @click=${() => void this.selectSource(src.id)}
                  >
                    <div class="row-main">
                      <div class="row-text">
                        <span class="row-title">${src.name}</span>
                        <span class="row-sub">${src.short}</span>
                      </div>
                    </div>
                    <div class="row-right">
                      ${src.isDefault ? iconCheck(18) : nothing}
                    </div>
                  </div>
                `;
              })}
        </div>
      </div>
    `;
  }

  private renderWifiPanel() {
    const toggleIdx = 0;
    const rescanIdx = 1;
    const netStart = 2;

    return html`
      <div class="panel">
        <div class="section-block">
          <div class="section-label">เครือข่ายไร้สาย</div>
          <div
            class="list-row ${this.isContentFocused(toggleIdx) ? "is-focused" : ""}"
            @mouseenter=${() => {
              this.focusZone = "content";
              this.contentIdx = toggleIdx;
            }}
            @click=${() => void this.toggleWifiPower()}
          >
            <div class="row-main">
              ${iconWifiBars(this.wifi.enabled ? 4 : 1, 18)}
              <div class="row-text">
                <span class="row-title">Wi-Fi</span>
                <span class="row-sub">
                  ${!this.wifi.supported
                    ? "อ่านสถานะเท่านั้นบนระบบนี้"
                    : this.wifi.currentSsid
                      ? `${this.wifi.currentSsid}${this.wifi.ipAddress ? ` · ${this.wifi.ipAddress}` : ""}`
                      : this.wifi.enabled
                        ? "เปิดใช้งาน (ยังไม่ได้เชื่อมต่อ)"
                        : "ปิดใช้งานอยู่"}
                </span>
              </div>
            </div>
            <div class="row-right">
              <div class="switch-pill ${this.wifi.enabled ? "is-on" : ""}">
                <div class="switch-knob"></div>
              </div>
            </div>
          </div>

          ${this.wifi.supported && this.wifi.enabled
            ? html`
                <div
                  class="list-row ${this.isContentFocused(rescanIdx) ? "is-focused" : ""}"
                  @mouseenter=${() => {
                    this.focusZone = "content";
                    this.contentIdx = rescanIdx;
                  }}
                  @click=${() => void this.refreshWifi(true)}
                >
                  <div class="row-main">
                    ${iconRefresh(16)}
                    <div class="row-text">
                      <span class="row-title">${this.wifiLoading ? "กำลังสแกนเครือข่าย..." : "สแกนหาเครือข่าย Wi-Fi"}</span>
                    </div>
                  </div>
                </div>
              `
            : nothing}
        </div>

        ${this.wifi.supported && this.wifi.enabled
          ? html`
              <div class="section-block">
                <div class="section-label">เครือข่ายที่พบ</div>
                ${this.wifi.networks.length === 0
                  ? html`<div class="empty-note">ไม่พบเครือข่าย Wi-Fi ในระยะ</div>`
                  : this.wifi.networks.map((net, i) => {
                      const rowIdx = netStart + i;
                      const isConnecting = this.wifiConnectingSsid === net.ssid;
                      return html`
                        <div
                          class="list-row ${this.isContentFocused(rowIdx) ? "is-focused" : ""}"
                          @mouseenter=${() => {
                            this.focusZone = "content";
                            this.contentIdx = rowIdx;
                          }}
                          @click=${() => void this.handleWifiNetworkSelect(net)}
                        >
                          <div class="row-main">
                            ${iconWifiBars(net.bars, 18)}
                            <div class="row-text">
                              <span class="row-title">${net.ssid}</span>
                              <span class="row-sub">
                                ${isConnecting
                                  ? "กำลังดำเนินการ..."
                                  : net.connected
                                    ? "เชื่อมต่ออยู่"
                                    : net.saved
                                      ? "บันทึกไว้แล้ว"
                                      : net.security}
                              </span>
                            </div>
                          </div>
                          <div class="row-right">
                            ${net.secured ? iconLock(14) : nothing}
                            <span>${net.signal}%</span>
                            ${net.connected ? html`<span class="badge">เชื่อมต่ออยู่</span>` : nothing}
                          </div>
                        </div>
                      `;
                    })}
              </div>
            `
          : nothing}
      </div>
    `;
  }

  private renderBluetoothPanel() {
    const toggleIdx = 0;
    const scanIdx = 1;
    const devStart = 2;

    return html`
      <div class="panel">
        <div class="section-block">
          <div class="section-label">การเชื่อมต่อไร้สาย</div>
          <div
            class="list-row ${this.isContentFocused(toggleIdx) ? "is-focused" : ""}"
            @mouseenter=${() => {
              this.focusZone = "content";
              this.contentIdx = toggleIdx;
            }}
            @click=${() => void this.toggleBtPower()}
          >
            <div class="row-main">
              ${iconBluetooth(18)}
              <div class="row-text">
                <span class="row-title">Bluetooth</span>
                <span class="row-sub">
                  ${!this.bluetooth.supported
                    ? "อ่านสถานะเท่านั้นบนระบบนี้"
                    : this.btLoading
                      ? "กำลังอัปเดตสถานะ..."
                      : this.bluetooth.powered
                        ? "เปิดใช้งานอยู่"
                        : "ปิดใช้งานอยู่"}
                </span>
              </div>
            </div>
            <div class="row-right">
              <div class="switch-pill ${this.bluetooth.powered ? "is-on" : ""}">
                <div class="switch-knob"></div>
              </div>
            </div>
          </div>

          ${this.bluetooth.supported && this.bluetooth.powered
            ? html`
                <div
                  class="list-row ${this.isContentFocused(scanIdx) ? "is-focused" : ""}"
                  @mouseenter=${() => {
                    this.focusZone = "content";
                    this.contentIdx = scanIdx;
                  }}
                  @click=${() => void this.runBluetoothScan()}
                >
                  <div class="row-main">
                    ${iconRefresh(16)}
                    <div class="row-text">
                      <span class="row-title">${this.btScanning ? "กำลังค้นหาอุปกรณ์ใหม่ (6 วินาที)..." : "ค้นหาอุปกรณ์ใหม่ (Scan)"}</span>
                    </div>
                  </div>
                </div>
              `
            : nothing}
        </div>

        ${this.bluetooth.supported && this.bluetooth.powered
          ? html`
              <div class="section-block">
                <div class="section-label">อุปกรณ์ Bluetooth</div>
                ${this.bluetooth.devices.length === 0
                  ? html`<div class="empty-note">ไม่พบอุปกรณ์ กดค้นหาอุปกรณ์ใหม่เพื่อสแกน</div>`
                  : this.bluetooth.devices.map((dev, i) => {
                      const rowIdx = devStart + i;
                      const isBusy = this.btBusyMac === dev.mac;
                      const statusLabel = isBusy
                        ? "กำลังดำเนินการ..."
                        : dev.connected
                          ? "เชื่อมต่ออยู่ · กดเพื่อตัด"
                          : dev.paired
                            ? "จับคู่แล้ว · กดเพื่อเชื่อมต่อ"
                            : "อุปกรณ์ใหม่ · กดเพื่อจับคู่";
                      return html`
                        <div
                          class="list-row ${this.isContentFocused(rowIdx) ? "is-focused" : ""}"
                          @mouseenter=${() => {
                            this.focusZone = "content";
                            this.contentIdx = rowIdx;
                          }}
                          @click=${() => void this.handleBluetoothDeviceSelect(dev)}
                        >
                          <div class="row-main">
                            ${iconBluetooth(17)}
                            <div class="row-text">
                              <span class="row-title">${dev.name}</span>
                              <span class="row-sub">${statusLabel}</span>
                            </div>
                          </div>
                          <div class="row-right">
                            ${dev.connected
                              ? html`<span class="badge">เชื่อมต่ออยู่</span>`
                              : dev.paired
                                ? html`<span class="badge">จับคู่แล้ว</span>`
                                : nothing}
                          </div>
                        </div>
                      `;
                    })}
              </div>
            `
          : nothing}
      </div>
    `;
  }

  private renderRemotePanel() {
    const info = this.remoteInfo;
    const qrSrc = info
      ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(info.qrSvg)}`
      : "";
    const hasPublicUrl = Boolean(info?.publicUrl);
    const isConnecting = !hasPublicUrl && info?.tunnelStatus === "connecting";
    const providerName =
      info?.tunnelProvider === "cloudflare"
        ? "Cloudflare"
        : info?.tunnelProvider === "tailscale"
          ? "Tailscale"
          : info?.tunnelProvider === "custom"
            ? "Custom"
            : "Public";
    const titleText = hasPublicUrl
      ? `สแกนได้จากทุกเครือข่าย (Public URL · ${providerName})`
      : isConnecting
        ? "กำลังสร้าง Public URL... (สแกนผ่าน Wi-Fi ได้ทันที)"
        : "สแกนเพื่อควบคุมผ่าน Wi-Fi เดียวกัน";

    return html`
      <div class="panel">
        <div class="section-block">
          <div class="section-label">การจับคู่รีโมทสมาร์ทโฟน</div>
          <div class="remote-card">
            <div class="qr-box">
              ${qrSrc ? html`<img src=${qrSrc} alt="QR Code สำหรับเชื่อมต่อรีโมท" />` : nothing}
            </div>
            <div class="remote-meta">
              <div class="row-title">${titleText}</div>
              <div class="remote-url">${info?.url ?? "กำลังเตรียมเซิร์ฟเวอร์รีโมท..."}</div>
              ${hasPublicUrl && info
                ? html`<div class="row-sub">LAN: http://${info.ip}:${info.port}/?t=${info.token}</div>`
                : nothing}
              <div class="remote-token">${info?.token ?? "----------"}</div>
              <div class="row-sub">
                ${this.remoteConnectedCount > 0
                  ? `เชื่อมต่ออยู่ ${this.remoteConnectedCount} เครื่อง`
                  : "รอการเชื่อมต่อจากมือถือ"}
              </div>
            </div>
          </div>
        </div>

        <div class="section-block">
          <div
            class="list-row ${this.isContentFocused(0) ? "is-focused" : ""}"
            @mouseenter=${() => {
              this.focusZone = "content";
              this.contentIdx = 0;
            }}
            @click=${() => void this.handleRegenerateToken()}
          >
            <div class="row-main">
              ${iconRefresh(17)}
              <div class="row-text">
                <span class="row-title">สุ่มรหัสจับคู่ใหม่ (ตัดการเชื่อมต่อเดิมทั้งหมด)</span>
                <span class="row-sub">สร้าง Session Token และ QR Code ชุดใหม่ทันที</span>
              </div>
            </div>
          </div>
        </div>
      </div>
    `;
  }

  private renderActivePanel() {
    switch (this.activeTab) {
      case "audio":
        return this.renderAudioPanel();
      case "wifi":
        return this.renderWifiPanel();
      case "bluetooth":
        return this.renderBluetoothPanel();
      case "remote":
        return this.renderRemotePanel();
    }
  }

  private renderPasswordModal() {
    if (!this.passwordSsid) return nothing;
    const rows = this.oskUpper ? OSK_UPPER : OSK_LOWER;

    const labelFor = (tok: string): string => {
      if (tok === "SHIFT") return this.oskUpper ? "abc" : "ABC";
      if (tok === "SYM") return this.oskUpper ? "123" : "#+=";
      if (tok === "SPACE") return "Space";
      if (tok === "DEL") return "ลบ";
      if (tok === "SHOW") return this.passwordVisible ? "ซ่อน" : "แสดง";
      if (tok === "CANCEL") return "ยกเลิก";
      if (tok === "CONNECT") return "เชื่อมต่อ";
      return tok;
    };

    return html`
      <div class="pw-backdrop" @click=${() => this.closePasswordModal()}>
        <div class="pw-dialog" role="dialog" aria-modal="true" @click=${(e: Event) => e.stopPropagation()}>
          <div class="pw-head">
            <span class="pw-title">เชื่อมต่อ ${this.passwordSsid}</span>
            <span class="pw-remote-tip">${iconKeyboard(15)} พิมพ์จากคีย์บอร์ด หรือส่งจากรีโมทมือถือ</span>
          </div>

          <div class="pw-input-row">
            <input
              class="pw-input"
              type=${this.passwordVisible ? "text" : "password"}
              .value=${this.passwordValue}
              placeholder="กรอกรหัสผ่าน Wi-Fi"
              autocomplete="off"
              @input=${(e: Event) => {
                this.passwordValue = (e.target as HTMLInputElement).value;
              }}
              @keydown=${(e: KeyboardEvent) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  e.stopPropagation();
                  void this.submitWifiPassword();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  this.closePasswordModal();
                } else if (
                  e.key !== "ArrowUp" &&
                  e.key !== "ArrowDown" &&
                  e.key !== "ArrowLeft" &&
                  e.key !== "ArrowRight"
                ) {
                  e.stopPropagation();
                }
              }}
            />
            <button
              class="back-btn"
              type="button"
              style="height:34px;padding:0 10px;"
              @click=${() => {
                this.passwordVisible = !this.passwordVisible;
              }}
            >
              ${iconEye(this.passwordVisible, 16)}
            </button>
          </div>

          <div class="osk-grid">
            ${rows.map(
              (row, rIdx) => html`
                <div class="osk-row ${rIdx === 4 ? "is-actions" : ""}">
                  ${row.map(
                    (tok, cIdx) => html`
                      <button
                        type="button"
                        class="osk-key ${this.oskRow === rIdx && this.oskCol === cIdx ? "is-focused" : ""}"
                        @mouseenter=${() => {
                          this.oskRow = rIdx;
                          this.oskCol = cIdx;
                        }}
                        @click=${() => this.pressOskKey(tok)}
                      >
                        ${labelFor(tok)}
                      </button>
                    `,
                  )}
                </div>
              `,
            )}
          </div>
        </div>
      </div>
    `;
  }

  render() {
    const tabs = this.tabs;

    if (this.mode === "overlay") {
      return html`
        <div
          class="ov-backdrop ${this.open ? "is-open" : ""}"
          @click=${() => this.requestClose()}
        ></div>

        <aside
          class="ov-sheet ${this.open ? "is-open" : ""}"
          role="dialog"
          aria-label="Quick Settings"
          @click=${(e: Event) => e.stopPropagation()}
        >
          <header class="ov-header">
            <h2 class="ov-title">ตั้งค่าด่วน</h2>
            <button class="ov-close-pill" type="button" @click=${() => this.requestClose()}>
              Esc ปิด
            </button>
          </header>

          <nav class="ov-tabs" role="tablist">
            ${tabs.map(
              (tab, i) => html`
                <button
                  type="button"
                  role="tab"
                  class="ov-tab ${this.activeTab === tab ? "is-active" : ""} ${this.focusZone === "nav" &&
                  this.navIdx === i
                    ? "is-focused"
                    : ""}"
                  @mouseenter=${() => {
                    this.focusZone = "nav";
                    this.navIdx = i;
                  }}
                  @click=${() => {
                    this.switchTab(tab);
                    this.focusZone = "content";
                  }}
                >
                  ${this.renderTabIcon(tab)}
                  <span>${this.renderTabLabel(tab)}</span>
                </button>
              `,
            )}
          </nav>

          ${this.statusMessage
            ? html`<div class="status-banner">${this.statusMessage}</div>`
            : nothing}

          <div class="ov-content">${this.renderActivePanel()}</div>

          <footer class="ov-footer">
            <span>↑ ↓ เลือก · ← → ปรับ</span>
            <span>Back / Alt+S ปิด</span>
          </footer>
        </aside>

        ${this.renderPasswordModal()}
      `;
    }

    return html`
      <section class="fs-root ${this.open ? "is-open" : ""}" aria-label="System Settings">
        <header class="fs-header">
          <div class="fs-header-left">
            <button
              type="button"
              class="back-btn ${this.focusZone === "nav" && this.navIdx === -1 ? "is-focused" : ""}"
              @mouseenter=${() => {
                this.focusZone = "nav";
                this.navIdx = -1;
              }}
              @click=${() => this.requestClose()}
            >
              ${iconArrowLeft(17)}
              <span>ย้อนกลับ</span>
            </button>
            <h1 class="fs-title">ตั้งค่าระบบ</h1>
          </div>
          <span class="fs-hint">กด Esc เพื่อกลับหน้าหลัก</span>
        </header>

        <div class="fs-body">
          <nav class="fs-sidebar" aria-label="หมวดหมู่ตั้งค่า">
            ${tabs.map(
              (tab, i) => html`
                <button
                  type="button"
                  class="cat-btn ${this.activeTab === tab ? "is-active" : ""} ${this.focusZone === "nav" &&
                  this.navIdx === i
                    ? "is-focused"
                    : ""}"
                  @mouseenter=${() => {
                    this.focusZone = "nav";
                    this.navIdx = i;
                  }}
                  @click=${() => {
                    this.switchTab(tab);
                    this.focusZone = "content";
                  }}
                >
                  <span class="cat-left">
                    ${this.renderTabIcon(tab)}
                    <span>${this.renderTabLabel(tab)}</span>
                  </span>
                </button>
              `,
            )}
          </nav>

          <main class="fs-content">
            ${this.statusMessage
              ? html`<div class="status-banner" style="margin-bottom:16px;">${this.statusMessage}</div>`
              : nothing}
            ${this.renderActivePanel()}
          </main>
        </div>

        ${this.renderPasswordModal()}
      </section>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "settings-view": SettingsView;
  }
}
