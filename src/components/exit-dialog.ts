import { LitElement, css, html } from "lit";
import { customElement, property } from "lit/decorators.js";
import { shadowResetStyles } from "../styles/shared.ts";

@customElement("exit-dialog")
export class ExitDialog extends LitElement {
  @property({ type: Boolean })
  open = false;

  @property({ type: Number })
  focusIdx = 0;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
      }

      .dialog {
        position: fixed;
        top: 50%;
        left: 50%;
        z-index: 30;
        width: min(380px, calc(100vw - 48px));
        padding: 28px;
        border-radius: 24px;
        background: rgba(24, 24, 28, 0.94);
        border: 1px solid rgba(255, 255, 255, 0.12);
        backdrop-filter: none;
        -webkit-backdrop-filter: none;
        box-shadow: 0 32px 84px rgba(0, 0, 0, 0.72);
        text-align: center;
        opacity: 0;
        visibility: hidden;
        pointer-events: none;
        transform: translate(-50%, -48%) scale(0.96);
        transition:
          opacity 220ms ease,
          transform 280ms var(--ease-out),
          visibility 0s linear 220ms;
      }

      .dialog.is-open {
        opacity: 1;
        visibility: visible;
        pointer-events: auto;
        backdrop-filter: blur(16px);
        -webkit-backdrop-filter: blur(16px);
        transform: translate(-50%, -50%) scale(1);
        transition:
          opacity 220ms ease,
          transform 280ms var(--ease-out),
          visibility 0s linear 0s;
      }

      .dialog h2 {
        font-size: 20px;
        font-weight: 600;
        letter-spacing: -0.02em;
      }

      .dialog p {
        margin-top: 8px;
        font-size: 14px;
        color: var(--text-2);
        line-height: 1.5;
      }

      .dialog-actions {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 12px;
        margin-top: 24px;
      }

      .dialog-btn {
        height: 46px;
        border-radius: 14px;
        border: 1px solid var(--hairline);
        background: rgba(255, 255, 255, 0.06);
        color: var(--text-1);
        font-family: inherit;
        font-size: 15px;
        font-weight: 600;
        cursor: var(--cursor-pointer, pointer);
        outline: none;
        transition:
          transform 220ms var(--ease-out),
          background 160ms ease,
          color 160ms ease,
          border-color 160ms ease;
      }

      .dialog-btn.is-focused {
        transform: scale(1.04);
        background: #ffffff;
        border-color: #ffffff;
        color: #08080a;
      }
    `,
  ];

  private handleHover(idx: 0 | 1): void {
    this.dispatchEvent(
      new CustomEvent("exit-focus-change", { detail: { idx }, bubbles: true, composed: true }),
    );
  }

  private handleCancel(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("exit-cancel", { bubbles: true, composed: true }));
  }

  private handleConfirm(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("exit-confirm", { bubbles: true, composed: true }));
  }

  render() {
    return html`
      <div
        class="dialog ${this.open ? "is-open" : ""}"
        role="dialog"
        aria-modal="true"
        @click=${(e: Event) => e.stopPropagation()}
      >
        <h2>ออกจากโหมดทีวี?</h2>
        <p>ปิด Smart TV Launcher และกลับไปยังหน้าจอเดสก์ท็อป</p>
        <div class="dialog-actions">
          <button
            class="dialog-btn ${this.focusIdx === 0 ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            @mouseenter=${() => this.handleHover(0)}
            @click=${this.handleCancel}
          >
            ยกเลิก
          </button>
          <button
            class="dialog-btn ${this.focusIdx === 1 ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            @mouseenter=${() => this.handleHover(1)}
            @click=${this.handleConfirm}
          >
            ออก
          </button>
        </div>
      </div>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "exit-dialog": ExitDialog;
  }
}
