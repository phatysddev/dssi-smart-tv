import type { ReactiveController, ReactiveControllerHost } from "lit";
import { env } from "../config/env.ts";
import { setWindowCursorVisible } from "../services/ipc.ts";

/**
 * Lit Reactive Controller that automatically hides the mouse cursor after `idleMs`
 * of pointer inactivity (NFR-2) and restores it immediately on mouse movement or click.
 */
export class CursorIdleController implements ReactiveController {
  private readonly host: ReactiveControllerHost;
  private readonly idleMs: number;
  private readonly shouldHide: () => boolean;
  private timer: number | null = null;
  private isHidden = false;

  constructor(
    host: ReactiveControllerHost,
    options: { idleMs?: number; shouldHide: () => boolean },
  ) {
    this.host = host;
    this.idleMs = options.idleMs ?? env.cursorIdleMs;
    this.shouldHide = options.shouldHide;
    this.host.addController(this);
  }

  hostConnected(): void {
    window.addEventListener("mousemove", this.wake, { passive: true });
    window.addEventListener("mousedown", this.wake, { passive: true });
    this.wake();
  }

  hostDisconnected(): void {
    window.removeEventListener("mousemove", this.wake);
    window.removeEventListener("mousedown", this.wake);
    this.clearTimer();
    this.setHidden(false);
  }

  /** Restores the cursor immediately and restarts the idle hide timer. */
  readonly wake = (): void => {
    this.setHidden(false);
    this.clearTimer();
    this.timer = window.setTimeout(() => {
      if (this.shouldHide()) {
        this.setHidden(true);
      }
    }, this.idleMs);
  };

  /** Forces the cursor visible and pauses hiding until `wake()` is called again. */
  show(): void {
    this.clearTimer();
    this.setHidden(false);
  }

  private clearTimer(): void {
    if (this.timer !== null) {
      window.clearTimeout(this.timer);
      this.timer = null;
    }
  }

  private setHidden(hidden: boolean): void {
    if (this.isHidden === hidden) return;
    this.isHidden = hidden;
    document.body.classList.toggle("cursor-hidden", hidden);
    void setWindowCursorVisible(!hidden);
  }
}
