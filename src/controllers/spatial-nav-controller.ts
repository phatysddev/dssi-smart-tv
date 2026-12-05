import type { ReactiveController, ReactiveControllerHost } from "lit";
import type {
  AppId,
  AudioStatus,
  FocusCol,
  FocusRow,
  NavKey,
  OverlayMode,
  RemoteAction,
} from "../types/index.ts";

export interface SpatialNavCallbacks {
  isBusy: () => boolean;
  isTextEntryActive?: () => boolean;
  getAudio: () => AudioStatus;
  onLaunch: (appId: AppId) => void;
  onForceCloseActiveApp: () => void;
  onRemoteOpened: () => void;
  onAudioOpened: () => void;
  onSettingsOpened?: () => void;
  onSettingsNav?: (key: NavKey) => boolean;
  onGamesOpened?: () => void;
  onGamesNav?: (key: NavKey) => boolean;
  onRegenerateRemoteToken: () => void;
  onVolumeChange: (nextVolume: number) => void;
  onMuteToggle: () => void;
  onSinkSelect: (sinkId: string) => void;
  onConfirmExit: () => void;
}

const REMOTE_ACTION_TO_NAV: Partial<Record<RemoteAction, NavKey>> = {
  up: "ArrowUp",
  down: "ArrowDown",
  left: "ArrowLeft",
  right: "ArrowRight",
  select: "Enter",
  back: "Escape",
  home: "Home",
};

/**
 * Lit Reactive Controller encapsulating 10-foot 2D Spatial Navigation,
 * overlay focus state, local Home shortcuts (`R`, `Q`, `Ctrl+Q`, `S`, `M`),
 * ambient backdrop tinting, and Mobile Remote action dispatch (FR-1.3, FR-1.5, FR-4.4).
 *
 * Grid layout:
 * - Row 0 = [0: Remote, 1: Audio, 2: Settings, 3: Exit]
 * - Row 1 = [0: YouTube, 1: Netflix, 2: DSSI Music, 3: Games]
 */
export class SpatialNavController implements ReactiveController {
  private readonly host: ReactiveControllerHost;
  private readonly callbacks: SpatialNavCallbacks;

  row: FocusRow = 1;
  col: FocusCol = 0;
  overlay: OverlayMode = null;
  remoteIdx: 0 | 1 = 1;
  audioIdx = 0;
  exitIdx: 0 | 1 = 0;

  constructor(host: ReactiveControllerHost, callbacks: SpatialNavCallbacks) {
    this.host = host;
    this.callbacks = callbacks;
    this.host.addController(this);
  }

  hostConnected(): void {
    window.addEventListener("keydown", this.handleKeyDown);
    this.updateAmbientLight();
  }

  hostDisconnected(): void {
    window.removeEventListener("keydown", this.handleKeyDown);
  }

  setFocusTarget(row: FocusRow, col: FocusCol): void {
    if (this.overlay !== null || this.callbacks.isBusy()) return;
    this.row = row;
    this.col = col;
    this.updateAmbientLight();
    this.host.requestUpdate();
  }

  focusAppCard(appId: AppId): void {
    this.row = 1;
    this.col = appId === "youtube" ? 0 : appId === "netflix" ? 1 : 2;
    this.updateAmbientLight();
    this.host.requestUpdate();
  }

  setRemoteIdx(idx: 0 | 1): void {
    this.remoteIdx = idx;
    this.host.requestUpdate();
  }

  setAudioIdx(idx: number): void {
    this.audioIdx = idx;
    this.host.requestUpdate();
  }

  setExitIdx(idx: 0 | 1): void {
    this.exitIdx = idx;
    this.host.requestUpdate();
  }

  clampAudioIdx(sinkCount: number): void {
    if (this.audioIdx > sinkCount) {
      this.audioIdx = sinkCount;
      this.host.requestUpdate();
    }
  }

  openRemote(): void {
    if (this.callbacks.isBusy()) return;
    this.overlay = "remote";
    this.remoteIdx = 1;
    this.host.requestUpdate();
    this.callbacks.onRemoteOpened();
  }

  openAudio(): void {
    if (this.callbacks.isBusy()) return;
    this.overlay = "audio";
    this.audioIdx = 0;
    this.host.requestUpdate();
    this.callbacks.onAudioOpened();
  }

  openSettings(): void {
    if (this.callbacks.isBusy()) return;
    this.overlay = "settings";
    this.host.requestUpdate();
    this.callbacks.onSettingsOpened?.();
  }

