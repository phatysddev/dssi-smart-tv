import { LitElement, css, html, nothing, type PropertyValues } from "lit";
import { customElement, property, state } from "lit/decorators.js";
import { env } from "../config/env.ts";
import { shadowResetStyles } from "../styles/shared.ts";
import type { AudioStatus } from "../types/index.ts";
import { iconGear } from "./icons.ts";

@customElement("status-bar")
export class StatusBar extends LitElement {
  @property({ type: String })
  appTitle = env.appTitle;

  @property({ type: Object })
  audio: AudioStatus = {
    volume: 70,
    muted: false,
    sinks: [],
    inputVolume: 70,
    inputMuted: false,
    sources: [],
  };

  @property({ type: Boolean })
  remoteFocused = false;

  @property({ type: Number })
  remoteConnectedCount = 0;

  @property({ type: Boolean })
  audioFocused = false;

  @property({ type: Boolean })
  settingsFocused = false;

  @property({ type: Boolean })
  exitFocused = false;

  @property({ type: Boolean })
  paused = false;

  @state()
  private timeText = "";

  @state()
  private dateText = "";

  private clockTimer: number | null = null;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
      }

      .topbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 16px;
      }

      .topbar.is-paused,
      .topbar.is-paused * {
        animation: none !important;
        transition: none !important;
      }

      .wordmark {
        font-size: 15px;
        font-weight: 600;
        letter-spacing: 0.22em;
        color: var(--text-2);
        text-transform: uppercase;
      }

      .topbar-right {
        display: flex;
        align-items: center;
        gap: 12px;
      }

      .pill-btn {
        display: inline-flex;
        align-items: center;
        gap: 9px;
        height: 44px;
        padding: 0 18px;
        border-radius: 999px;
        background: var(--surface);
        border: 1px solid var(--hairline);
        color: var(--text-1);
        font-family: inherit;
        font-size: 14px;
        font-weight: 500;
        cursor: var(--cursor-pointer, pointer);
        outline: none;
        transition:
          transform 280ms var(--ease-out),
          background 180ms ease,
          border-color 180ms ease,
          color 180ms ease,
          box-shadow 280ms ease;
      }

      .pill-btn:hover {
        background: var(--surface-hover);
      }

      .pill-btn.is-focused {
        transform: scale(1.06);
        background: var(--text-1);
        border-color: var(--text-1);
        color: #08080a;
        box-shadow: 0 12px 32px rgba(0, 0, 0, 0.45);
      }

      .pill-btn .sub-label {
        color: var(--text-2);
        font-weight: 400;
        font-variant-numeric: tabular-nums;
        transition: color 180ms ease;
      }

      .pill-btn.is-focused .sub-label {
        color: rgba(8, 8, 10, 0.62);
      }

      .live-dot {
        width: 6px;
        height: 6px;
        border-radius: 50%;
        background: var(--live-green, #32d74b);
        display: inline-block;
      }

      .icon-btn {
        width: 44px;
        padding: 0;
        justify-content: center;
      }

      .clock {
        display: flex;
        align-items: baseline;
        gap: 10px;
        margin-left: 8px;
        padding-left: 18px;
        border-left: 1px solid var(--hairline);
      }

      .clock-time {
        font-size: 24px;
        font-weight: 500;
        letter-spacing: -0.02em;
        font-variant-numeric: tabular-nums;
        color: var(--text-1);
      }

      .clock-date {
        font-size: 14px;
        font-weight: 400;
        color: var(--text-2);
      }

      @media (max-width: 780px) {
        .clock-date {
          display: none;
        }
      }
    `,
  ];

  connectedCallback(): void {
    super.connectedCallback();
    this.syncClockTimer();
  }

  protected updated(changedProperties: PropertyValues<this>): void {
    if (changedProperties.has("paused")) {
      this.syncClockTimer();
    }
  }

  disconnectedCallback(): void {
    super.disconnectedCallback();
    this.clearClockTimer();
  }

  private clearClockTimer(): void {
    if (this.clockTimer !== null) {
      window.clearInterval(this.clockTimer);
      this.clockTimer = null;
    }
  }

  private syncClockTimer(): void {
    if (this.paused) {
      this.clearClockTimer();
      return;
    }
    this.updateClock();
    if (this.clockTimer === null) {
      this.clockTimer = window.setInterval(() => this.updateClock(), 1000);
    }
  }

  private updateClock(): void {
    const now = new Date();
    this.timeText = `${String(now.getHours()).padStart(2, "0")}:${String(now.getMinutes()).padStart(2, "0")}`;
    try {
      this.dateText = now.toLocaleDateString("th-TH", {
        weekday: "short",
        day: "numeric",
        month: "short",
      });
    } catch {
      this.dateText = "";
    }
  }

  private get activeSinkShort(): string {
    const active = this.audio.sinks.find((s) => s.isDefault) ?? this.audio.sinks[0];
    return active?.short ?? "Audio";
  }

  private handleHover(col: 0 | 1 | 2 | 3): void {
    this.dispatchEvent(
      new CustomEvent("focus-target", {
        detail: { row: 0, col },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private handleSettingsClick(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("open-settings", { bubbles: true, composed: true }));
  }

  private handleRemoteClick(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("open-remote", { bubbles: true, composed: true }));
  }

  private handleAudioClick(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("open-audio", { bubbles: true, composed: true }));
  }

  private handleExitClick(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("open-exit", { bubbles: true, composed: true }));
  }

  render() {
    const isMuted = this.audio.muted || this.audio.volume === 0;
    const volLabel = this.audio.muted ? "ปิดเสียง" : `${this.audio.volume}%`;
    const isRemoteOnline = this.remoteConnectedCount > 0;

    return html`
      <header class="topbar ${this.paused ? "is-paused" : ""}">
        <div class="wordmark">${this.appTitle}</div>

        <div class="topbar-right">
          <!-- FR-4.2 Mobile Remote Pill -->
          <button
            class="pill-btn ${this.remoteFocused ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            aria-label="Mobile Remote"
            @mouseenter=${() => this.handleHover(0)}
            @click=${this.handleRemoteClick}
          >
            ${isRemoteOnline ? html`<span class="live-dot"></span>` : nothing}
            <svg
              width="16"
              height="16"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.9"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <rect x="6" y="2" width="12" height="20" rx="3"></rect>
              <line x1="12" y1="18" x2="12.01" y2="18"></line>
            </svg>
            <span>รีโมท</span>
            ${isRemoteOnline ? html`<span class="sub-label">${this.remoteConnectedCount}</span>` : nothing}
          </button>

          <!-- FR-3.2 Audio Pill -->
          <button
            class="pill-btn ${this.audioFocused ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            aria-label="Audio"
            @mouseenter=${() => this.handleHover(1)}
            @click=${this.handleAudioClick}
          >
            ${isMuted
              ? html`
                  <svg
                    width="17"
                    height="17"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.9"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                  >
                    <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon>
                    <line x1="23" y1="9" x2="17" y2="15"></line>
                    <line x1="17" y1="9" x2="23" y2="15"></line>
                  </svg>
                `
              : html`
                  <svg
                    width="17"
                    height="17"
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="1.9"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                  >
                    <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon>
                    <path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path>
                    <path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path>
                  </svg>
                `}
            <span>${volLabel}</span>
            <span class="sub-label">${this.activeSinkShort}</span>
          </button>

          <!-- Settings Pill -->
          <button
            class="pill-btn ${this.settingsFocused ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            aria-label="Settings"
            @mouseenter=${() => this.handleHover(2)}
            @click=${this.handleSettingsClick}
          >
            ${iconGear(16)}
            <span>ตั้งค่า</span>
          </button>

          <!-- FR-1.5 Exit Button -->
          <button
            class="pill-btn icon-btn ${this.exitFocused ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            aria-label="Exit"
            @mouseenter=${() => this.handleHover(3)}
            @click=${this.handleExitClick}
          >
            <svg
              width="17"
              height="17"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.9"
              stroke-linecap="round"
              stroke-linejoin="round"
            >
              <path d="M18.36 6.64a9 9 0 1 1-12.73 0"></path>
              <line x1="12" y1="2" x2="12" y2="12"></line>
            </svg>
          </button>

          <div class="clock">
            <span class="clock-time">${this.timeText}</span>
            <span class="clock-date">${this.dateText}</span>
          </div>
        </div>
      </header>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "status-bar": StatusBar;
  }
}
