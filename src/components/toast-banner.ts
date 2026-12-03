import { LitElement, css, html } from "lit";
import { customElement, property } from "lit/decorators.js";
import { shadowResetStyles } from "../styles/shared.ts";

@customElement("toast-banner")
export class ToastBanner extends LitElement {
  @property({ type: String })
  message = "";

  @property({ type: Boolean })
  visible = false;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
      }

      .toast {
        position: fixed;
        bottom: 64px;
        left: 50%;
        transform: translateX(-50%) translateY(10px);
        z-index: 80;
        padding: 10px 18px;
        border-radius: 999px;
        background: rgba(28, 28, 34, 0.92);
        border: 1px solid rgba(255, 255, 255, 0.12);
        backdrop-filter: blur(20px);
        -webkit-backdrop-filter: blur(20px);
        color: var(--text-1);
        font-size: 13px;
        font-weight: 500;
        opacity: 0;
        pointer-events: none;
        transition:
          opacity 200ms ease,
          transform 240ms var(--ease-out);
        max-width: calc(100vw - 48px);
        text-align: center;
      }

      .toast.is-visible {
        opacity: 1;
        transform: translateX(-50%) translateY(0);
      }
    `,
  ];

  render() {
    return html`<div class="toast ${this.visible ? "is-visible" : ""}">${this.message}</div>`;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "toast-banner": ToastBanner;
  }
}