  toggleSettings(): void {
    if (this.callbacks.isBusy()) return;
    if (this.overlay === "settings") {
      this.closeOverlays();
    } else {
      this.openSettings();
    }
  }

  openExit(): void {
    if (this.callbacks.isBusy()) return;
    this.overlay = "exit";
    this.exitIdx = 0;
    this.host.requestUpdate();
  }

  openGames(): void {
    if (this.callbacks.isBusy()) return;
    this.overlay = "games";
    this.host.requestUpdate();
    this.callbacks.onGamesOpened?.();
  }

  closeOverlays(): void {
    if (this.overlay !== null) {
      this.overlay = null;
      this.host.requestUpdate();
    }
    this.updateAmbientLight();
  }

  updateAmbientLight(): void {
    if (this.row === 1 && this.col === 0) {
      document.documentElement.style.setProperty("--ambient-rgb", "255, 0, 51");
      document.documentElement.style.setProperty("--ambient-alpha", "0.13");
    } else if (this.row === 1 && this.col === 1) {
      document.documentElement.style.setProperty("--ambient-rgb", "229, 9, 20");
      document.documentElement.style.setProperty("--ambient-alpha", "0.14");
    } else if (this.row === 1 && this.col === 2) {
      document.documentElement.style.setProperty("--ambient-rgb", "29, 185, 84");
      document.documentElement.style.setProperty("--ambient-alpha", "0.14");
    } else if (this.row === 1 && this.col === 3) {
      document.documentElement.style.setProperty("--ambient-rgb", "139, 92, 246");
      document.documentElement.style.setProperty("--ambient-alpha", "0.16");
    } else {
      document.documentElement.style.setProperty("--ambient-rgb", "255, 255, 255");
      document.documentElement.style.setProperty("--ambient-alpha", "0.05");
    }
  }

  handleRemoteAction(action: RemoteAction): void {
    // Auto-dismiss QR modal once the user starts navigating from their phone.
    if (this.overlay === "remote") {
      this.closeOverlays();
      if (action === "back" || action === "home") {
        return;
      }
    }

    const navKey = REMOTE_ACTION_TO_NAV[action];
    if (navKey) {
      this.dispatchNavigation(navKey);
    }
  }

  dispatchNavigation(key: NavKey): void {
    if (key === "Home") {
      if (this.callbacks.isBusy()) {
        this.callbacks.onForceCloseActiveApp();
      } else if (this.overlay !== null) {
        this.closeOverlays();
      } else {
        this.row = 1;
        this.col = 0;
        this.updateAmbientLight();
        this.host.requestUpdate();
      }
      return;
    }

    if (this.overlay === "remote") {
      this.dispatchRemoteModalNav(key);
      return;
    }

    if (this.overlay === "audio") {
      this.dispatchAudioSheetNav(key);
      return;
    }

    if (this.overlay === "settings") {
      if (this.callbacks.onSettingsNav?.(key)) {
        return;
      }
      if (key === "Escape") {
        this.closeOverlays();
      }
      return;
    }

    if (this.overlay === "exit") {
      this.dispatchExitDialogNav(key);
      return;
    }

    if (this.overlay === "games") {
      if (this.callbacks.onGamesNav?.(key)) {
        return;
      }
      if (key === "Escape") {
        this.closeOverlays();
      }
      return;
    }

    // Home Launcher (locked while launching or streaming app is active)
    if (this.callbacks.isBusy()) return;

    const rowLen = 4;
    if (key === "ArrowRight") {
      this.col = ((this.col + 1) % rowLen) as FocusCol;
      this.updateAmbientLight();
      this.host.requestUpdate();
    } else if (key === "ArrowLeft") {
      this.col = ((this.col - 1 + rowLen) % rowLen) as FocusCol;
      this.updateAmbientLight();
      this.host.requestUpdate();
    } else if (key === "ArrowUp") {
      if (this.row === 1) {
        this.row = 0;
        this.updateAmbientLight();
        this.host.requestUpdate();
      }
    } else if (key === "ArrowDown") {
      if (this.row === 0) {
        this.row = 1;
        this.updateAmbientLight();
        this.host.requestUpdate();
      }
    } else if (key === "Enter") {
      this.activateFocused();
    }
  }

  private dispatchRemoteModalNav(key: NavKey): void {
    if (key === "Escape") {
      this.closeOverlays();
    } else if (key === "ArrowLeft" || key === "ArrowRight") {
      this.remoteIdx = this.remoteIdx === 0 ? 1 : 0;
      this.host.requestUpdate();
    } else if (key === "Enter") {
      if (this.remoteIdx === 0) {
        this.callbacks.onRegenerateRemoteToken();
      } else {
        this.closeOverlays();
      }
    }
  }

