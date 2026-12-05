/*!
 * DSSI Game SDK v1 — 2D Couch-TV Game Engine & Phone Gamepad Bridge.
 *
 * Quickstart:
 *   <script src="/games/_sdk/dssi-game-sdk.js"></script>
 *   <script>
 *     DSSI.createGame({
 *       update(dt, g) { ... DSSI.vec(1), DSSI.pressed(1, "a") ... },
 *       draw(g) { ... DSSI.fx.draw(g.ctx) ... }
 *     });
 *   </script>
 *
 * Standalone Dev Mode (opened directly in a browser without TV host):
 *   P1: Arrow keys + Enter/Z(A), Shift/X(B), C(X), V(Y), Space(START)
 *   P2: WASD + F(A), G(B), H(X), J(Y), Tab(START)
 *   F2: Toggle Dev Inspector (FPS + simulated P1/P2 join/leave)
 */
(function (global) {
  "use strict";

  var SDK_VERSION = 1;
  var BUTTONS = ["up", "down", "left", "right", "a", "b", "x", "y", "start"];
  var host = global.parent && global.parent !== global ? global.parent : null;
  var listeners = {};
  var menuListeners = [];
  var players = {}; // slot -> { slot, connected }
  var held = {}; // slot -> { button: true }
  var prevHeld = {};
  var frameHeld = {};
  var axes = {}; // slot -> { x, y }
  var hwHeld = {}; // physical USB/BT gamepad held buttons
  var hwAxes = {}; // physical USB/BT gamepad axes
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

  // ---------------------------------------------------------------------------
  // 1. Storage (Host disk JSON in hosted mode; safe localStorage fallback standalone)
  // ---------------------------------------------------------------------------
  var storeData = {};
  var storeSaveTimer = null;
  var standaloneStorageKey = "dssi_game_standalone_v1";

  function hydrateStorage(incoming) {
    if (incoming && typeof incoming === "object" && !Array.isArray(incoming)) {
      storeData = Object.assign({}, incoming);
      return;
    }
    if (!host) {
      try {
        var raw = global.localStorage.getItem(standaloneStorageKey);
        if (raw) {
          var parsed = JSON.parse(raw);
          if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
            storeData = parsed;
          }
        }
      } catch (e) {}
    }
  }

  function flushStorage() {
    if (storeSaveTimer !== null) {
      clearTimeout(storeSaveTimer);
      storeSaveTimer = null;
    }
    if (host) {
      toHost({ type: "save_storage", data: storeData });
    } else {
      try {
        global.localStorage.setItem(standaloneStorageKey, JSON.stringify(storeData));
      } catch (e) {}
    }
  }

  function scheduleStorageSave() {
    if (storeSaveTimer !== null) clearTimeout(storeSaveTimer);
    storeSaveTimer = setTimeout(flushStorage, 120);
  }

  var storageApi = {
    get: function (key, fallback) {
      return Object.prototype.hasOwnProperty.call(storeData, key) ? storeData[key] : fallback;
    },
    set: function (key, value) {
      if (typeof key !== "string" || !key) return;
      storeData[key] = value;
      scheduleStorageSave();
    },
    remove: function (key) {
      if (Object.prototype.hasOwnProperty.call(storeData, key)) {
        delete storeData[key];
        scheduleStorageSave();
      }
    },
    clear: function () {
      storeData = {};
      flushStorage();
    },
    all: function () {
      return Object.assign({}, storeData);
    },
    flush: flushStorage,
  };

  // ---------------------------------------------------------------------------
  // 2. Players & Input State (Phone WS + Keyboard + Physical USB/BT Gamepad)
  // ---------------------------------------------------------------------------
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
        prevHeld[k] = {};
        frameHeld[k] = {};
        axes[k] = { x: 0, y: 0 };
        emit("playerLeave", next[k]);
      }
    });
    players = next;
    emit("players", DSSI.players());
  }

  function emitMenu(slot, action) {
    for (var i = 0; i < menuListeners.length; i++) {
      try {
        menuListeners[i]({ slot: slot, action: action });
      } catch (err) {
        console.error("[DSSI] menu listener error", err);
      }
    }
  }

  var BTN_TO_MENU = {
    up: "up",
    down: "down",
    left: "left",
    right: "right",
    a: "confirm",
    b: "cancel",
    start: "start",
  };

  function handleInput(e) {
    ensureAudio();
    var slot = e.slot | 0;
    if (!slot) return;
    if (e.kind === "button" && BUTTONS.indexOf(e.button) >= 0) {
      held[slot] = held[slot] || {};
      var was = !!held[slot][e.button];
      held[slot][e.button] = !!e.pressed;
      var evt = { slot: slot, button: e.button, pressed: !!e.pressed };
      emit("input", evt);
      emit(e.pressed ? "press" : "release", evt);
      if (e.pressed && !was && BTN_TO_MENU[e.button]) {
        emitMenu(slot, BTN_TO_MENU[e.button]);
      }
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
      if (d.storage) hydrateStorage(d.storage);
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

  var KEYMAP = {
    ArrowUp: [1, "up"], ArrowDown: [1, "down"], ArrowLeft: [1, "left"], ArrowRight: [1, "right"],
    Enter: [1, "a"], z: [1, "a"], Shift: [1, "b"], x: [1, "b"], c: [1, "x"], v: [1, "y"], " ": [1, "start"],
    w: [2, "up"], s: [2, "down"], a: [2, "left"], d: [2, "right"],
    f: [2, "a"], g: [2, "b"], h: [2, "x"], j: [2, "y"], Tab: [2, "start"],
  };

  function onKey(ev, pressed) {
    if (!host && pressed && ev.key === "F2") {
      ev.preventDefault();
      toggleInspector();
      return;
    }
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
    handleInput({ slot: m[0], kind: "button", button: m[1], pressed: pressed });
  }
  global.addEventListener("keydown", function (ev) { onKey(ev, true); });
  global.addEventListener("keyup", function (ev) { onKey(ev, false); });

  var HW_BTN_MAP = {
    0: "a", 1: "b", 2: "x", 3: "y", 9: "start",
    12: "up", 13: "down", 14: "left", 15: "right",
  };

  function pollHardwareGamepads() {
    if (!global.navigator || typeof global.navigator.getGamepads !== "function") return;
    var pads;
    try { pads = global.navigator.getGamepads(); } catch (e) { return; }
    if (!pads) return;
    var slot = 1;
    for (var i = 0; i < pads.length && slot <= 2; i++) {
      var pad = pads[i];
      if (!pad || !pad.connected) continue;
      var ax = +(pad.axes[0] || 0);
      var ay = +(pad.axes[1] || 0);
      var mag = Math.hypot(ax, ay);
      hwAxes[slot] = mag > 0.15 ? { x: Math.max(-1, Math.min(1, ax)), y: Math.max(-1, Math.min(1, ay)) } : { x: 0, y: 0 };

      hwHeld[slot] = hwHeld[slot] || {};
      Object.keys(HW_BTN_MAP).forEach(function (idxStr) {
        var btnName = HW_BTN_MAP[idxStr];
        var bObj = pad.buttons[idxStr | 0];
        var down = !!(bObj && bObj.pressed);
        var was = !!hwHeld[slot][btnName];
        if (down !== was) {
          hwHeld[slot][btnName] = down;
          var evt = { slot: slot, button: btnName, pressed: down };
          emit("input", evt);
          emit(down ? "press" : "release", evt);
          if (down && BTN_TO_MENU[btnName]) emitMenu(slot, BTN_TO_MENU[btnName]);
        }
      });
      slot++;
    }
  }

  var menuAxisState = { 1: { dir: null, timer: 0 }, 2: { dir: null, timer: 0 } };

  function stepInput(dt) {
    pollHardwareGamepads();
    var stepDt = typeof dt === "number" && dt > 0 ? dt : 1 / 60;
    for (var s = 1; s <= 2; s++) {
      prevHeld[s] = frameHeld[s] || {};
      var next = {};
      var srcA = held[s] || {};
      var srcB = hwHeld[s] || {};
      for (var i = 0; i < BUTTONS.length; i++) {
        var b = BUTTONS[i];
        next[b] = !!(srcA[b] || srcB[b]);
      }
      frameHeld[s] = next;

      // Analog stick -> onMenu auto-repeat
      if (menuListeners.length > 0) {
        var ax = effectiveAxis(s);
        var m = Math.hypot(ax.x, ax.y);
        var st = menuAxisState[s];
        if (m < 0.25) {
          st.dir = null;
          st.timer = 0;
        } else if (m >= 0.52) {
          var dir = Math.abs(ax.x) > Math.abs(ax.y)
            ? (ax.x > 0 ? "right" : "left")
            : (ax.y > 0 ? "down" : "up");
          if (st.dir !== dir) {
            st.dir = dir;
            st.timer = 0.24;
            emitMenu(s, dir);
          } else {
            st.timer -= stepDt;
            if (st.timer <= 0) {
              st.timer = 0.16;
              emitMenu(s, dir);
            }
          }
        }
      }
    }
  }

  function rawIsDown(slot, button) {
    return !!((held[slot] && held[slot][button]) || (hwHeld[slot] && hwHeld[slot][button]));
  }

  function effectiveAxis(slot) {
    var a = axes[slot] || { x: 0, y: 0 };
    if (Math.hypot(a.x, a.y) > 0.12) return a;
    var h = hwAxes[slot];
    if (h && Math.hypot(h.x, h.y) > 0.12) return h;
    return { x: 0, y: 0 };
  }

  function readVec(slot, deadzone) {
    var dz = typeof deadzone === "number" ? deadzone : 0.16;
    var a = effectiveAxis(slot);
    var x = a.x, y = a.y;
    var mag = Math.hypot(x, y);
    if (mag <= dz) {
      x = (rawIsDown(slot, "right") ? 1 : 0) - (rawIsDown(slot, "left") ? 1 : 0);
      y = (rawIsDown(slot, "down") ? 1 : 0) - (rawIsDown(slot, "up") ? 1 : 0);
      mag = Math.hypot(x, y);
      if (mag > 1) { x /= mag; y /= mag; mag = 1; }
    } else if (mag > 1) {
      x /= mag; y /= mag; mag = 1;
    }
    return {
      x: x,
      y: y,
      mag: mag,
      angle: mag > 0 ? Math.atan2(y, x) : 0,
      active: mag > dz,
    };
  }

  // ---------------------------------------------------------------------------
  // 3. Phone HUD & Dynamic Controller Layout (rate-throttled & deduplicated)
  // ---------------------------------------------------------------------------
  var hudCache = {}; // slot -> { key, timer, lastSent, pending }

  function setPadHud(slot, text, accent) {
    var s = slot | 0;
    if (s < 0 || s > 2) return;
    var cleanText = String(text == null ? "" : text).slice(0, 40);
    var cleanAccent = typeof accent === "string" ? accent : null;
    var key = cleanText + "|" + (cleanAccent || "");
    var rec = hudCache[s] || (hudCache[s] = { key: "", timer: null, lastSent: 0, pending: null });
    if (rec.key === key && !rec.timer) return;
    rec.key = key;
    rec.pending = { type: "set_pad_hud", slot: s, text: cleanText, accent: cleanAccent };

    var now = Date.now();
    var wait = 120 - (now - rec.lastSent);
    if (wait <= 0) {
      rec.lastSent = now;
      toHost(rec.pending);
      rec.pending = null;
      if (rec.timer) { clearTimeout(rec.timer); rec.timer = null; }
    } else if (!rec.timer) {
      rec.timer = setTimeout(function () {
        rec.timer = null;
        if (!rec.pending) return;
        rec.lastSent = Date.now();
        toHost(rec.pending);
        rec.pending = null;
      }, wait);
    }
  }

  // ---------------------------------------------------------------------------
  // 4. WebAudio Procedural SFX & Synthwave BGM Sequencer
  // ---------------------------------------------------------------------------
  var audioCtx = null;
  var sfxVolume = 0.75;
  var bgmVolume = 0.45;
  var bgmTimerId = null;
  var bgmState = null;

  function ensureAudio() {
    try {
      if (!audioCtx) {
        var Ctor = global.AudioContext || global.webkitAudioContext;
        if (!Ctor) return null;
        audioCtx = new Ctor();
      }
      if (audioCtx.state === "suspended") audioCtx.resume();
      return audioCtx;
    } catch (e) {
      return null;
    }
  }

  function playTone(freq, dur, wave, gain, slideTo, isBgm) {
    var vol = isBgm ? bgmVolume : sfxVolume;
    if (vol <= 0 || !freq) return;
    var ac = ensureAudio();
    if (!ac) return;
    try {
      var now = ac.currentTime;
      var osc = ac.createOscillator();
      var g = ac.createGain();
      osc.type = wave || "triangle";
      osc.frequency.setValueAtTime(Math.max(30, freq), now);
      if (slideTo) osc.frequency.exponentialRampToValueAtTime(Math.max(30, slideTo), now + dur);
      g.gain.setValueAtTime(Math.max(0.0001, (gain || 0.08) * vol), now);
      g.gain.exponentialRampToValueAtTime(0.0001, now + dur);
      osc.connect(g);
      g.connect(ac.destination);
      osc.start(now);
      osc.stop(now + dur);
    } catch (e) {}
  }

  var sfxApi = {
    tone: function (freq, dur, wave, gain, slideTo) {
      playTone(freq, dur || 0.1, wave || "triangle", gain || 0.08, slideTo, false);
    },
    blip: function () { playTone(560, 0.055, "triangle", 0.07, 680, false); },
    coin: function () {
      playTone(880, 0.07, "triangle", 0.08, null, false);
      setTimeout(function () { playTone(1318, 0.12, "triangle", 0.08, null, false); }, 55);
    },
    laser: function () { playTone(780, 0.12, "sawtooth", 0.06, 220, false); },
    boom: function () { playTone(150, 0.32, "sawtooth", 0.12, 42, false); },
    hit: function () { playTone(260, 0.09, "square", 0.07, 110, false); },
    jump: function () { playTone(280, 0.13, "triangle", 0.08, 620, false); },
    powerup: function () {
      [523, 659, 784, 1046].forEach(function (f, idx) {
        setTimeout(function () { playTone(f, 0.09, "triangle", 0.07, null, false); }, idx * 55);
      });
    },
    countdown: function (n) {
      playTone(n === 0 ? 880 : 480, n === 0 ? 0.22 : 0.11, "triangle", 0.08, null, false);
    },
    win: function () {
      [523, 659, 784, 1046].forEach(function (f, idx) {
        setTimeout(function () { playTone(f, 0.16, "triangle", 0.09, null, false); }, idx * 95);
      });
    },
    lose: function () {
      [392, 349, 311, 261].forEach(function (f, idx) {
        setTimeout(function () { playTone(f, 0.16, "sawtooth", 0.07, null, false); }, idx * 110);
      });
    },
    uiMove: function () { playTone(420, 0.045, "triangle", 0.05, 520, false); },
    uiSelect: function () { playTone(560, 0.09, "triangle", 0.08, 840, false); },
    uiBack: function () { playTone(440, 0.09, "sine", 0.07, 260, false); },
  };

  function stopBgm() {
    if (bgmTimerId !== null) {
      clearInterval(bgmTimerId);
      bgmTimerId = null;
    }
    bgmState = null;
  }

  function scheduleBgmInterval() {
    if (bgmTimerId !== null) clearInterval(bgmTimerId);
    if (!bgmState) return;
    var stepMs = Math.max(75, Math.round(60000 / (bgmState.bpm || 124) / 2));
    bgmTimerId = setInterval(function () {
      if (!bgmState || bgmVolume <= 0) return;
      var notes = bgmState.notes;
      var bass = bgmState.bass;
      var step = bgmState.step++;
      var dur = (stepMs / 1000) * 0.85;
      if (bass && bass.length) {
        var bf = bass[step % bass.length];
        if (bf > 0) playTone(bf, dur, "sawtooth", 0.036, null, true);
      }
      if (notes && notes.length && (step % 2 === 1 || !bass)) {
        var nf = notes[step % notes.length];
        if (nf > 0) playTone(nf, dur * 0.7, bgmState.wave || "triangle", 0.024, null, true);
      }
    }, stepMs);
  }

  var audioApi = {
    unlock: ensureAudio,
    setSfxVolume: function (v) { sfxVolume = Math.max(0, Math.min(1, +v || 0)); },
    getSfxVolume: function () { return sfxVolume; },
    setBgmVolume: function (v) { bgmVolume = Math.max(0, Math.min(1, +v || 0)); },
    getBgmVolume: function () { return bgmVolume; },
    startArp: function (opts) {
      var o = opts || {};
      bgmState = {
        notes: Array.isArray(o.notes) && o.notes.length ? o.notes : [440, 523.25, 659.25, 523.25, 587.33, 659.25, 783.99, 659.25],
        bass: Array.isArray(o.bass) ? o.bass : [110, 110, 130.81, 110, 146.83, 146.83, 130.81, 98],
        bpm: o.bpm || 124,
        wave: o.wave || "triangle",
        step: 0,
      };
      scheduleBgmInterval();
    },
    setBgmBpm: function (bpm) {
      if (!bgmState || bgmState.bpm === bpm) return;
      bgmState.bpm = Math.max(60, Math.min(220, bpm | 0));
      scheduleBgmInterval();
    },
    stopBgm: stopBgm,
  };

  // ---------------------------------------------------------------------------
  // 5. Math, Particles/FX & 10-Foot UI Drawing Helpers
  // ---------------------------------------------------------------------------
  var mathApi = {
    clamp: function (v, lo, hi) { return v < lo ? lo : (v > hi ? hi : v); },
    lerp: function (a, b, t) { return a + (b - a) * t; },
    damp: function (a, b, lambda, dt) { return a + (b - a) * (1 - Math.exp(-lambda * dt)); },
    dist: function (x1, y1, x2, y2) { return Math.hypot(x2 - x1, y2 - y1); },
    angle: function (x1, y1, x2, y2) { return Math.atan2(y2 - y1, x2 - x1); },
    angleDiff: function (from, to) { return Math.atan2(Math.sin(to - from), Math.cos(to - from)); },
    rand: function (lo, hi) { return lo + Math.random() * (hi - lo); },
    randInt: function (lo, hi) { return Math.floor(lo + Math.random() * (hi - lo + 1)); },
    pick: function (arr) { return arr[Math.floor(Math.random() * arr.length)]; },
    chance: function (p) { return Math.random() < p; },
    circleHit: function (x1, y1, r1, x2, y2, r2) { return Math.hypot(x2 - x1, y2 - y1) <= r1 + r2; },
    rectHit: function (a, b) {
      return a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
    },
    circleRectHit: function (cx, cy, r, rect) {
      var nx = mathApi.clamp(cx, rect.x, rect.x + rect.w);
      var ny = mathApi.clamp(cy, rect.y, rect.y + rect.h);
      return Math.hypot(cx - nx, cy - ny) <= r;
    },
  };

  function createFxPool() {
    var sparks = [];
    var rings = [];
    var popups = [];
    return {
      burst: function (x, y, color, count, speed) {
        var n = count || 12;
        var spd = speed || 220;
        for (var i = 0; i < n; i++) {
          var a = Math.random() * Math.PI * 2;
          var s = spd * (0.35 + Math.random() * 0.75);
          sparks.push({ x: x, y: y, vx: Math.cos(a) * s, vy: Math.sin(a) * s, r: 2 + Math.random() * 2.5, color: color || "#ffffff", life: 0.42, max: 0.42 });
        }
      },
      ring: function (x, y, maxR, color, dur) {
        var d = dur || 0.38;
        rings.push({ x: x, y: y, r: 6, maxR: maxR || 64, color: color || "#ffffff", life: d, max: d });
      },
      popup: function (x, y, text, color, dur) {
        var d = dur || 0.9;
        popups.push({ x: x, y: y, text: String(text), color: color || "#ffffff", life: d, max: d });
      },
      update: function (dt) {
        for (var i = sparks.length - 1; i >= 0; i--) {
          var p = sparks[i];
          p.x += p.vx * dt; p.y += p.vy * dt; p.vx *= 0.95; p.vy *= 0.95; p.life -= dt;
          if (p.life <= 0) sparks.splice(i, 1);
        }
        for (var j = rings.length - 1; j >= 0; j--) {
          var rg = rings[j];
          rg.life -= dt; rg.r = rg.maxR * (1 - rg.life / rg.max);
          if (rg.life <= 0) rings.splice(j, 1);
        }
        for (var k = popups.length - 1; k >= 0; k--) {
          var pp = popups[k];
          pp.y -= 30 * dt; pp.life -= dt;
          if (pp.life <= 0) popups.splice(k, 1);
        }
      },
      draw: function (ctx) {
        ctx.save();
        for (var j = 0; j < rings.length; j++) {
          var rg = rings[j];
          ctx.globalAlpha = Math.max(0, rg.life / rg.max) * 0.75;
          ctx.strokeStyle = rg.color;
          ctx.lineWidth = 3;
          ctx.beginPath(); ctx.arc(rg.x, rg.y, rg.r, 0, Math.PI * 2); ctx.stroke();
        }
        for (var i = 0; i < sparks.length; i++) {
          var p = sparks[i];
          ctx.globalAlpha = Math.max(0, p.life / p.max);
          ctx.fillStyle = p.color;
          ctx.beginPath(); ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2); ctx.fill();
        }
        ctx.textAlign = "center";
        ctx.font = "800 18px Inter, 'Noto Sans Thai', system-ui, sans-serif";
        for (var k = 0; k < popups.length; k++) {
          var pp = popups[k];
          ctx.globalAlpha = Math.max(0, pp.life / pp.max);
          ctx.fillStyle = pp.color;
          ctx.fillText(pp.text, pp.x, pp.y);
        }
        ctx.restore();
      },
      clear: function () { sparks.length = 0; rings.length = 0; popups.length = 0; },
    };
  }

  var drawApi = {
    panel: function (ctx, x, y, w, h, opts) {
      var o = opts || {};
      ctx.save();
      ctx.fillStyle = o.bg || (o.focused ? "rgba(30, 38, 60, 0.94)" : "rgba(15, 19, 30, 0.88)");
      ctx.strokeStyle = o.border || (o.focused ? (o.accent || "#4f9dff") : "rgba(255,255,255,0.12)");
      ctx.lineWidth = o.focused ? 2.2 : 1;
      if (o.focused) { ctx.shadowBlur = 16; ctx.shadowColor = o.accent || "#4f9dff"; }
      ctx.beginPath();
      ctx.roundRect(x, y, w, h, o.radius != null ? o.radius : 14);
      ctx.fill();
      ctx.stroke();
      ctx.restore();
    },
    pill: function (ctx, x, y, text, color, bg) {
      ctx.save();
      ctx.font = "700 14px Inter, 'Noto Sans Thai', system-ui, sans-serif";
      var tw = ctx.measureText(text).width + 24;
      ctx.fillStyle = bg || "rgba(255,255,255,0.08)";
      ctx.beginPath(); ctx.roundRect(x, y, tw, 28, 999); ctx.fill();
      ctx.fillStyle = color || "#f4f4f6";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(text, x + tw / 2, y + 14);
      ctx.restore();
    },
    bar: function (ctx, x, y, w, h, pct, color, track) {
      ctx.save();
      ctx.fillStyle = track || "rgba(255,255,255,0.12)";
      ctx.beginPath(); ctx.roundRect(x, y, w, h, h / 2); ctx.fill();
      var fillW = Math.max(0, Math.min(1, pct)) * w;
      if (fillW > 0) {
        ctx.fillStyle = color || "#4f9dff";
        ctx.beginPath(); ctx.roundRect(x, y, fillW, h, h / 2); ctx.fill();
      }
      ctx.restore();
    },
    glowCircle: function (ctx, x, y, r, color, blur) {
      ctx.save();
      ctx.shadowBlur = blur != null ? blur : 16;
      ctx.shadowColor = color;
      ctx.fillStyle = color;
      ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); ctx.fill();
      ctx.restore();
    },
    text: function (ctx, str, x, y, opts) {
      var o = opts || {};
      ctx.save();
      ctx.font = o.font || "600 18px Inter, 'Noto Sans Thai', system-ui, sans-serif";
      ctx.fillStyle = o.color || "#f4f4f6";
      ctx.textAlign = o.align || "left";
      ctx.textBaseline = o.baseline || "alphabetic";
      ctx.fillText(String(str), x, y);
      ctx.restore();
    },
  };

  // ---------------------------------------------------------------------------
  // 6. Stage & Game Loop Runner (`createStage`, `createGame`)
  // ---------------------------------------------------------------------------
  function createStage(opts) {
    var o = opts || {};
    var W = o.width || 1280;
    var H = o.height || 720;
    var canvas = typeof o.canvas === "string"
      ? global.document.querySelector(o.canvas)
      : (o.canvas || global.document.querySelector("canvas"));
    if (!canvas) {
      canvas = global.document.createElement("canvas");
      canvas.style.cssText = "width:100vw;height:100vh;display:block;";
      global.document.body.appendChild(canvas);
    }
    var ctx = canvas.getContext("2d");
    var scale = 1, offX = 0, offY = 0;
    var shakeT = 0, shakeMag = 0;
    var flashT = 0, flashMax = 0, flashCol = "#ffffff";
    var hitStopT = 0;
    var pointer = { x: W / 2, y: H / 2, down: false, clicked: false };

    function resize() {
      var dpr = Math.min(global.devicePixelRatio || 1, 2);
      canvas.width = Math.max(1, Math.round(global.innerWidth * dpr));
      canvas.height = Math.max(1, Math.round(global.innerHeight * dpr));
      scale = Math.min(canvas.width / W, canvas.height / H);
      offX = (canvas.width - W * scale) / 2;
      offY = (canvas.height - H * scale) / 2;
    }
    global.addEventListener("resize", resize);
    resize();

    function mapPointer(ev) {
      var rect = canvas.getBoundingClientRect();
      var dprX = canvas.width / Math.max(1, rect.width);
      var dprY = canvas.height / Math.max(1, rect.height);
      pointer.x = ((ev.clientX - rect.left) * dprX - offX) / scale;
      pointer.y = ((ev.clientY - rect.top) * dprY - offY) / scale;
    }
    canvas.addEventListener("pointermove", mapPointer);
    canvas.addEventListener("pointerdown", function (ev) { mapPointer(ev); pointer.down = true; pointer.clicked = true; ensureAudio(); });
    canvas.addEventListener("pointerup", function (ev) { mapPointer(ev); pointer.down = false; });

    return {
      canvas: canvas,
      ctx: ctx,
      width: W,
      height: H,
      pointer: pointer,
      shake: function (mag, dur) { shakeMag = Math.max(shakeMag, mag || 6); shakeT = Math.max(shakeT, dur || 0.2); },
      flash: function (color, dur) { flashCol = color || "#ffffff"; flashMax = dur || 0.16; flashT = flashMax; },
      hitStop: function (ms) { hitStopT = Math.max(hitStopT, (ms || 50) / 1000); },
      stepTimers: function (dt) {
        if (shakeT > 0) shakeT = Math.max(0, shakeT - dt);
        if (flashT > 0) flashT = Math.max(0, flashT - dt);
        if (hitStopT > 0) { hitStopT = Math.max(0, hitStopT - dt); return true; }
        return false;
      },
      begin: function (bg) {
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.fillStyle = bg || "#060810";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        var sx = shakeT > 0 ? (Math.random() * 2 - 1) * shakeMag : 0;
        var sy = shakeT > 0 ? (Math.random() * 2 - 1) * shakeMag : 0;
        ctx.setTransform(scale, 0, 0, scale, offX + sx * scale, offY + sy * scale);
        ctx.beginPath();
        ctx.rect(0, 0, W, H);
        ctx.clip();
      },
      end: function () {
        if (flashT > 0 && flashMax > 0) {
          ctx.save();
          ctx.globalAlpha = (flashT / flashMax) * 0.45;
          ctx.fillStyle = flashCol;
          ctx.fillRect(0, 0, W, H);
          ctx.restore();
        }
        pointer.clicked = false;
      },
    };
  }

  // Standalone Dev Inspector (F2 when !DSSI.hosted)
  var inspectorEl = null;
  var inspectorFps = 60;
  function toggleInspector() {
    if (host) return;
    if (inspectorEl) {
      inspectorEl.remove();
      inspectorEl = null;
      return;
    }
    var box = global.document.createElement("div");
    box.style.cssText = "position:fixed;top:12px;left:12px;z-index:9999;background:rgba(12,14,22,0.92);border:1px solid rgba(255,255,255,0.18);border-radius:12px;padding:12px 14px;color:#f4f4f6;font:12px/1.5 ui-monospace,monospace;min-width:220px;";
    function renderBox() {
      box.textContent = "";
      var h = global.document.createElement("div");
      h.style.cssText = "font-weight:700;margin-bottom:6px;color:#4f9dff;";
      h.textContent = "DSSI Dev Inspector (F2)  •  " + inspectorFps + " FPS";
      box.appendChild(h);
      [1, 2].forEach(function (slot) {
        var row = global.document.createElement("div");
        row.style.cssText = "display:flex;justify-content:space-between;align-items:center;margin-top:6px;";
        var conn = !!(players[slot] && players[slot].connected);
        var lbl = global.document.createElement("span");
        lbl.textContent = "Slot P" + slot + ": " + (conn ? "ONLINE" : "OFFLINE");
        var btn = global.document.createElement("button");
        btn.style.cssText = "background:#1e2638;color:#fff;border:1px solid rgba(255,255,255,0.2);border-radius:6px;padding:2px 8px;cursor:pointer;font:inherit;";
        btn.textContent = conn ? "Disconnect" : "Join";
        btn.onclick = function () {
          var next = DSSI.players().map(function (p) {
            return p.slot === slot ? { slot: slot, connected: !conn } : p;
          });
          setPlayers(next);
          renderBox();
        };
        row.appendChild(lbl);
        row.appendChild(btn);
        box.appendChild(row);
      });
    }
    renderBox();
    global.document.body.appendChild(box);
    inspectorEl = box;
  }

  function createGame(opts) {
    var o = opts || {};
    var stage = createStage({ canvas: o.canvas, width: o.width, height: o.height });
    var fx = createFxPool();
    var usePauseMenu = o.pauseMenu !== false;
    var paused = false;
    var pauseIdx = 0;
    var pauseItems = ["เล่นต่อ", "เสียงเอฟเฟกต์", "เสียงดนตรี", "สั่นจอยมือถือ", "เชิญจอย QR", "ออกจากเกม"];
    var vibEnabled = true;

    var gCtx = {
      stage: stage,
      ctx: stage.ctx,
      width: stage.width,
      height: stage.height,
      fx: fx,
      time: 0,
      isPaused: function () { return paused; },
      setPaused: function (v) {
        paused = !!v;
        if (o.onPause) o.onPause(paused);
      },
    };

    if (usePauseMenu) {
      DSSI.onMenu(function (m) {
        if (!paused) {
          if (m.action === "start") {
            paused = true;
            pauseIdx = 0;
            sfxApi.uiBack();
            if (o.onPause) o.onPause(true);
          }
          return;
        }
        if (m.action === "up") { pauseIdx = (pauseIdx + pauseItems.length - 1) % pauseItems.length; sfxApi.uiMove(); }
        else if (m.action === "down") { pauseIdx = (pauseIdx + 1) % pauseItems.length; sfxApi.uiMove(); }
        else if (m.action === "cancel" || m.action === "start") {
          paused = false;
          DSSI.showJoin(false);
          sfxApi.uiBack();
          if (o.onPause) o.onPause(false);
        } else if (m.action === "left" || m.action === "right" || m.action === "confirm") {
          var dir = m.action === "left" ? -0.25 : 0.25;
          if (pauseIdx === 0 && m.action === "confirm") {
            paused = false; sfxApi.uiSelect(); if (o.onPause) o.onPause(false);
          } else if (pauseIdx === 1) {
            audioApi.setSfxVolume(Math.round((audioApi.getSfxVolume() + dir) * 4) / 4);
            sfxApi.blip();
          } else if (pauseIdx === 2) {
            audioApi.setBgmVolume(Math.round((audioApi.getBgmVolume() + dir) * 4) / 4);
            sfxApi.blip();
          } else if (pauseIdx === 3) {
            vibEnabled = !vibEnabled;
            sfxApi.uiSelect();
            if (vibEnabled) DSSI.haptic.tap(1);
          } else if (pauseIdx === 4 && m.action === "confirm") {
            DSSI.showJoin(true); sfxApi.uiSelect();
          } else if (pauseIdx === 5 && m.action === "confirm") {
            DSSI.exit();
          }
        }
      });
    }

    if (o.onJoin) DSSI.on("playerJoin", o.onJoin);
    if (o.onLeave) DSSI.on("playerLeave", o.onLeave);
    if (o.init) o.init(gCtx);
    DSSI.ready();

    var last = global.performance.now();
    var fpsAccum = 0, fpsCount = 0;

    function drawBuiltInPause(ctx) {
      ctx.save();
      ctx.fillStyle = "rgba(6, 8, 16, 0.82)";
      ctx.fillRect(0, 0, stage.width, stage.height);
      drawApi.text(ctx, "หยุดชั่วคราว", stage.width / 2, 148, {
        align: "center", font: "800 42px Inter, 'Noto Sans Thai', system-ui, sans-serif",
      });
      var vals = [
        "",
        Math.round(audioApi.getSfxVolume() * 100) + "%",
        Math.round(audioApi.getBgmVolume() * 100) + "%",
        vibEnabled ? "เปิด" : "ปิด",
        "",
        "",
      ];
      var bw = 440, bh = 52, gap = 12, sy = 190;
      for (var i = 0; i < pauseItems.length; i++) {
        var y = sy + i * (bh + gap);
        var focused = pauseIdx === i;
        drawApi.panel(ctx, stage.width / 2 - bw / 2, y, bw, bh, { focused: focused, accent: i === 0 ? "#32d74b" : "#4f9dff" });
        if (vals[i]) {
          drawApi.text(ctx, pauseItems[i], stage.width / 2 - bw / 2 + 24, y + 33, { font: "600 18px Inter, 'Noto Sans Thai', system-ui, sans-serif" });
          drawApi.text(ctx, "◀ " + vals[i] + " ▶", stage.width / 2 + bw / 2 - 24, y + 33, { align: "right", color: "#a8dcff", font: "800 18px Inter, 'Noto Sans Thai', system-ui, sans-serif" });
        } else {
          drawApi.text(ctx, pauseItems[i], stage.width / 2, y + 33, { align: "center", font: (focused ? "800" : "600") + " 20px Inter, 'Noto Sans Thai', system-ui, sans-serif" });
        }
      }
      ctx.restore();
    }

    function frame(now) {
      var rawDt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
      last = now;
      fpsAccum += rawDt; fpsCount++;
      if (fpsAccum >= 0.5) {
        inspectorFps = Math.round(fpsCount / fpsAccum);
        fpsAccum = 0; fpsCount = 0;
      }

      stepInput(rawDt);
      var frozen = stage.stepTimers(rawDt);
      if (!paused && !frozen) {
        gCtx.time += rawDt;
        fx.update(rawDt);
        if (o.update) o.update(rawDt, gCtx);
      }

      stage.begin(o.bg || "#060810");
      if (o.draw) o.draw(gCtx);
      fx.draw(stage.ctx);
      if (paused && usePauseMenu) drawBuiltInPause(stage.ctx);
      stage.end();

      global.requestAnimationFrame(frame);
    }

    global.requestAnimationFrame(frame);
    return gCtx;
  }

  // ---------------------------------------------------------------------------
  // 7. Public DSSI Surface (100% compatible with v1 + full Engine utilities)
  // ---------------------------------------------------------------------------
  var DSSI = {
    version: SDK_VERSION,
    hosted: !!host,
    game: null,

    on: function (name, fn) {
      (listeners[name] = listeners[name] || []).push(fn);
      return function () { DSSI.off(name, fn); };
    },
    off: function (name, fn) {
      var list = listeners[name] || [];
      var i = list.indexOf(fn);
      if (i >= 0) list.splice(i, 1);
    },
    onMenu: function (fn) {
      menuListeners.push(fn);
      return function () {
        var i = menuListeners.indexOf(fn);
        if (i >= 0) menuListeners.splice(i, 1);
      };
    },

    players: function () {
      return Object.keys(players).map(function (k) { return players[k]; });
    },
    connectedCount: function () {
      return DSSI.players().filter(function (p) { return p.connected; }).length;
    },

    stepInput: stepInput,
    isDown: rawIsDown,
    pressed: function (slot, button) {
      var curr = frameHeld[slot] ? !!frameHeld[slot][button] : rawIsDown(slot, button);
      var prev = prevHeld[slot] ? !!prevHeld[slot][button] : false;
      return curr && !prev;
    },
    released: function (slot, button) {
      var curr = frameHeld[slot] ? !!frameHeld[slot][button] : rawIsDown(slot, button);
      var prev = prevHeld[slot] ? !!prevHeld[slot][button] : false;
      return !curr && prev;
    },
    anyPressed: function (button) {
      return DSSI.pressed(1, button) || DSSI.pressed(2, button);
    },
    axis: effectiveAxis,
    vec: readVec,

    ready: function () {
      if (readySent) return;
      readySent = true;
      toHost({ type: "ready" });
    },
    vibrate: function (slot, msOrPattern) {
      if (Array.isArray(msOrPattern)) {
        var pat = msOrPattern.slice(0, 8).map(function (n) { return Math.max(1, Math.min(600, n | 0 || 40)); });
        if (pat.length) toHost({ type: "vibrate", slot: slot | 0, pattern: pat });
        return;
      }
      toHost({ type: "vibrate", slot: slot | 0, ms: Math.max(1, Math.min(600, msOrPattern | 0 || 60)) });
    },
    haptic: {
      tap: function (slot) { DSSI.vibrate(slot, 18); },
      heavy: function (slot) { DSSI.vibrate(slot, 90); },
      explosion: function (slot) { DSSI.vibrate(slot, [65, 35, 130]); },
      powerup: function (slot) { DSSI.vibrate(slot, [25, 30, 45]); },
      error: function (slot) { DSSI.vibrate(slot, [40, 35, 40, 35, 70]); },
    },
    setController: function (spec, slot) {
      if (!spec || typeof spec !== "object") return;
      toHost({ type: "set_controller", slot: slot == null ? 0 : (slot | 0), controller: spec });
    },
    setPadHud: setPadHud,
    showJoin: function (visible) {
      toHost({ type: "show_join", visible: visible !== false });
    },
    exit: function () {
      flushStorage();
      stopBgm();
      toHost({ type: "exit" });
    },

    storage: storageApi,
    sfx: sfxApi,
    audio: audioApi,
    math: mathApi,
    fx: Object.assign(createFxPool(), { create: createFxPool }),
    draw: drawApi,
    createStage: createStage,
    createGame: createGame,
  };

  if (!host) {
    hydrateStorage(null);
    setTimeout(function () {
      setPlayers([{ slot: 1, connected: true }, { slot: 2, connected: true }]);
    }, 0);
  } else {
    toHost({ type: "hello", sdk: SDK_VERSION });
  }

  global.DSSI = DSSI;
})(typeof window !== "undefined" ? window : this);
