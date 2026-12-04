import { LitElement, css, html, type PropertyValues } from "lit";
import { customElement, property } from "lit/decorators.js";
import { shadowResetStyles } from "../styles/shared.ts";
import type { AudioStatus } from "../types/index.ts";

@customElement("audio-sheet")
export class AudioSheet extends LitElement {
  @property({ type: Boolean })
  open = false;

  @property({ type: Object })
  audio: AudioStatus = {
    volume: 70,
    muted: false,
    sinks: [],
    inputVolume: 70,
    inputMuted: false,
    sources: [],
  };

  @property({ type: Number })
  focusIdx = 0;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
      }

      .audio-sheet {
        position: fixed;
        top: 24px;
        right: 24px;
        bottom: 24px;
        width: min(390px, calc(100vw - 48px));
        z-index: 25;
        border-radius: 26px;
        background: rgba(22, 22, 26, 0.92);
        border: 1px solid rgba(255, 255, 255, 0.12);
        backdrop-filter: none;
        -webkit-backdrop-filter: none;
        box-shadow: 0 28px 80px rgba(0, 0, 0, 0.65);
        padding: 28px;
        display: flex;
        flex-direction: column;
        gap: 28px;
        visibility: hidden;
        pointer-events: none;
        transform: translateX(calc(100% + 40px));
        transition:
          transform 340ms var(--ease-out),
          visibility 0s linear 340ms;
      }

      .audio-sheet.is-open {
        visibility: visible;
        pointer-events: auto;
        backdrop-filter: blur(16px);
        -webkit-backdrop-filter: blur(16px);
        transform: translateX(0);
        transition:
          transform 340ms var(--ease-out),
          visibility 0s linear 0s;
      }

      .sheet-title {
        font-size: 20px;
        font-weight: 600;
        letter-spacing: -0.02em;
      }

      .section-label {
        font-size: 12px;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.1em;
        color: var(--text-3);
        margin-bottom: 10px;
      }

      .vol-card {
        padding: 18px;
        border-radius: 18px;
        background: rgba(255, 255, 255, 0.045);
        border: 1.5px solid transparent;
        display: flex;
        flex-direction: column;
        gap: 14px;
        transition:
          border-color 180ms ease,
          background 180ms ease;
      }

      .vol-card.is-focused {
        border-color: rgba(255, 255, 255, 0.85);
        background: rgba(255, 255, 255, 0.08);
      }

      .vol-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        cursor: var(--cursor-pointer, pointer);
      }

      .vol-value {
        font-size: 26px;
        font-weight: 600;
        font-variant-numeric: tabular-nums;
        letter-spacing: -0.02em;
      }

      .vol-mute-hint {
        font-size: 12px;
        color: var(--text-2);
      }

      .vol-track {
        height: 8px;
        border-radius: 999px;
        background: rgba(255, 255, 255, 0.12);
        overflow: hidden;
        cursor: var(--cursor-pointer, pointer);
      }

      .vol-fill {
        height: 100%;
        border-radius: 999px;
        background: #ffffff;
        transition: width 90ms ease;
      }

      .sink-section {
        display: flex;
        flex-direction: column;
        min-height: 0;
        flex: 1;
      }

      .sink-list {
        display: flex;
        flex-direction: column;
        gap: 8px;
        overflow-y: auto;
        padding: 2px;
        margin: -2px;
      }

      .sink-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 15px 16px;
        border-radius: 14px;
        background: rgba(255, 255, 255, 0.035);
        border: 1.5px solid transparent;
        cursor: var(--cursor-pointer, pointer);
        transition:
          transform 200ms var(--ease-out),
          background 160ms ease,
          border-color 160ms ease;
      }

      .sink-row.is-focused {
        transform: scale(1.02);
        background: rgba(255, 255, 255, 0.1);
        border-color: rgba(255, 255, 255, 0.85);
      }

      .sink-name {
        font-size: 15px;
        font-weight: 500;
        color: var(--text-1);
        line-height: 1.3;
        display: -webkit-box;
        -webkit-line-clamp: 2;
        -webkit-box-orient: vertical;
        overflow: hidden;
      }

      .sink-check {
        width: 18px;
        height: 18px;
        flex-shrink: 0;
        color: #ffffff;
        opacity: 0;
        transition: opacity 160ms ease;
      }

      .sink-row.is-active .sink-check {
        opacity: 1;
      }

      .sink-empty {
        font-size: 14px;
        color: var(--text-3);
        padding: 12px 4px;
      }

      .sheet-footer {
        margin-top: auto;
        font-size: 12px;
        color: var(--text-3);
        display: flex;
        justify-content: space-between;
      }
    `,
  ];

  protected updated(changedProperties: PropertyValues<this>): void {
    if (this.open && changedProperties.has("focusIdx") && this.focusIdx > 0) {
      const focusedRow = this.renderRoot.querySelector<HTMLElement>(".sink-row.is-focused");
      focusedRow?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }

  private handleHeaderClick(e: MouseEvent): void {
    e.stopPropagation();
    this.dispatchEvent(
      new CustomEvent("audio-focus-change", { detail: { idx: 0 }, bubbles: true, composed: true }),
    );
    this.dispatchEvent(new CustomEvent("mute-toggle", { bubbles: true, composed: true }));
  }

  private handleTrackClick(e: MouseEvent): void {
    e.stopPropagation();
    const track = e.currentTarget as HTMLElement;
    const rect = track.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = Math.max(0, Math.min(100, Math.round(((e.clientX - rect.left) / rect.width) * 100)));
    this.dispatchEvent(
      new CustomEvent("audio-focus-change", { detail: { idx: 0 }, bubbles: true, composed: true }),
    );
    this.dispatchEvent(
      new CustomEvent("volume-change", { detail: { volume: pct }, bubbles: true, composed: true }),
    );
  }

  private handleVolCardHover(): void {
    this.dispatchEvent(
      new CustomEvent("audio-focus-change", { detail: { idx: 0 }, bubbles: true, composed: true }),
    );
  }

  private handleSinkHover(idx: number): void {
    this.dispatchEvent(
      new CustomEvent("audio-focus-change", { detail: { idx }, bubbles: true, composed: true }),
    );
  }

  private handleSinkClick(e: Event, sinkId: string): void {
    e.stopPropagation();
    this.dispatchEvent(
      new CustomEvent("sink-select", { detail: { sinkId }, bubbles: true, composed: true }),
    );
  }

  render() {
    const volText = this.audio.muted ? "ปิดเสียง" : `${this.audio.volume}%`;
    const muteHint = this.audio.muted ? "กด Enter เพื่อเปิดเสียง" : "กด Enter เพื่อปิดเสียง";
    const fillWidth = this.audio.muted ? 0 : this.audio.volume;

    return html`
      <aside
        class="audio-sheet ${this.open ? "is-open" : ""}"
        role="dialog"
        aria-label="Audio Settings"
        @click=${(e: Event) => e.stopPropagation()}
      >
        <h2 class="sheet-title">เสียง</h2>

        <div>
          <div class="section-label">ระดับเสียง</div>
          <div
            class="vol-card ${this.focusIdx === 0 ? "is-focused" : ""}"
            @mouseenter=${this.handleVolCardHover}
          >
            <div class="vol-header" @click=${this.handleHeaderClick}>
              <span class="vol-value">${volText}</span>
              <span class="vol-mute-hint">${muteHint}</span>
            </div>
            <div class="vol-track" @click=${this.handleTrackClick}>
              <div class="vol-fill" style="width: ${fillWidth}%;"></div>
            </div>
          </div>
        </div>

        <div class="sink-section">
          <div class="section-label">ช่องสัญญาณออก</div>
          <div class="sink-list">
            ${this.audio.sinks.length === 0
              ? html`<div class="sink-empty">ไม่พบอุปกรณ์เสียง</div>`
              : this.audio.sinks.map(
                  (sink, idx) => html`
                    <div
                      class="sink-row ${sink.isDefault ? "is-active" : ""} ${this.focusIdx === idx + 1
                        ? "is-focused"
                        : ""}"
                      title=${sink.name}
                      @mouseenter=${() => this.handleSinkHover(idx + 1)}
                      @click=${(e: Event) => this.handleSinkClick(e, sink.id)}
                    >
                      <span class="sink-name">${sink.name}</span>
                      <svg
                        class="sink-check"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2.4"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                      >
                        <polyline points="20 6 9 17 4 12"></polyline>
                      </svg>
                    </div>
                  `,
                )}
          </div>
        </div>

        <div class="sheet-footer">
          <span>← → ปรับเสียง</span>
          <span>Esc ปิด</span>
        </div>
      </aside>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "audio-sheet": AudioSheet;
  }
}
