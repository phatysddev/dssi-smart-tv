import { LitElement, css, html, nothing } from "lit";
import { customElement, property } from "lit/decorators.js";
import { shadowResetStyles } from "../styles/shared.ts";
import type { OsdHudPayload } from "../types/index.ts";
import { iconPlayPause, iconSmartphone, iconSpeaker } from "./icons.ts";

@customElement("osd-hud")
export class OsdHud extends LitElement {
  @property({ type: Boolean })
  visible = false;

  @property({ type: Object })
  payload: OsdHudPayload | null = null;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
        pointer-events: none;
      }

      .hud-pill {
        position: fixed;
        top: 28px;
        right: 32px;
        z-index: 40;
        min-width: 240px;
        max-width: 380px;
        height: 56px;
        padding: 0 20px;
        border-radius: 999px;
        background: rgba(18, 18, 22, 0.9);
        border: 1px solid rgba(255, 255, 255, 0.12);
        box-shadow: 0 20px 52px rgba(0, 0, 0, 0.65);
        backdrop-filter: blur(28px);
        -webkit-backdrop-filter: blur(28px);
        display: flex;
        align-items: center;
        gap: 14px;
        color: #f5f5f7;
        pointer-events: none;
        opacity: 0;
        transform: translateY(-10px) scale(0.97);
        transition:
          opacity 220ms ease,
          transform 260ms var(--ease-out, cubic-bezier(0.19, 1, 0.22, 1));
      }

      .hud-pill.is-visible {
        opacity: 1;
        transform: translateY(0) scale(1);
      }

      .hud-icon {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        flex-shrink: 0;
        color: #f5f5f7;
      }

      .hud-track {
        flex: 1;
        min-width: 108px;
        height: 5px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.14);
        overflow: hidden;
      }

      .hud-fill {
        height: 100%;
        border-radius: 999px;
        background: #f5f5f7;
        transition: width 140ms cubic-bezier(0.2, 0.9, 0.2, 1);
      }

      .hud-value {
        font-size: 14px;
        font-weight: 600;
        font-variant-numeric: tabular-nums;
        letter-spacing: -0.01em;
        color: #f5f5f7;
        white-space: nowrap;
      }

      .hud-label {
        font-size: 14px;
        font-weight: 500;
        font-variant-numeric: tabular-nums;
        letter-spacing: -0.01em;
        color: #f5f5f7;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
    `,
  ];

  render() {
    const p = this.payload;
    if (!p) {
      return html`<div class="hud-pill" aria-hidden="true"></div>`;
    }

    const isAudioLevel = p.kind === "volume" || p.kind === "mute";
    const fillPct = p.muted ? 0 : Math.max(0, Math.min(100, p.volume));
    const valueText = p.muted ? "ปิดเสียง" : `${p.volume}%`;

    let icon = iconSpeaker(p.muted || p.volume === 0, 19);
    if (p.kind === "remote") {
      icon = iconSmartphone(18);
    } else if (p.kind === "play_pause") {
      icon = iconPlayPause(18);
    }

    return html`
      <div
        class="hud-pill ${this.visible ? "is-visible" : ""}"
        role="status"
        aria-live="polite"
      >
        <span class="hud-icon">${icon}</span>
        ${isAudioLevel
          ? html`
              <div class="hud-track">
                <div class="hud-fill" style="width: ${fillPct}%;"></div>
              </div>
              <span class="hud-value">${valueText}</span>
            `
          : html`<span class="hud-label">${p.label}</span>`}
        ${!isAudioLevel ? nothing : nothing}
      </div>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "osd-hud": OsdHud;
  }
}
