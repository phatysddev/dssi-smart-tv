import { LitElement, css, html } from "lit";
import { customElement, property } from "lit/decorators.js";
import { shadowResetStyles } from "../styles/shared.ts";
import type { RemoteServerInfo } from "../types/index.ts";

/**
 * Converts an offline-generated SVG string into a sandboxed `data:image/svg+xml` URI.
 * Rendering via `<img>` guarantees browsers never execute scripts or event handlers
 * inside the SVG (W3C SVG-in-IMG sandboxing) and remains fully compliant with strict CSP.
 */
function svgToSafeDataUri(svgMarkup: string | undefined): string | null {
  if (!svgMarkup) return null;
  const trimmed = svgMarkup.trim();
  if (!trimmed.startsWith("<svg") && !trimmed.startsWith("<?xml")) {
    return null;
  }
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(trimmed)}`;
}

@customElement("remote-sheet")
export class RemoteSheet extends LitElement {
  @property({ type: Boolean })
  open = false;

  @property({ type: Object })
  info: RemoteServerInfo | null = null;

  @property({ type: Number })
  connectedCount = 0;

  @property({ type: Number })
  focusIdx: 0 | 1 = 1;

  static styles = [
    shadowResetStyles,
    css`
      :host {
        display: block;
      }

      /* FR-4.2 Centered Minimal QR Remote Modal */
      .qr-modal {
        position: fixed;
        top: 50%;
        left: 50%;
        z-index: 30;
        width: min(368px, calc(100vw - 48px));
        padding: 30px 28px 26px;
        border-radius: 28px;
        background: rgba(20, 20, 24, 0.94);
        border: 1px solid rgba(255, 255, 255, 0.11);
        backdrop-filter: none;
        -webkit-backdrop-filter: none;
        box-shadow:
          inset 0 1px 0 rgba(255, 255, 255, 0.08),
          0 36px 96px rgba(0, 0, 0, 0.78);
        display: flex;
        flex-direction: column;
        align-items: center;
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

      .qr-modal.is-open {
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

      .qr-status {
        display: inline-flex;
        align-items: center;
        gap: 7px;
        font-size: 12px;
        font-weight: 500;
        color: var(--text-2);
        margin-bottom: 10px;
      }

      .qr-status-dot {
        width: 6px;
        height: 6px;
        border-radius: 50%;
        background: rgba(255, 255, 255, 0.28);
        transition: background 200ms ease;
      }

      .qr-status.is-online {
        color: var(--text-1);
      }

      .qr-status.is-online .qr-status-dot {
        background: var(--live-green, #32d74b);
      }

      .qr-title {
        font-size: 21px;
        font-weight: 600;
        letter-spacing: -0.02em;
        color: var(--text-1);
      }

      .qr-desc {
        margin-top: 6px;
        font-size: 13px;
        color: var(--text-2);
        line-height: 1.45;
      }

      .qr-box {
        margin-top: 22px;
        width: 204px;
        height: 204px;
        padding: 14px;
        border-radius: 22px;
        background: #ffffff;
        box-shadow: 0 16px 40px rgba(0, 0, 0, 0.45);
        display: flex;
        align-items: center;
        justify-content: center;
        overflow: hidden;
      }

      .qr-img {
        width: 100%;
        height: 100%;
        display: block;
        object-fit: contain;
      }

      .qr-placeholder {
        font-size: 12px;
        color: #55555e;
      }

      .qr-address {
        margin-top: 16px;
        max-width: 100%;
        font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
        font-size: 12px;
        color: var(--text-3);
        letter-spacing: 0.02em;
        line-height: 1.45;
        overflow-wrap: anywhere;
      }

      .qr-address strong {
        color: var(--text-2);
        font-weight: 500;
      }

      .qr-sub-address {
        margin-top: 4px;
        font-size: 11px;
        color: var(--text-3);
      }

      .qr-actions {
        width: 100%;
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 10px;
        margin-top: 22px;
      }

      .dialog-btn {
        height: 44px;
        border-radius: 14px;
        border: 1px solid var(--hairline);
        background: rgba(255, 255, 255, 0.055);
        color: var(--text-1);
        font-family: inherit;
        font-size: 14px;
        font-weight: 600;
        cursor: var(--cursor-pointer, pointer);
        outline: none;
        transition:
          transform 200ms var(--ease-out),
          background 160ms ease,
          color 160ms ease,
          border-color 160ms ease;
      }

      .dialog-btn:hover {
        background: rgba(255, 255, 255, 0.1);
      }

      .dialog-btn.is-focused {
        transform: scale(1.03);
        background: #f5f5f7;
        border-color: #f5f5f7;
        color: #08080a;
      }
    `,
  ];

  private handleHover(idx: 0 | 1): void {
    this.dispatchEvent(
      new CustomEvent("remote-focus-change", { detail: { idx }, bubbles: true, composed: true }),
    );
  }

  private handleRegenerate(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("remote-regenerate", { bubbles: true, composed: true }));
  }

  private handleClose(e: Event): void {
    e.stopPropagation();
    (e.currentTarget as HTMLElement | null)?.blur();
    this.dispatchEvent(new CustomEvent("remote-close", { bubbles: true, composed: true }));
  }

  private providerLabel(provider: RemoteServerInfo["tunnelProvider"]): string {
    switch (provider) {
      case "cloudflare":
        return "Cloudflare";
      case "tailscale":
        return "Tailscale";
      case "custom":
        return "Custom";
      default:
        return "Public";
    }
  }

  render() {
    const count = this.connectedCount;
    const online = count > 0;
    const hasPublicUrl = Boolean(this.info?.publicUrl);
    const isConnectingTunnel = !hasPublicUrl && this.info?.tunnelStatus === "connecting";
    const statusText = online
      ? `เชื่อมต่อแล้ว ${count} เครื่อง`
      : hasPublicUrl
        ? `Public URL · ${this.providerLabel(this.info?.tunnelProvider)}`
        : isConnectingTunnel
          ? "กำลังสร้าง Public URL..."
          : "รอการเชื่อมต่อ";
    const descText = hasPublicUrl
      ? "สแกนด้วยกล้องสมาร์ทโฟนได้จากทุกเครือข่าย"
      : isConnectingTunnel
        ? "สแกนผ่าน Wi-Fi ได้ทันที (กำลังเชื่อมต่อ Public URL)"
        : "สแกนด้วยกล้องสมาร์ทโฟนในวง Wi-Fi เดียวกัน";
    const publicHost = this.info?.publicUrl?.replace(/^https?:\/\//i, "") ?? "";
    const qrDataUri = svgToSafeDataUri(this.info?.qrSvg);

    return html`
      <div
        class="qr-modal ${this.open ? "is-open" : ""}"
        role="dialog"
        aria-modal="true"
        aria-label="Mobile Remote"
        @click=${(e: Event) => e.stopPropagation()}
      >
        <div class="qr-status ${online || hasPublicUrl ? "is-online" : ""}">
          <span class="qr-status-dot"></span>
          <span>${statusText}</span>
        </div>

        <h2 class="qr-title">รีโมทบนมือถือ</h2>
        <p class="qr-desc">${descText}</p>

        <div class="qr-box">
          ${qrDataUri
            ? html`<img
                class="qr-img"
                src=${qrDataUri}
                alt="Remote Pairing QR Code"
                draggable="false"
              />`
            : html`<span class="qr-placeholder">กำลังเตรียม QR...</span>`}
        </div>

        <div class="qr-address">
          ${this.info
            ? hasPublicUrl
              ? html`
                  <div><strong>${publicHost}</strong> · <span>${this.info.token}</span></div>
                  <div class="qr-sub-address">LAN: ${this.info.ip}:${this.info.port}</div>
                `
              : html`<strong>${this.info.ip}:${this.info.port}</strong> · <span>${this.info.token}</span>`
            : html`<span>กำลังเริ่มต้นเซิร์ฟเวอร์...</span>`}
        </div>

        <div class="qr-actions">
          <button
            class="dialog-btn ${this.focusIdx === 0 ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            @mouseenter=${() => this.handleHover(0)}
            @click=${this.handleRegenerate}
          >
            รีเซ็ตรหัส
          </button>
          <button
            class="dialog-btn ${this.focusIdx === 1 ? "is-focused" : ""}"
            type="button"
            tabindex="-1"
            @mouseenter=${() => this.handleHover(1)}
            @click=${this.handleClose}
          >
            เสร็จสิ้น
          </button>
        </div>
      </div>
    `;
  }
}

declare global {
  interface HTMLElementTagNameMap {
    "remote-sheet": RemoteSheet;
  }
}
