(() => {
  "use strict";

  if (window.__dssiYoutubeKeyboardLangInstalled) {
    return;
  }

  const ALLOWED_ORIGIN_RE = /^https:\/\/([a-z0-9-]+\.)*youtube\.com$/i;
  if (!ALLOWED_ORIGIN_RE.test(window.location.origin || "")) {
    return;
  }

  window.__dssiYoutubeKeyboardLangInstalled = true;

  const ALLOWED_LANGS = new Set(["th", "en"]);
  const KEYBOARD_MAP_MARKERS = ["ar", "zh-CN", "en", "ja", "ko", "ru", "th"];
  const STORAGE_KEY = "search-menu-languages-key";
  const PREFERRED_NAVIGATOR_LANGUAGES = Object.freeze([
    "th-TH",
    "th",
    "en-US",
    "en",
  ]);
  const PICKER_HEADER_PATTERNS = [
    "เลือกภาษาของแป้นพิมพ์",
    "เลือกภาษาสำหรับการค้นหา",
    "select a keyboard language",
    "choose a language",
    "keyboard language",
  ];
  const ALLOWED_OPTION_RE = /^(ไทย|thai|อังกฤษ|english|en|th)(\b|[\s(\-–—])/i;

  function isKeyboardLanguageEntries(entries) {
    if (!Array.isArray(entries) || entries.length < 15) {
      return false;
    }

    const keys = new Set();
    for (let i = 0; i < entries.length; i += 1) {
      const item = entries[i];
      if (!Array.isArray(item) || item.length < 2 || typeof item[0] !== "string") {
        return false;
      }
      keys.add(item[0]);
    }

    for (let i = 0; i < KEYBOARD_MAP_MARKERS.length; i += 1) {
      if (!keys.has(KEYBOARD_MAP_MARKERS[i])) {
        return false;
      }
    }

    return true;
  }

  const NativeMap = window.Map;
  if (typeof NativeMap === "function") {
    class DssiFilteredMap extends NativeMap {
      constructor(entries) {
        if (isKeyboardLanguageEntries(entries)) {
          const filtered = entries.filter(
            (entry) => Array.isArray(entry) && ALLOWED_LANGS.has(entry[0])
          );
          super(filtered.length > 0 ? filtered : entries);
        } else {
          super(entries);
        }
      }
    }

    try {
      Object.defineProperty(DssiFilteredMap, "name", { value: "Map" });
    } catch (_) {
      // Ignore non-configurable name errors.
    }
    window.Map = DssiFilteredMap;
  }

  function normalizeLanguageArray(list) {
    const seen = [];
    if (Array.isArray(list)) {
      for (let i = 0; i < list.length; i += 1) {
        const code = list[i];
        if (
          typeof code === "string" &&
          ALLOWED_LANGS.has(code) &&
          seen.indexOf(code) === -1
        ) {
          seen.push(code);
        }
      }
    }

    if (seen.length === 0) {
      return ["th", "en"];
    }
    if (seen.indexOf("th") === -1) {
      seen.push("th");
    }
    if (seen.indexOf("en") === -1) {
      seen.push("en");
    }
    return seen;
  }

  function sanitizeStorageValue(raw) {
    if (typeof raw !== "string" || raw.trim() === "") {
      return JSON.stringify(["th", "en"]);
    }

    try {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        return JSON.stringify(normalizeLanguageArray(parsed));
      }
      if (parsed && typeof parsed === "object" && Array.isArray(parsed.data)) {
        return JSON.stringify({
          ...parsed,
          data: normalizeLanguageArray(parsed.data),
        });
      }
    } catch (_) {
      // Fall back to deterministic default array below.
    }

    return JSON.stringify(["th", "en"]);
  }

  try {
    const originalSetItem = Storage.prototype.setItem;
    Storage.prototype.setItem = function patchedSetItem(key, value) {
      if (key === STORAGE_KEY && this === window.localStorage) {
        return originalSetItem.call(
          this,
          key,
          sanitizeStorageValue(String(value))
        );
      }
      return originalSetItem.call(this, key, value);
    };

    const existing = window.localStorage.getItem(STORAGE_KEY);
    const normalized = sanitizeStorageValue(existing);
    if (existing !== normalized) {
      originalSetItem.call(window.localStorage, STORAGE_KEY, normalized);
    }
  } catch (_) {
    // Storage access can be restricted in sandboxed frames; ignore safely.
  }

  try {
    Object.defineProperty(Navigator.prototype, "languages", {
      configurable: true,
      get() {
        return PREFERRED_NAVIGATOR_LANGUAGES;
      },
    });
  } catch (_) {
    // Ignore if browser marks navigator.languages non-configurable.
  }

  function isLanguagePickerContainer(el) {
    if (!(el instanceof HTMLElement)) {
      return false;
    }
    const headerCandidates = el.querySelectorAll(
      "h1, h2, h3, [role='heading'], .header, .title, yt-formatted-string"
    );
    for (let i = 0; i < headerCandidates.length; i += 1) {
      const text = (headerCandidates[i].textContent || "").trim().toLowerCase();
      if (!text) {
        continue;
      }
      for (let j = 0; j < PICKER_HEADER_PATTERNS.length; j += 1) {
        if (text.indexOf(PICKER_HEADER_PATTERNS[j]) !== -1) {
          return true;
        }
      }
    }
    return false;
  }

  function filterVisibleLanguageDialogs() {
    const containers = document.querySelectorAll(
      "[role='dialog'], ytlr-overlay-panel-renderer, ytlr-popup-container, .ytlr-overlay-panel-renderer"
    );
    for (let i = 0; i < containers.length; i += 1) {
      const container = containers[i];
      if (!isLanguagePickerContainer(container)) {
        continue;
      }

      const items = container.querySelectorAll(
        "[role='option'], [role='menuitem'], [role='menuitemradio'], [role='radio'], ytlr-button-renderer, ytlr-list-item-renderer"
      );
      for (let j = 0; j < items.length; j += 1) {
        const item = items[j];
        if (!(item instanceof HTMLElement)) {
          continue;
        }
        const label = (
          item.getAttribute("aria-label") ||
          item.textContent ||
          ""
        ).trim();
        if (!label) {
          continue;
        }
        const lower = label.toLowerCase();
        if (
          lower === "back" ||
          lower === "close" ||
          lower === "cancel" ||
          lower === "กลับ" ||
          lower === "ปิด" ||
          lower === "ยกเลิก"
        ) {
          continue;
        }

        const isAllowed =
          ALLOWED_OPTION_RE.test(label) ||
          lower.indexOf("ไทย") !== -1 ||
          lower.indexOf("thai") !== -1 ||
          lower.indexOf("english") !== -1 ||
          lower.indexOf("อังกฤษ") !== -1;

        if (!isAllowed) {
          item.style.display = "none";
          item.setAttribute("aria-hidden", "true");
          item.setAttribute("tabindex", "-1");
        }
      }
    }
  }

  let rafScheduled = false;
  function scheduleDialogFilter() {
    if (rafScheduled) {
      return;
    }
    rafScheduled = true;
    window.requestAnimationFrame(() => {
      rafScheduled = false;
      filterVisibleLanguageDialogs();
    });
  }

  function startObserver() {
    if (!document.documentElement) {
      return;
    }
    const observer = new MutationObserver(() => {
      scheduleDialogFilter();
    });
    observer.observe(document.documentElement, {
      childList: true,
      subtree: true,
    });
    scheduleDialogFilter();
  }

  if (document.readyState === "loading") {
    window.addEventListener("DOMContentLoaded", startObserver, { once: true });
  } else {
    startObserver();
  }
})();