  private dispatchAudioSheetNav(key: NavKey): void {
    const audio = this.callbacks.getAudio();
    const max = audio.sinks.length;

    if (key === "Escape") {
      this.closeOverlays();
    } else if (key === "ArrowDown") {
      this.audioIdx = Math.min(max, this.audioIdx + 1);
      this.host.requestUpdate();
    } else if (key === "ArrowUp") {
      this.audioIdx = Math.max(0, this.audioIdx - 1);
      this.host.requestUpdate();
    } else if (key === "ArrowLeft" && this.audioIdx === 0) {
      this.callbacks.onVolumeChange(audio.volume - 5);
    } else if (key === "ArrowRight" && this.audioIdx === 0) {
      this.callbacks.onVolumeChange(audio.volume + 5);
    } else if (key === "Enter") {
      if (this.audioIdx === 0) {
        this.callbacks.onMuteToggle();
      } else {
        const sink = audio.sinks[this.audioIdx - 1];
        if (sink) {
          this.callbacks.onSinkSelect(sink.id);
        }
      }
    }
  }

  private dispatchExitDialogNav(key: NavKey): void {
    if (key === "Escape") {
      this.closeOverlays();
    } else if (key === "ArrowLeft" || key === "ArrowRight") {
      this.exitIdx = this.exitIdx === 0 ? 1 : 0;
      this.host.requestUpdate();
    } else if (key === "Enter") {
      if (this.exitIdx === 0) {
        this.closeOverlays();
      } else {
        this.callbacks.onConfirmExit();
      }
    }
  }

  private activateFocused(): void {
    if (this.row === 0 && this.col === 0) {
      this.openRemote();
    } else if (this.row === 0 && this.col === 1) {
      this.openAudio();
    } else if (this.row === 0 && this.col === 2) {
      this.openSettings();
    } else if (this.row === 0 && this.col === 3) {
      this.openExit();
    } else if (this.row === 1 && this.col === 0) {
      this.callbacks.onLaunch("youtube");
    } else if (this.row === 1 && this.col === 1) {
      this.callbacks.onLaunch("netflix");
    } else if (this.row === 1 && this.col === 2) {
      this.callbacks.onLaunch("music");
    } else {
      this.openGames();
    }
  }

  private readonly handleKeyDown = (e: KeyboardEvent): void => {
    if (this.callbacks.isTextEntryActive?.()) {
      return;
    }

    // Prevent Tab from moving native DOM focus independently of 10-foot spatial focus
    if (e.key === "Tab") {
      e.preventDefault();
      return;
    }

    const lowerKey = e.key.toLowerCase();

    // Ignore key auto-repeat on action/trigger keys to avoid accidental double toggles
    if (
      e.repeat &&
      (e.key === "Enter" ||
        e.key === " " ||
        e.key === "Escape" ||
        e.key === "F12" ||
        lowerKey === "q" ||
        lowerKey === "r" ||
        lowerKey === "s" ||
        lowerKey === "m")
    ) {
      e.preventDefault();
      return;
    }

    // Local fallback for F12 / Alt+Home if launcher window itself has focus while an app is active
    if (e.key === "F12" || (e.altKey && e.key === "Home")) {
      e.preventDefault();
      this.dispatchNavigation("Home");
      return;
    }

    if (e.altKey && lowerKey === "s" && !this.callbacks.isBusy()) {
      e.preventDefault();
      this.toggleSettings();
      return;
    }

    if (this.overlay === "audio" && !e.ctrlKey && !e.altKey && !e.metaKey && lowerKey === "m") {
      e.preventDefault();
      this.callbacks.onMuteToggle();
      return;
    }

    // Local Home Shortcuts: Q / Ctrl+Q (Exit), R (Remote QR), and S (Settings) — NEVER global shortcuts
    if (!this.callbacks.isBusy() && this.overlay === null) {
      if (
        (e.ctrlKey && lowerKey === "q") ||
        (!e.ctrlKey && !e.altKey && !e.metaKey && lowerKey === "q")
      ) {
        e.preventDefault();
        this.openExit();
        return;
      }
      if (!e.ctrlKey && !e.altKey && !e.metaKey && lowerKey === "r") {
        e.preventDefault();
        this.openRemote();
        return;
      }
      if (!e.ctrlKey && !e.altKey && !e.metaKey && lowerKey === "s") {
        e.preventDefault();
        this.openSettings();
        return;
      }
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
      this.dispatchNavigation(e.key === " " ? "Enter" : (e.key as NavKey));
    }
  };
}
