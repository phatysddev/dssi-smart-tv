(() => {
  "use strict";

  // Strict origin & top-level frame guard: never execute outside https://*.netflix.com
  if (window !== window.top) return;
  if (window.location.protocol !== "https:") return;
  if (!/(^|\.)netflix\.com$/i.test(window.location.hostname)) return;
  if (window.__DSSI_NETFLIX_SPATIAL_NAV__) return;
  window.__DSSI_NETFLIX_SPATIAL_NAV__ = true;

  const FOCUSABLE_SELECTOR = [
    "a[href]",
    "button:not([disabled])",
    "[role='button']:not([aria-disabled='true'])",
    "[role='link']:not([aria-disabled='true'])",
    "[tabindex='0']",
    ".profile-link",
    ".title-card-container a",
    ".slider-item a",
    "[data-uia]:is(a, button, [role='button'], [tabindex])",
    "input:not([type='hidden']):not([disabled])",
    "textarea:not([disabled])",
    "select:not([disabled])",
  ].join(", ");

  const MODAL_SELECTOR = [
    ".previewModal--wrapper",
    "[data-uia='preview-modal-container']",
    "[role='dialog']",
    "[aria-modal='true']",
    ".modal-container",
  ].join(", ");

  const MODAL_PLAY_SELECTORS = [
    "[data-uia='play-button']",
    "button[data-uia*='play']",
    "a[data-uia*='play']",
    ".previewModal--player-titleTreatment-left button",
    ".previewModal--player-titleTreatment-left a",
    "button[aria-label*='Play' i]",
    "button[aria-label*='เล่น']",
    "[role='button'][aria-label*='Play' i]",
  ];

  const MODAL_CLOSE_SELECTORS = [
    "[data-uia='previewModal-closebtn']",
    ".previewModal-close",
    "button[aria-label*='close' i]",
    "button[aria-label*='ปิด']",
  ];

  const WATCH_TRANSIENT_ACTION_SELECTORS = [
    "[data-uia*='skip']",
    "[data-uia*='next-episode']",
    "button[aria-label*='Skip' i]",
    "button[aria-label*='ข้าม']",
    "button[aria-label*='Next Episode' i]",
    "button[aria-label*='ตอนถัดไป']",
  ];

  const WATCH_BACK_SELECTORS = [
    "[data-uia='control-nav-back']",
    "[data-uia*='back-to-browse']",
    "button[aria-label*='Back to Browse' i]",
    "a[aria-label*='Back to Browse' i]",
    "button[aria-label*='กลับ']",
  ];

  const WATCH_POPUP_SELECTORS = [
    "[data-uia*='audio-subtitle']",
    "[data-uia*='episodes-list']",
    "[role='dialog']",
    "[role='menu']",
  ];

  let ringEl = null;
  let currentEl = null;
  let savedInlineStyle = null;
  let ringVisible = false;
  let activeModalRef = null;
  let preModalFocusEl = null;
  let lastMouseX = -1;
  let lastMouseY = -1;
  let lastPathname = window.location.pathname;
  let trackEndAt = 0;
  let trackRaf = 0;
  let carouselTimer = 0;
  let mutationRaf = 0;

  function isWatchPage() {
    return window.location.pathname.startsWith("/watch");
  }

  function isTextInput(el) {
    if (!el || el.nodeType !== 1) return false;
    if (el.isContentEditable) return true;
    const tag = el.tagName;
    if (tag === "TEXTAREA" || tag === "SELECT") return true;
    if (tag === "INPUT") {
      const type = (el.getAttribute("type") || "text").toLowerCase();
      return !["button", "submit", "reset", "checkbox", "radio", "range", "file"].includes(type);
    }
    return false;
  }

  function isSingleLineInput(el) {
    return Boolean(el && el.tagName === "INPUT" && isTextInput(el));
  }

  function ensureRing() {
    if (ringEl && ringEl.isConnected) return ringEl;
    const host = document.body || document.documentElement;
    if (!host) return null;

    const el = document.createElement("div");
    el.id = "dssi-tv-focus-ring";
    el.setAttribute("aria-hidden", "true");
    el.style.position = "fixed";
    el.style.left = "0px";
    el.style.top = "0px";
    el.style.width = "0px";
    el.style.height = "0px";
    el.style.pointerEvents = "none";
    el.style.zIndex = "2147483647";
    el.style.boxSizing = "border-box";
    el.style.border = "2.5px solid rgba(255, 255, 255, 0.96)";
    el.style.borderRadius = "10px";
    el.style.boxShadow =
      "0 0 0 1px rgba(0, 0, 0, 0.45), 0 0 22px rgba(255, 255, 255, 0.3), 0 12px 32px rgba(0, 0, 0, 0.5)";
    el.style.opacity = "0";
    el.style.willChange = "left, top, width, height, opacity";
    el.style.transition =
      "left 140ms cubic-bezier(0.2, 0.9, 0.2, 1), top 140ms cubic-bezier(0.2, 0.9, 0.2, 1), " +
      "width 140ms cubic-bezier(0.2, 0.9, 0.2, 1), height 140ms cubic-bezier(0.2, 0.9, 0.2, 1), " +
      "border-radius 140ms ease, opacity 150ms ease";

    host.appendChild(el);
    ringEl = el;
    return ringEl;
  }

  function restoreElevation() {
    if (!currentEl || !savedInlineStyle) {
      savedInlineStyle = null;
      return;
    }
    try {
      currentEl.style.transform = savedInlineStyle.transform;
      currentEl.style.transition = savedInlineStyle.transition;
      currentEl.style.zIndex = savedInlineStyle.zIndex;
    } catch {
      // Ignore detached DOM errors
    }
    savedInlineStyle = null;
  }

  function shouldElevateElement(el, rect) {
    if (!el || isTextInput(el)) return false;
    if (rect.width > window.innerWidth * 0.72 || rect.height > window.innerHeight * 0.65) {
      return false;
    }
    if (rect.width < 32 || rect.height < 24) return false;
    return true;
  }

  function applyElevation(el) {
    restoreElevation();
    if (!el || !el.isConnected) return;
    const rect = el.getBoundingClientRect();
    if (!shouldElevateElement(el, rect)) return;

    try {
      savedInlineStyle = {
        transform: el.style.transform,
        transition: el.style.transition,
        zIndex: el.style.zIndex,
      };
      const baseTransform = savedInlineStyle.transform ? `${savedInlineStyle.transform} ` : "";
      el.style.transition = savedInlineStyle.transition
        ? `${savedInlineStyle.transition}, transform 150ms cubic-bezier(0.2, 0.9, 0.2, 1)`
        : "transform 150ms cubic-bezier(0.2, 0.9, 0.2, 1)";
      el.style.transform = `${baseTransform}scale(1.035)`;
      if (!savedInlineStyle.zIndex) {
        el.style.zIndex = "5";
      }
    } catch {
      savedInlineStyle = null;
    }
  }

  function setRingVisible(visible) {
    ringVisible = visible;
    const ring = ensureRing();
    if (!ring) return;
    if (!visible) {
      ring.style.opacity = "0";
      restoreElevation();
    } else if (currentEl && currentEl.isConnected) {
      updateRingPosition();
      ring.style.opacity = "1";
    }
  }

  function computeTargetRadius(el, rect) {
    try {
      const style = window.getComputedStyle(el);
      const raw = parseFloat(style.borderTopLeftRadius || "0");
      if (!Number.isNaN(raw) && raw > 0) {
        const halfMin = Math.min(rect.width, rect.height) / 2;
        if (raw >= halfMin * 0.85) {
          return "999px";
        }
        return `${Math.min(20, Math.max(6, Math.round(raw + 3)))}px`;
      }
    } catch {
      // Fallback radius below
    }
    return "10px";
  }

  function updateRingPosition() {
    if (!ringVisible || isWatchPage()) {
      if (ringEl) ringEl.style.opacity = "0";
      return;
    }
    if (!currentEl || !currentEl.isConnected) {
      if (ringEl) ringEl.style.opacity = "0";
      return;
    }
    const ring = ensureRing();
    if (!ring) return;

    const rect = currentEl.getBoundingClientRect();
    if (rect.width < 4 || rect.height < 4) {
      ring.style.opacity = "0";
      return;
    }

    const pad = 3;
    ring.style.left = `${Math.round(rect.left - pad)}px`;
    ring.style.top = `${Math.round(rect.top - pad)}px`;
    ring.style.width = `${Math.round(rect.width + pad * 2)}px`;
    ring.style.height = `${Math.round(rect.height + pad * 2)}px`;
    ring.style.borderRadius = computeTargetRadius(currentEl, rect);
    ring.style.opacity = "1";
  }

  function trackRingFor(durationMs) {
    trackEndAt = Math.max(trackEndAt, performance.now() + durationMs);
    if (trackRaf) return;
    const step = () => {
      updateRingPosition();
      if (performance.now() < trackEndAt && ringVisible && currentEl && currentEl.isConnected) {
        trackRaf = window.requestAnimationFrame(step);
      } else {
        trackRaf = 0;
      }
    };
    trackRaf = window.requestAnimationFrame(step);
  }

  function isElementVisible(el, allowOffscreenVertical) {
    if (!el || !el.isConnected) return false;
    if (el.id === "dssi-tv-focus-ring") return false;
    if (el.getAttribute("aria-hidden") === "true") return false;
    if (el.closest("[aria-hidden='true'], [hidden]")) return false;

    const rect = el.getBoundingClientRect();
    if (rect.width < 16 || rect.height < 16) return false;

    const vw = window.innerWidth || 1920;
    const vh = window.innerHeight || 1080;

    // Exclude horizontally off-screen carousel clones so Left/Right triggers carousel paging
    if (rect.right < 10 || rect.left > vw - 10) return false;
    if (!allowOffscreenVertical && (rect.bottom < 0 || rect.top > vh)) return false;
    if (allowOffscreenVertical && (rect.bottom < -vh * 1.4 || rect.top > vh * 2.2)) return false;

    let style;
    try {
      style = window.getComputedStyle(el);
    } catch {
      return false;
    }
    if (style.display === "none" || style.visibility === "hidden") return false;
    if (parseFloat(style.opacity || "1") < 0.05) return false;
    if (style.pointerEvents === "none") return false;
    return true;
  }

  function isCarouselHandle(el) {
    if (!el || !el.classList) return false;
    return (
      el.classList.contains("handle") ||
      el.classList.contains("handleNext") ||
      el.classList.contains("handlePrev")
    );
  }

  function getActiveModal() {
    const modals = Array.from(document.querySelectorAll(MODAL_SELECTOR));
    for (let i = modals.length - 1; i >= 0; i -= 1) {
      const m = modals[i];
      if (!m || !m.isConnected) continue;
      const rect = m.getBoundingClientRect();
      if (rect.width < 120 || rect.height < 120) continue;
      try {
        const st = window.getComputedStyle(m);
        if (st.display === "none" || st.visibility === "hidden" || parseFloat(st.opacity || "1") < 0.05) {
          continue;
        }
      } catch {
        continue;
      }
      return m;
    }
    return null;
  }

  function semanticPriority(el) {
    const tag = el.tagName;
    if (tag === "BUTTON") return 5;
    if (tag === "A" && el.hasAttribute("href")) return 4;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return 4;
    if (el.classList && el.classList.contains("profile-link")) return 4;
    if (el.getAttribute("role") === "button") return 3;
    return 1;
  }

  function collectCandidates(root, allowOffscreenVertical) {
    const scope = root || document;
    let raw;
    try {
      raw = Array.from(scope.querySelectorAll(FOCUSABLE_SELECTOR));
    } catch {
      raw = Array.from(
        scope.querySelectorAll("a[href], button:not([disabled]), [role='button'], [tabindex='0'], .profile-link, input, textarea")
      );
    }

    const visible = [];
    for (const el of raw) {
      if (isCarouselHandle(el)) continue;
      if (!isElementVisible(el, allowOffscreenVertical)) continue;
      const rect = el.getBoundingClientRect();
      visible.push({ el, rect, prio: semanticPriority(el) });
    }

    // Deduplicate nested/nearly-identical hitboxes (e.g. wrapper [tabindex=0] around <a>)
    const deduped = [];
    for (const item of visible) {
      const cx = item.rect.left + item.rect.width / 2;
      const cy = item.rect.top + item.rect.height / 2;
      let duplicateIdx = -1;

      for (let i = 0; i < deduped.length; i += 1) {
        const other = deduped[i];
        const ox = other.rect.left + other.rect.width / 2;
        const oy = other.rect.top + other.rect.height / 2;
        const closeCenter = Math.hypot(cx - ox, cy - oy) < 16;
        const sameBox =
          Math.abs(item.rect.width - other.rect.width) < 24 &&
          Math.abs(item.rect.height - other.rect.height) < 24;
        const nested = item.el.contains(other.el) || other.el.contains(item.el);

        if (closeCenter && (sameBox || nested)) {
          duplicateIdx = i;
          break;
        }
      }

      if (duplicateIdx === -1) {
        deduped.push(item);
      } else if (item.prio > deduped[duplicateIdx].prio) {
        deduped[duplicateIdx] = item;
      }
    }

    return deduped;
  }

  function focusElement(el, options = {}) {
    if (!el || !el.isConnected) return false;
    const { scroll = true, showRing = true } = options;

    if (currentEl !== el) {
      restoreElevation();
      currentEl = el;
    }

    if (scroll) {
      try {
        el.scrollIntoView({ behavior: "smooth", block: "center", inline: "nearest" });
      } catch {
        try {
          el.scrollIntoView(false);
        } catch {
          // Ignore
        }
      }
    }

    // Keep native focus synchronized except when it would open virtual keyboards unexpectedly
    if (!isTextInput(el)) {
      try {
        el.focus({ preventScroll: true });
      } catch {
        // Ignore
      }
    }

    if (showRing && !isWatchPage()) {
      ringVisible = true;
      applyElevation(el);
      updateRingPosition();
      trackRingFor(460);
    }
    return true;
  }

  function findFirstVisibleBySelectors(root, selectors) {
    const scope = root || document;
    for (const sel of selectors) {
      let matches;
      try {
        matches = scope.querySelectorAll(sel);
      } catch {
        continue;
      }
      for (const el of matches) {
        if (isElementVisible(el, false)) {
          return el;
        }
      }
    }
    return null;
  }

  function pickInitialElement(modal) {
    if (modal) {
      const playBtn = findFirstVisibleBySelectors(modal, MODAL_PLAY_SELECTORS);
      if (playBtn) return playBtn;
      const modalCandidates = collectCandidates(modal, false);
      return modalCandidates.length > 0 ? modalCandidates[0].el : null;
    }

    // Profile selection gate
    const profileLink = findFirstVisibleBySelectors(document, [
      ".choose-profile .profile-link",
      ".list-profiles .profile-link",
      ".profile-gate-container .profile-link",
      ".profile-link",
    ]);
    if (profileLink) return profileLink;

    // Hero play button or first visible movie poster
    const heroOrFirstCard = findFirstVisibleBySelectors(document, [
      "[data-uia='play-button']",
      ".billboard-links button",
      ".billboard-links a",
      ".title-card-container a",
      ".slider-item a",
    ]);
    if (heroOrFirstCard) return heroOrFirstCard;

    const candidates = collectCandidates(document, false);
    if (candidates.length === 0) return null;

    // Prefer top-leftmost visible interactive control
    candidates.sort((a, b) => {
      const rowDiff = Math.floor(a.rect.top / 48) - Math.floor(b.rect.top / 48);
      if (rowDiff !== 0) return rowDiff;
      return a.rect.left - b.rect.left;
    });
    return candidates[0].el;
  }

  function tryAdvanceCarousel(el, direction) {
    const row = el.closest(".slider, .rowContainer, .lolomoRow");
    if (!row) return false;

    const handleSelectors =
      direction === "right"
        ? [".handleNext", "span.handle.handleNext", "[aria-label*='See more' i]", "[aria-label*='เพิ่มเติม']"]
        : [".handlePrev", "span.handle.handlePrev", "[aria-label*='See previous' i]", "[aria-label*='ก่อนหน้า']"];

    let handle = null;
    for (const sel of handleSelectors) {
      const found = row.querySelector(sel);
      if (!found) continue;
      const rect = found.getBoundingClientRect();
      try {
        const st = window.getComputedStyle(found);
        if (st.display === "none" || st.visibility === "hidden") continue;
      } catch {
        continue;
      }
      if (rect.width >= 4 && rect.height >= 4) {
        handle = found;
        break;
      }
    }

    if (!handle) return false;

    try {
      handle.click();
    } catch {
      return false;
    }

    window.clearTimeout(carouselTimer);
    carouselTimer = window.setTimeout(() => {
      if (!row.isConnected || isWatchPage()) return;
      const rowCandidates = collectCandidates(row, false);
      if (rowCandidates.length === 0) return;

      rowCandidates.sort((a, b) => a.rect.left - b.rect.left);
      const nextCard =
        direction === "right"
          ? rowCandidates[Math.min(1, rowCandidates.length - 1)].el
          : rowCandidates[Math.max(0, rowCandidates.length - 2)].el;
      focusElement(nextCard, { scroll: false, showRing: true });
    }, 380);

    return true;
  }

  function findNextCandidate(fromEl, direction, modal) {
    const fromRect = fromEl.getBoundingClientRect();
    const cx = fromRect.left + fromRect.width / 2;
    const cy = fromRect.top + fromRect.height / 2;

    const allowOffscreenY = direction === "up" || direction === "down";
    const candidates = collectCandidates(modal || document, allowOffscreenY);
    const isHorizontal = direction === "left" || direction === "right";

    let bestInCone = null;
    let bestInConeScore = Infinity;
    let bestFallback = null;
    let bestFallbackScore = Infinity;

    for (const { el, rect } of candidates) {
      if (el === fromEl || fromEl.contains(el) || el.contains(fromEl)) continue;

      const nx = rect.left + rect.width / 2;
      const ny = rect.top + rect.height / 2;
      const dx = nx - cx;
      const dy = ny - cy;

      let primary = 0;
      let secondary = 0;

      if (direction === "right") {
        if (dx <= 6) continue;
        primary = dx;
        secondary = Math.abs(dy);
      } else if (direction === "left") {
        if (dx >= -6) continue;
        primary = -dx;
        secondary = Math.abs(dy);
      } else if (direction === "down") {
        if (dy <= 6) continue;
        primary = dy;
        secondary = Math.abs(dx);
      } else if (direction === "up") {
        if (dy >= -6) continue;
        primary = -dy;
        secondary = Math.abs(dx);
      }

      const overlapY = Math.min(fromRect.bottom, rect.bottom) - Math.max(fromRect.top, rect.top);
      const overlapX = Math.min(fromRect.right, rect.right) - Math.max(fromRect.left, rect.left);

      if (isHorizontal) {
        const minH = Math.min(fromRect.height, rect.height);
        const sameRow = overlapY > minH * 0.22;
        const score = primary + secondary * 2.8 - (sameRow ? 120 : 0);
        if (sameRow || secondary <= primary * 1.15 + 48) {
          if (score < bestInConeScore) {
            bestInConeScore = score;
            bestInCone = el;
          }
        } else if (score < bestFallbackScore) {
          bestFallbackScore = score;
          bestFallback = el;
        }
      } else {
        const alignedCol = overlapX > 0;
        const score = primary + secondary * 2.1 - (alignedCol ? 55 : 0);
        if (alignedCol || secondary <= primary * 1.55 + 90) {
          if (score < bestInConeScore) {
            bestInConeScore = score;
            bestInCone = el;
          }
        } else if (score < bestFallbackScore) {
          bestFallbackScore = score;
          bestFallback = el;
        }
      }
    }

    return {
      bestInCone,
      bestFallback,
    };
  }

  function handleWatchKeyDown(e) {
    if (e.key === "Enter") {
      const actionBtn = findFirstVisibleBySelectors(document, WATCH_TRANSIENT_ACTION_SELECTORS);
      if (actionBtn) {
        e.preventDefault();
        e.stopPropagation();
        actionBtn.click();
      }
      return;
    }

    if (e.key === "Escape") {
      if (document.fullscreenElement) return;
      if (findFirstVisibleBySelectors(document, WATCH_POPUP_SELECTORS)) return;

      const backBtn = findFirstVisibleBySelectors(document, WATCH_BACK_SELECTORS);
      if (backBtn) {
        e.preventDefault();
        e.stopPropagation();
        backBtn.click();
        return;
      }

      if (window.history.length > 1) {
        e.preventDefault();
        e.stopPropagation();
        window.history.back();
      }
    }
  }

  function handleKeyDown(e) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;

    // 1. Watch player mode: hide spatial ring, wire Skip/Next Episode on Enter, Escape to exit player
    if (isWatchPage()) {
      if (ringVisible) setRingVisible(false);
      handleWatchKeyDown(e);
      return;
    }

    // 2. Input field safety: never steal caret arrows/typing from <input>, <textarea>, <select>
    const active = document.activeElement;
    if (isTextInput(active)) {
      if (e.key === "Escape") {
        e.preventDefault();
        active.blur();
        focusElement(active, { scroll: false, showRing: true });
        return;
      }
      if (isSingleLineInput(active) && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
        const modal = getActiveModal();
        const dir = e.key === "ArrowDown" ? "down" : "up";
        const { bestInCone } = findNextCandidate(active, dir, modal);
        if (bestInCone) {
          e.preventDefault();
          active.blur();
          focusElement(bestInCone, { scroll: true, showRing: true });
        }
      }
      return;
    }

    const modal = getActiveModal();

    // 3. Escape closes active preview modal and restores prior card focus
    if (e.key === "Escape") {
      if (modal) {
        const closeBtn = findFirstVisibleBySelectors(modal, MODAL_CLOSE_SELECTORS);
        if (closeBtn) {
          e.preventDefault();
          e.stopPropagation();
          closeBtn.click();
          return;
        }
      }
      return;
    }

    // 4. Enter activates the spatially focused element
    if (e.key === "Enter") {
      if (!ringVisible || !currentEl || !currentEl.isConnected) return;
      if (modal && !modal.contains(currentEl)) return;

      e.preventDefault();
      e.stopPropagation();

      if (isTextInput(currentEl)) {
        currentEl.focus();
        return;
      }
      try {
        currentEl.focus({ preventScroll: true });
      } catch {
        // Ignore
      }
      currentEl.click();
      return;
    }

    // 5. Directional 2D Spatial Navigation
    let dir = null;
    if (e.key === "ArrowUp") dir = "up";
    else if (e.key === "ArrowDown") dir = "down";
    else if (e.key === "ArrowLeft") dir = "left";
    else if (e.key === "ArrowRight") dir = "right";
    else return;

    e.preventDefault();
    e.stopPropagation();

    const needsInitial =
      !currentEl ||
      !currentEl.isConnected ||
      (modal && !modal.contains(currentEl)) ||
      !isElementVisible(currentEl, true);

    if (needsInitial) {
      const initial = pickInitialElement(modal);
      if (initial) {
        focusElement(initial, { scroll: true, showRing: true });
      }
      return;
    }

    if (!ringVisible) {
      focusElement(currentEl, { scroll: false, showRing: true });
      return;
    }

    const { bestInCone, bestFallback } = findNextCandidate(currentEl, dir, modal);

    // If navigating horizontally within a Netflix carousel and reaching the visible edge, page carousel
    if ((dir === "right" || dir === "left") && !bestInCone) {
      if (tryAdvanceCarousel(currentEl, dir)) {
        return;
      }
    }

    const target = bestInCone || bestFallback;
    if (target) {
      focusElement(target, { scroll: true, showRing: true });
    }
  }

  function syncModalAndRouteState() {
    if (window.location.pathname !== lastPathname) {
      lastPathname = window.location.pathname;
      if (isWatchPage()) {
        setRingVisible(false);
        activeModalRef = null;
        return;
      }
    }

    if (isWatchPage()) {
      if (ringVisible) setRingVisible(false);
      return;
    }

    const modal = getActiveModal();
    if (modal && modal !== activeModalRef) {
      // Modal just opened: trap focus inside modal and place initial focus on Play button
      if (currentEl && currentEl.isConnected && !modal.contains(currentEl)) {
        preModalFocusEl = currentEl;
      }
      activeModalRef = modal;
      const playTarget = pickInitialElement(modal);
      if (playTarget) {
        focusElement(playTarget, { scroll: true, showRing: ringVisible || true });
      }
    } else if (!modal && activeModalRef) {
      // Modal just closed: restore previous browse card focus if still connected
      activeModalRef = null;
      if (preModalFocusEl && preModalFocusEl.isConnected && ringVisible) {
        const restoreEl = preModalFocusEl;
        preModalFocusEl = null;
        focusElement(restoreEl, { scroll: false, showRing: true });
      } else {
        preModalFocusEl = null;
      }
    } else if (ringVisible) {
      updateRingPosition();
    }
  }

  // Hide white spatial ring immediately when user moves the real mouse (Precision Trackpad mode)
  function handleMouseMove(e) {
    if (lastMouseX < 0) {
      lastMouseX = e.clientX;
      lastMouseY = e.clientY;
      return;
    }
    const moved = Math.hypot(e.clientX - lastMouseX, e.clientY - lastMouseY);
    lastMouseX = e.clientX;
    lastMouseY = e.clientY;
    if (moved >= 6 && ringVisible) {
      setRingVisible(false);
    }
  }

  function handlePointerDown() {
    if (ringVisible) {
      setRingVisible(false);
    }
  }

  window.addEventListener("keydown", handleKeyDown, true);
  window.addEventListener("mousemove", handleMouseMove, { passive: true, capture: true });
  window.addEventListener("mousedown", handlePointerDown, { passive: true, capture: true });
  window.addEventListener("scroll", updateRingPosition, { passive: true, capture: true });
  window.addEventListener("resize", updateRingPosition, { passive: true });
  window.addEventListener("popstate", syncModalAndRouteState);

  function startObserver() {
    const root = document.body || document.documentElement;
    if (!root) return;
    const observer = new MutationObserver(() => {
      if (mutationRaf) return;
      mutationRaf = window.requestAnimationFrame(() => {
        mutationRaf = 0;
        syncModalAndRouteState();
      });
    });
    observer.observe(root, { childList: true, subtree: true });
    syncModalAndRouteState();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", startObserver, { once: true });
  } else {
    startObserver();
  }
})();
