/*!
 * DSSI Game SDK v1 — build TV games that use phones as gamepads.
 *
 * Usage (in your game's index.html):
 *   <script src="/games/_sdk/dssi-game-sdk.js"></script>
 *   <script>
 *     DSSI.on("input", (e) => { ... e.slot, e.button, e.pressed ... });
 *     DSSI.ready();
 *   </script>
 *
 * The game runs inside a sandboxed iframe on the TV. Input from phone pads arrives via
 * `postMessage` from the DSSI host. When opened directly in a browser (no host), the SDK
 * enters "standalone" mode with keyboard input so you can develop without a TV:
 *   P1: Arrow keys + Enter(A) / Shift(B) / Space(start)
 *   P2: WASD + F(A) / G(B) / Tab(start)
 */
(function (global) {
  "use strict";

  var SDK_VERSION = 1;
  var BUTTONS = ["up", "down", "left", "right", "a", "b", "x", "y", "start"];
  var host = global.parent && global.parent !== global ? global.parent : null;
  var listeners = {};
  var players = {}; // slot -> { slot, connected }
  var held = {}; // slot -> { button: true }
  var axes = {}; // slot -> { x, y }
  var readySent = false;

  function emit(name, a, b) {
    var list = listeners[name];
    if (!list) return;
    for (var i = 0; i < list.length; i++) {
      try {
        list[i](a, b);
      } catch (err) {
        console.error("[DSSI] listener error", err);
      }
    }
  }

  function toHost(msg) {
    if (!host) return;
    msg.__dssi = SDK_VERSION;
    // Host validates `event.source`; game runs in an opaque-origin sandbox, so "*" is required.
    host.postMessage(msg, "*");
  }

  function setPlayers(list) {
    var next = {};
    for (var i = 0; i < list.length; i++) {
      var p = list[i];
      if (typeof p.slot !== "number") continue;
      next[p.slot] = { slot: p.slot, connected: !!p.connected };
    }
    Object.keys(next).forEach(function (k) {
      var was = players[k] && players[k].connected;
      if (next[k].connected && !was) emit("playerJoin", next[k]);
      if (!next[k].connected && was) {
        held[k] = {};
        axes[k] = { x: 0, y: 0 };
        emit("playerLeave", next[k]);
      }
    });
    players = next;
    emit("players", DSSI.players());
  }

  function handleInput(e) {
    var slot = e.slot | 0;
    if (!slot) return;
    if (e.kind === "button" && BUTTONS.indexOf(e.button) >= 0) {
      held[slot] = held[slot] || {};
      held[slot][e.button] = !!e.pressed;
      var evt = { slot: slot, button: e.button, pressed: !!e.pressed };
      emit("input", evt);
      emit(e.pressed ? "press" : "release", evt);
    } else if (e.kind === "axis") {
      var x = Math.max(-1, Math.min(1, +e.x || 0));
      var y = Math.max(-1, Math.min(1, +e.y || 0));
      axes[slot] = { x: x, y: y };
      emit("axis", { slot: slot, x: x, y: y });
    }
  }

  global.addEventListener("message", function (ev) {
    if (!host || ev.source !== host) return;
    var d = ev.data;
    if (!d || d.__dssi !== SDK_VERSION || typeof d.type !== "string") return;
    if (d.type === "init") {
      DSSI.game = d.game || null;
      setPlayers(d.players || []);
      emit("init", d.game || null);
    } else if (d.type === "players") {
      setPlayers(d.players || []);
    } else if (d.type === "input") {
      handleInput(d);
    } else if (d.type === "pause") {
      emit("pause");
    } else if (d.type === "resume") {
      emit("resume");
    }
  });

  // Keyboard: in hosted mode only system keys are forwarded; in standalone mode keys emulate pads.
  var KEYMAP = {
    ArrowUp: [1, "up"], ArrowDown: [1, "down"], ArrowLeft: [1, "left"], ArrowRight: [1, "right"],
    Enter: [1, "a"], Shift: [1, "b"], " ": [1, "start"],
    w: [2, "up"], s: [2, "down"], a: [2, "left"], d: [2, "right"],
    f: [2, "a"], g: [2, "b"], Tab: [2, "start"],
  };

  function onKey(ev, pressed) {
    if (host && pressed && (ev.key === "Escape" || ev.key === "F12" || ev.key === "Home" || ev.key === "Backspace")) {
      ev.preventDefault();
      toHost({ type: "key", key: ev.key === "Backspace" ? "Escape" : ev.key });
      return;
    }
    var key = ev.key.length === 1 ? ev.key.toLowerCase() : ev.key;
    var m = KEYMAP[key];
    if (!m) return;
    ev.preventDefault();
    if (ev.repeat) return;
    // Keyboard drives P1/P2 in both standalone and hosted mode (handy for testing on the TV).
    handleInput({ slot: m[0], kind: "button", button: m[1], pressed: pressed });
  }
  global.addEventListener("keydown", function (ev) { onKey(ev, true); });
  global.addEventListener("keyup", function (ev) { onKey(ev, false); });

  var DSSI = {
    version: SDK_VERSION,
    /** True when running inside the DSSI Smart TV host. */
    hosted: !!host,
    /** Manifest of the running game (hosted mode only). */
    game: null,

    /** Subscribe: "input" | "press" | "release" | "axis" | "playerJoin" | "playerLeave" | "players" | "init" | "pause" | "resume". */
    on: function (name, fn) {
      (listeners[name] = listeners[name] || []).push(fn);
      return function () { DSSI.off(name, fn); };
    },
    off: function (name, fn) {
      var list = listeners[name] || [];
      var i = list.indexOf(fn);
      if (i >= 0) list.splice(i, 1);
    },

    /** List of player slots `{ slot, connected }`. */
    players: function () {
      return Object.keys(players).map(function (k) { return players[k]; });
    },
    connectedCount: function () {
      return DSSI.players().filter(function (p) { return p.connected; }).length;
    },
    /** Polling API for game loops. */
    isDown: function (slot, button) {
      return !!(held[slot] && held[slot][button]);
    },
    axis: function (slot) {
      return axes[slot] || { x: 0, y: 0 };
    },

    /** Tell the host the game has loaded (hides the loading screen). */
    ready: function () {
      if (readySent) return;
      readySent = true;
      toHost({ type: "ready" });
    },
    /** Haptic feedback on a player's phone (ms clamped by host to 600). */
    vibrate: function (slot, ms) {
      toHost({ type: "vibrate", slot: slot | 0, ms: Math.max(1, Math.min(600, ms | 0 || 60)) });
    },
    /** Ask the host to show the "scan to join" QR panel (e.g. on a lobby/pause screen). */
    showJoin: function (visible) {
      toHost({ type: "show_join", visible: visible !== false });
    },
    /** Return to the Game Hub. */
    exit: function () {
      toHost({ type: "exit" });
    },
  };

  if (!host) {
    // Standalone dev mode: pretend two keyboard players are connected.
    setTimeout(function () {
      setPlayers([{ slot: 1, connected: true }, { slot: 2, connected: true }]);
    }, 0);
  } else {
    toHost({ type: "hello", sdk: SDK_VERSION });
  }

  global.DSSI = DSSI;
})(typeof window !== "undefined" ? window : this);
