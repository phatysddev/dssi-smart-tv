import { LitElement, css, html, nothing } from "lit";
import { customElement, property } from "lit/decorators.js";
import { shadowResetStyles } from "../styles/shared.ts";
import type { CardId } from "../types/index.ts";

@customElement("app-card")
export class AppCard extends LitElement {
  @property({ type: String })
  appId: CardId = "youtube";

  @property({ type: Boolean })
  focused = false;

  @property({ type: Boolean })
  launching = false;

  @property({ type: Boolean })
  locked = false;

  @property({ type: Boolean })
  paused = false;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
      }

      .app-tile {
        position: relative;
        aspect-ratio: 16 / 10;
        width: 100%;
        border-radius: 26px;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        cursor: var(--cursor-pointer, pointer);
        outline: none;
        overflow: hidden;
        border: 1px solid var(--hairline);
        background: #111114;
        opacity: 0.72;
        transform: scale(0.985);
        transition:
          transform 340ms var(--ease-out),
          opacity 260ms ease,
          box-shadow 340ms var(--ease-out),
          border-color 220ms ease;
      }

      .app-tile[data-app="youtube"] {
        background: radial-gradient(90% 90% at 50% 100%, rgba(255, 0, 51, 0.16), #121012 72%);
      }

      .app-tile[data-app="netflix"] {
        background: radial-gradient(90% 90% at 50% 100%, rgba(229, 9, 20, 0.18), #101012 72%);
      }

      .app-tile[data-app="music"] {
        background: radial-gradient(90% 90% at 50% 100%, rgba(29, 185, 84, 0.19), #0f1211 72%);
      }

      .app-tile[data-app="games"] {
        background: radial-gradient(90% 90% at 50% 100%, rgba(139, 92, 246, 0.22), #101015 72%);
      }

      /* Specular glass edge */
      .app-tile::before {
        content: "";
        position: absolute;
        inset: 0;
        border-radius: inherit;
        background: linear-gradient(180deg, rgba(255, 255, 255, 0.08) 0%, rgba(255, 255, 255, 0) 38%);
        opacity: 0;
        transition: opacity 300ms ease;
        pointer-events: none;
      }

      .app-tile.is-focused {
        opacity: 1;
        transform: scale(1.055);
        border-color: rgba(255, 255, 255, 0.85);
        box-shadow:
          0 0 0 1px rgba(255, 255, 255, 0.85),
          0 32px 72px rgba(0, 0, 0, 0.72),
          0 12px 36px rgba(var(--ambient-rgb), 0.18);
        z-index: 2;
      }

      .app-tile.is-focused::before {
        opacity: 1;
      }

      .app-tile.is-locked {
        opacity: 0.35;
        pointer-events: none;
      }

      .tile-brand {
        display: flex;
        align-items: center;
        justify-content: center;
        gap: clamp(12px, 1.4vw, 18px);
        padding: 0 20px;
        transition:
          transform 340ms var(--ease-out),
          opacity 220ms ease;
      }

      .app-tile.is-focused .tile-brand {
        transform: scale(1.03);
      }

      .app-tile.is-launching .tile-brand {
        opacity: 0.18;
        transform: scale(0.95);
      }

      .brand-wordmark {
        font-size: clamp(24px, 2.4vw, 38px);
        font-weight: 700;
        letter-spacing: -0.035em;
        color: #ffffff;
        white-space: nowrap;
      }

      .yt-icon {
        width: clamp(46px, 4.2vw, 60px);
        height: auto;
        flex-shrink: 0;
      }

      .nf-logo {
        width: clamp(132px, 13vw, 176px);
        height: auto;
      }

      .music-icon,
      .games-icon {
        width: clamp(44px, 4vw, 56px);
        height: auto;
        flex-shrink: 0;
      }

      /* FR-1.4 Loading State */
      .tile-loader {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 14px;
        opacity: 0;
        pointer-events: none;
        transition: opacity 200ms ease;
      }

      .app-tile.is-launching .tile-loader {
        opacity: 1;
      }

      .ring-spinner {
        width: 34px;
        height: 34px;
        border-radius: 50%;
        border: 2.5px solid rgba(255, 255, 255, 0.16);
        border-top-color: #ffffff;
      }

      .app-tile.is-launching:not(.is-paused) .ring-spinner {
        animation: spin 750ms linear infinite;
      }

      .app-tile.is-paused,
      .app-tile.is-paused *,
      .app-tile.is-paused::before {
        animation: none !important;
        transition: none !important;
      }

      @keyframes spin {
        to {
          transform: rotate(360deg);
        }
      }

      .loader-text {
        font-size: 14px;
        font-weight: 500;
        color: var(--text-2);
        letter-spacing: 0.01em;
      }
    `,
  ];

  private get displayName(): string {
    switch (this.appId) {
      case "youtube":
        return "YouTube";
      case "netflix":
        return "Netflix";
      case "music":
        return "DSSI Music";
      case "games":
        return "Games";
    }
  }

  private get focusCol(): 0 | 1 | 2 | 3 {
    switch (this.appId) {
      case "youtube":
        return 0;
      case "netflix":
        return 1;
      case "music":
        return 2;
      case "games":
        return 3;
    }
  }

  private handleMouseEnter(): void {
    this.dispatchEvent(
      new CustomEvent("focus-target", {
        detail: { row: 1, col: this.focusCol },
        bubbles: true,
        composed: true,
      }),
    );
  }

  private handleClick(e: Event): void {
    e.stopPropagation();
    if (this.appId === "games") {
      this.dispatchEvent(
        new CustomEvent("open-games", {
          bubbles: true,
          composed: true,
        }),
      );
      return;
    }
    this.dispatchEvent(
      new CustomEvent("launch-request", {
        detail: { appId: this.appId },
        bubbles: true,
        composed: true,
      }),
    );
  }

  render() {
    const classes = [
      "app-tile",
      this.focused ? "is-focused" : "",
      this.launching ? "is-launching" : "",
      this.locked ? "is-locked" : "",
      this.paused ? "is-paused" : "",
    ]
      .filter(Boolean)
      .join(" ");

    return html`
      <article
        class=${classes}
        data-app=${this.appId}
        @mouseenter=${this.handleMouseEnter}
        @click=${this.handleClick}
      >
        <div class="tile-brand">
          ${this.appId === "youtube"
            ? html`
                <svg class="yt-icon" width="64" height="45" viewBox="0 0 64 45" fill="none" aria-hidden="true">
                  <rect width="64" height="45" rx="12" fill="#FF0033"></rect>
                  <path d="M26 14.5L42 22.5L26 30.5V14.5Z" fill="#FFFFFF"></path>
                </svg>
                <span class="brand-wordmark">YouTube</span>
              `
            : this.appId === "netflix"
              ? html`
                  <svg class="nf-logo" width="184" height="50" viewBox="0 0 184 50" fill="none" aria-label="Netflix">
                    <text
                      x="50%"
                      y="38"
                      text-anchor="middle"
                      fill="#E50914"
                      font-family="-apple-system, BlinkMacSystemFont, 'Inter', sans-serif"
                      font-size="42"
                      font-weight="800"
                      letter-spacing="0.06em"
                    >
                      NETFLIX
                    </text>
                  </svg>
                `
              : this.appId === "music"
                ? html`
                    <svg class="music-icon" width="56" height="56" viewBox="0 0 56 56" fill="none" aria-hidden="true">
                      <rect width="56" height="56" rx="15" fill="#1DB954"></rect>
                      <path
                        d="M36.5 16.5V33.2C36.5 36.2 34.0 38.5 30.9 38.5C27.8 38.5 25.5 36.4 25.5 33.7C25.5 31.0 27.8 29.0 30.9 29.0C32.0 29.0 33.0 29.3 33.8 29.7V21.7L23.5 24.3V36.4C23.5 39.4 21.0 41.7 17.9 41.7C14.8 41.7 12.5 39.6 12.5 36.9C12.5 34.2 14.8 32.2 17.9 32.2C19.0 32.2 20.0 32.5 20.8 32.9V19.6C20.8 18.5 21.6 17.5 22.7 17.2L34.0 14.4C35.4 14.1 36.5 15.1 36.5 16.5Z"
                        fill="#07120B"
                      ></path>
                    </svg>
                    <span class="brand-wordmark">DSSI Music</span>
                  `
                : html`
                    <svg class="games-icon" width="56" height="56" viewBox="0 0 56 56" fill="none" aria-hidden="true">
                      <rect width="56" height="56" rx="15" fill="#8B5CF6"></rect>
                      <rect
                        x="11"
                        y="19"
                        width="34"
                        height="18"
                        rx="9"
                        stroke="#0B0714"
                        stroke-width="1.8"
                        fill="#0B0714"
                      ></rect>
                      <path
                        d="M20.5 24.5V31.5M17 28H24"
                        stroke="#FFFFFF"
                        stroke-width="1.8"
                        stroke-linecap="round"
                      ></path>
                      <circle cx="34.5" cy="26" r="1.8" fill="#FFFFFF"></circle>
                      <circle cx="38.5" cy="29.5" r="1.8" fill="#FFFFFF"></circle>
                    </svg>
                    <span class="brand-wordmark">Games</span>
                  `}
        </div>
        <div class="tile-loader">
          ${this.launching && !this.paused ? html`<div class="ring-spinner"></div>` : nothing}
          <span class="loader-text">กำลังเปิด ${this.displayName}</span>
        </div>
      </article>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "app-card": AppCard;
  }
}
