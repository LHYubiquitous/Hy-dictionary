/**
 * Shared classic-script utilities & safe DOM renderers for Hy-dictionary extension.
 * Loaded by content scripts, popup, side panel, and options page without a bundler.
 *
 * Security rule: ALL dictionary, translation, and AI text is rendered strictly via
 * `textContent` — ZERO `innerHTML` anywhere in this module.
 */
(function (root) {
  "use strict";

  const AI_TASKS = [
    { id: "term", label: "Term 术语" },
    { id: "context", label: "Context 语境" },
    { id: "synonyms", label: "Synonyms 同义" },
    { id: "etymology", label: "Etymology 词源" },
    { id: "sentence", label: "Sentence 句子" },
    { id: "slang", label: "Slang 俚语" },
  ];

  const TARGET_LANGUAGES = Object.freeze([
    { id: "auto", label: "Auto 自动" },
    { id: "zh", label: "中文 (简体)" },
    { id: "zh-TW", label: "中文 (繁體)" },
    { id: "en", label: "English 英语" },
    { id: "de", label: "Deutsch 德语" },
    { id: "ru", label: "Русский 俄语" },
    { id: "ja", label: "日本語 日语" },
    { id: "ko", label: "한국어 韩语" },
    { id: "fr", label: "Français 法语" },
    { id: "es", label: "Español 西班牙语" },
    { id: "it", label: "Italiano 意大利语" },
    { id: "pt", label: "Português 葡萄牙语" },
    { id: "ar", label: "العربية 阿拉伯语" },
  ]);

  function getExt() {
    return root.browser ?? root.chrome ?? null;
  }

  function sendMessage(payload) {
    const ext = getExt();
    if (!ext?.runtime?.sendMessage) {
      return Promise.resolve({ ok: false, error: "Extension runtime unavailable" });
    }
    return new Promise((resolve) => {
      let settled = false;
      const done = (val) => {
        if (!settled) {
          settled = true;
          resolve(val);
        }
      };
      try {
        if (root.browser?.runtime?.sendMessage) {
          const p = root.browser.runtime.sendMessage(payload);
          if (p && typeof p.then === "function") {
            p.then(done, (err) => done({ ok: false, error: err?.message || String(err) }));
            return;
          }
        }
        ext.runtime.sendMessage(payload, (resp) => {
          const lastErr = ext.runtime?.lastError;
          if (lastErr) {
            done({ ok: false, error: lastErr.message || String(lastErr) });
          } else {
            done(resp ?? { ok: false, error: "No response from background service worker" });
          }
        });
      } catch (err) {
        done({ ok: false, error: err?.message || String(err) });
      }
    });
  }

  function normalizeSelectionText(raw, maxLen = 1500) {
    const text = String(raw || "")
      .replace(/\r\n?/g, "\n")
      .replace(/[ \t]+/g, " ")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
    if (!text) return "";
    if (text.length > maxLen) return "";
    return text;
  }

  const LEGACY_COLOR_MAP = Object.freeze({
    crimson: "rosewood",
    blue: "steel",
    green: "sage",
    amber: "taupe",
    muted: "ash",
  });

  const DEFAULT_IMMERSIVE_STYLE = Object.freeze({
    preset: "left-bar",
    fontFamily: "inherit",
    fontSize: 95,
    color: "slate",
    customColor: "#64748b",
    opacity: 92,
  });

  const IMMERSIVE_FONT_STACKS = Object.freeze({
    inherit: "inherit",
    sans: '-apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", "Segoe UI", sans-serif',
    serif: '"Songti SC", "Noto Serif SC", Georgia, "Times New Roman", serif',
    mono: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
  });

  // Neutral white/gray/black depths (preserving brand crimson #7e1322 accent bar) + muted tones
  const IMMERSIVE_COLOR_PALETTE = Object.freeze({
    auto: { light: "inherit", dark: "inherit", accent: "#7e1322" },
    ink: { light: "#1f2328", dark: "#f3f4f6", accent: "#7e1322" },
    slate: { light: "#4b5563", dark: "#cbd5e1", accent: "#7e1322" },
    ash: { light: "#6e7781", dark: "#94a3b8", accent: "#7e1322" },
    mist: { light: "#8c959f", dark: "#7d8590", accent: "#7e1322" },
    sage: { light: "#4a6457", dark: "#9db8a8", accent: "#7b9687" },
    steel: { light: "#455d7a", dark: "#9cb3cc", accent: "#7890ab" },
    taupe: { light: "#6e5c4f", dark: "#c2b2a3", accent: "#9c8979" },
    rosewood: { light: "#7a4b52", dark: "#c99da4", accent: "#7e1322" },
  });

  function normalizeImmersiveStyle(raw) {
    const src = raw && typeof raw === "object" ? raw : {};
    const preset = ["left-bar", "plain", "card", "underline", "blur-hover"].includes(src.preset)
      ? src.preset
      : DEFAULT_IMMERSIVE_STYLE.preset;
    const fontFamily = ["inherit", "sans", "serif", "mono"].includes(src.fontFamily)
      ? src.fontFamily
      : DEFAULT_IMMERSIVE_STYLE.fontFamily;
    const rawSize = Number(src.fontSize);
    const fontSize = Number.isFinite(rawSize)
      ? Math.max(80, Math.min(130, Math.round(rawSize)))
      : DEFAULT_IMMERSIVE_STYLE.fontSize;
    const mappedColor = LEGACY_COLOR_MAP[src.color] || src.color;
    const color =
      mappedColor === "custom" || Object.prototype.hasOwnProperty.call(IMMERSIVE_COLOR_PALETTE, mappedColor)
        ? mappedColor
        : DEFAULT_IMMERSIVE_STYLE.color;
    const customRaw = String(src.customColor || "").trim();
    const customColor = /^#[0-9a-fA-F]{6}$/.test(customRaw)
      ? customRaw.toLowerCase()
      : DEFAULT_IMMERSIVE_STYLE.customColor;
    const rawOpacity = Number(src.opacity);
    const opacity = Number.isFinite(rawOpacity)
      ? Math.max(60, Math.min(100, Math.round(rawOpacity)))
      : DEFAULT_IMMERSIVE_STYLE.opacity;
    return { preset, fontFamily, fontSize, color, customColor, opacity };
  }

  function hexToRgba(hex, alpha) {
    const clean = String(hex || "").replace(/^#/, "");
    if (!/^[0-9a-fA-F]{6}$/.test(clean)) return `rgba(126, 19, 34, ${alpha})`;
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }

  /**
   * Applies inline CSS tokens for an injected bilingual/translated block.
   * Works identically on strict-CSP pages and the Options live preview without innerHTML.
   */
  function applyImmersiveBlockStyle(elNode, rawStyle, { displayMode = "bilingual", theme = "light" } = {}) {
    if (!elNode?.style) return;
    const st = normalizeImmersiveStyle(rawStyle);
    const isDark = theme === "dark";
    const pal = IMMERSIVE_COLOR_PALETTE[st.color] || IMMERSIVE_COLOR_PALETTE.auto;
    const textColor = st.color === "custom" ? st.customColor : isDark ? pal.dark : pal.light;
    const accentColor = st.color === "custom" ? st.customColor : pal.accent;

    elNode.style.display = "block";
    elNode.style.fontFamily = IMMERSIVE_FONT_STACKS[st.fontFamily] || "inherit";
    elNode.style.fontWeight = "400";
    elNode.style.fontStyle = "normal";
    elNode.style.lineHeight = "1.55";
    elNode.style.whiteSpace = "pre-wrap";
    elNode.style.color = textColor;
    elNode.style.transition = "filter 0.16s ease, opacity 0.16s ease";

    // Reset preset-specific properties first
    elNode.style.marginTop = "4px";
    elNode.style.padding = "0";
    elNode.style.paddingLeft = "0";
    elNode.style.paddingBottom = "0";
    elNode.style.border = "none";
    elNode.style.borderLeft = "none";
    elNode.style.borderBottom = "none";
    elNode.style.borderRadius = "0";
    elNode.style.background = "transparent";
    elNode.style.filter = "none";
    elNode.style.cursor = "auto";
    elNode.removeAttribute("data-hy-blur-hover");

    if (displayMode === "translated") {
      elNode.style.marginTop = "0";
      elNode.style.fontSize = `${(st.fontSize / 100).toFixed(2)}em`;
      elNode.style.opacity = "1";
      return;
    }

    elNode.style.fontSize = `${(st.fontSize / 100).toFixed(2)}em`;
    elNode.style.opacity = String((st.opacity / 100).toFixed(2));

    if (st.preset === "left-bar") {
      elNode.style.paddingLeft = "8px";
      elNode.style.borderLeft = `2.5px solid ${accentColor}`;
    } else if (st.preset === "card") {
      elNode.style.marginTop = "5px";
      elNode.style.padding = "5px 9px";
      elNode.style.borderRadius = "6px";
      elNode.style.background = hexToRgba(accentColor, isDark ? 0.11 : 0.06);
      elNode.style.border = `1px solid ${hexToRgba(accentColor, isDark ? 0.24 : 0.16)}`;
    } else if (st.preset === "underline") {
      elNode.style.paddingBottom = "2px";
      elNode.style.borderBottom = `1px dashed ${hexToRgba(accentColor, isDark ? 0.65 : 0.6)}`;
    } else if (st.preset === "blur-hover") {
      elNode.style.paddingLeft = "8px";
      elNode.style.borderLeft = `2.5px solid ${accentColor}`;
      elNode.style.cursor = "pointer";
      elNode.setAttribute("data-hy-blur-hover", "1");
      if (elNode.getAttribute("data-hy-blur-revealed") !== "1") {
        elNode.style.filter = "blur(4.5px)";
      }
    }
    // "plain" keeps clean borderless text with marginTop: 4px
  }

  const GERMAN_STRONG_WORDS = new Set([
    "der", "das", "und", "ist", "sind", "nicht", "mit", "auf", "für", "von", "zu", "den", "dem",
    "des", "ein", "eine", "einen", "einem", "einer", "ich", "wir", "sie", "auch", "aber", "oder",
    "wenn", "dass", "wird", "werden", "haben", "habe", "sein", "kann", "muss", "wurde", "sehr",
    "noch", "schon", "hier", "heute", "diese", "dieser", "dieses", "durch", "unter", "zwischen",
    "wie", "weil", "nach", "bei", "aus", "über", "vor", "zum", "zur", "kein", "keine", "keinen",
    "keinem", "keiner", "mein", "meine", "meinen", "dein", "deine", "gibt", "geht", "machen",
    "bitte", "danke", "hallo", "guten", "morgen", "abend", "würde", "können", "müssen", "möchte",
    "immer", "wieder", "etwas", "nichts", "alles", "viele", "mehr", "sondern", "jedoch", "obwohl",
    "damit", "sodass", "während", "gegen", "ohne", "seit", "bis", "warum", "woher", "wohin",
    "buch", "straße", "übung", "größe",
  ]);

  const GERMAN_SOFT_WORDS = new Set([
    "die", "was", "war", "hat", "bin", "du", "er", "es", "ihr", "als", "um", "im", "am", "ins",
    "vom", "beim", "mir", "mich", "dir", "dich", "uns", "euch", "ihm", "ihn", "tag", "alle",
  ]);

  const ENGLISH_STOPWORDS = new Set([
    "the", "and", "is", "are", "that", "with", "this", "from", "have", "has", "had", "for", "not",
    "you", "your", "they", "their", "them", "would", "could", "should", "about", "into", "which",
    "there", "where", "what", "when", "while", "because", "through", "before", "after", "between",
    "these", "those", "been", "being", "were", "will", "does", "did", "we", "she", "he", "his",
    "her", "our", "its", "of", "to", "it", "but", "or", "if", "very", "just", "only", "also",
    "more", "most", "some", "many", "other", "than", "then", "him", "out", "over", "under",
    "again", "here", "how", "why", "who", "all", "any", "both", "each", "few", "such", "own",
    "same", "too", "can", "may", "might", "must", "don't", "doesn't", "didn't", "won't", "can't",
    "isn't", "aren't", "i'm", "it's", "we're", "they're", "hello", "please", "thank", "thanks",
  ]);

  function isGermanLatin(text) {
    const words = (String(text || "").match(/[A-Za-z\u00C0-\u024F]+(?:['’][A-Za-z\u00C0-\u024F]+)*/g) || [])
      .map((w) => w.replace(/’/g, "'").toLowerCase());
    if (!words.length) return false;
    if (words.length === 1 && (words[0] === "über" || words[0] === "naïve" || words[0] === "café" || words[0] === "résumé")) {
      return false;
    }
    let deScore = 0;
    let enScore = 0;
    for (const w of words) {
      if (w.includes("ß")) deScore += 4;
      else if (w !== "über" && /[äöü]/.test(w)) deScore += 2;
      if (GERMAN_STRONG_WORDS.has(w)) deScore += 2;
      else if (GERMAN_SOFT_WORDS.has(w)) deScore += 1;
      if (ENGLISH_STOPWORDS.has(w)) enScore += 2;
      if (
        (w.length >= 7 && w.endsWith("ung")) ||
        (w.length >= 6 && (w.endsWith("heit") || w.endsWith("keit") || w.endsWith("schaft")))
      ) {
        deScore += 2;
      }
    }
    return deScore >= 2 && deScore > enScore;
  }

  function detectScriptLang(text) {
    let cjk = 0;
    let kana = 0;
    let hangul = 0;
    let cyrillic = 0;
    let arabic = 0;
    let latin = 0;
    for (const ch of String(text || "")) {
      const code = ch.codePointAt(0);
      if ((code >= 0x3040 && code <= 0x30ff) || (code >= 0x31f0 && code <= 0x31ff)) kana += 1;
      else if ((code >= 0xac00 && code <= 0xd7af) || (code >= 0x1100 && code <= 0x11ff)) hangul += 1;
      else if (code >= 0x4e00 && code <= 0x9fff) cjk += 1;
      else if (code >= 0x0400 && code <= 0x04ff) cyrillic += 1;
      else if (code >= 0x0600 && code <= 0x06ff) arabic += 1;
      else if (
        (code >= 65 && code <= 90) ||
        (code >= 97 && code <= 122) ||
        (code >= 0x00c0 && code <= 0x024f)
      ) {
        latin += 1;
      }
    }
    if (kana > 0 && kana + cjk >= latin) return "ja";
    if (hangul > 0 && hangul >= latin) return "ko";
    if (cjk > 0 && cjk * 2 >= latin + cyrillic) return "zh";
    if (cyrillic > 0 && cyrillic >= latin) return "ru";
    if (arabic > 0 && arabic >= latin) return "ar";
    if (latin > 0) return isGermanLatin(text) ? "de" : "en";
    return "other";
  }

  function isPrimarilyChineseText(text) {
    return detectScriptLang(text) === "zh";
  }

  /**
   * Filters prose paragraphs suitable for immersive multilingual page translation.
   * Rejects pure numbers, URLs, file paths, and pure code/symbol lines while supporting
   * modern SPA text blocks across EN/DE/RU/JA/KO/ZH/etc. sites.
   */
  function isTranslatableParagraph(raw, targetLang = "auto") {
    const text = String(raw || "").replace(/\s+/g, " ").trim();
    if (text.length < 2 || text.length > 4000) return false;
    // Skip pure URLs, emails, or filesystem paths
    if (/^(https?:\/\/\S+|\S+@\S+\.\S+|\/[\w./-]+)$/i.test(text)) return false;

    let cjk = 0;
    let kana = 0;
    let hangul = 0;
    let cyrillic = 0;
    let arabic = 0;
    let latin = 0;
    let codeSymbols = 0;
    for (const ch of text) {
      const code = ch.codePointAt(0);
      if ((code >= 0x3040 && code <= 0x30ff) || (code >= 0x31f0 && code <= 0x31ff)) kana += 1;
      else if ((code >= 0xac00 && code <= 0xd7af) || (code >= 0x1100 && code <= 0x11ff)) hangul += 1;
      else if (code >= 0x4e00 && code <= 0x9fff) cjk += 1;
      else if (code >= 0x0400 && code <= 0x04ff) cyrillic += 1;
      else if (code >= 0x0600 && code <= 0x06ff) arabic += 1;
      else if (
        (code >= 65 && code <= 90) ||
        (code >= 97 && code <= 122) ||
        (code >= 0x00c0 && code <= 0x024f)
      ) {
        latin += 1;
      } else if ("{}[]();=<>`\\|".includes(ch)) {
        codeSymbols += 1;
      }
    }
    const alphaLetters = latin + cyrillic + arabic;
    const ideographs = cjk + kana + hangul;
    if (ideographs === 0 && alphaLetters < 3) return false;
    // Skip short single-token UI badges/acronyms like "OK", "ID", "v1"
    if (ideographs === 0 && alphaLetters < 4 && !/\s/.test(text)) return false;
    // Skip obvious code snippets (high brace/operator density with no CJK/Cyrillic/Kana/Hangul)
    if (ideographs === 0 && cyrillic === 0 && arabic === 0 && codeSymbols >= 4 && codeSymbols / text.length > 0.12) {
      return false;
    }

    if (targetLang === "zh" && cjk > 0 && kana === 0 && alphaLetters < 12 && isPrimarilyChineseText(text)) {
      return false;
    }
    if (targetLang === "en" && ideographs === 0 && cyrillic === 0 && arabic === 0 && detectScriptLang(text) === "en") {
      return false;
    }
    if (targetLang === "de" && ideographs === 0 && cyrillic === 0 && arabic === 0 && detectScriptLang(text) === "de") {
      return false;
    }
    if (targetLang === "ru" && cyrillic > 0 && ideographs === 0 && latin < 12) {
      return false;
    }
    if (targetLang === "ja" && kana > 0 && latin < 12) {
      return false;
    }
    if (targetLang === "ko" && hangul > 0 && latin < 12) {
      return false;
    }
    if (targetLang === "ar" && arabic > 0 && latin < 12) {
      return false;
    }
    return true;
  }

  function isMacPlatform() {
    const plat =
      root.navigator?.userAgentData?.platform ||
      root.navigator?.platform ||
      root.navigator?.userAgent ||
      "";
    return /mac/i.test(String(plat));
  }

  /** iPhone / iPad Safari (iPadOS reports a desktop-class Macintosh UA but has touch points). */
  function isIOSDevice(nav = root.navigator) {
    if (!nav) return false;
    const ua = String(nav.userAgent || "");
    if (/iPhone|iPad|iPod/i.test(ua)) return true;
    return /Macintosh/i.test(ua) && Number(nav.maxTouchPoints) > 1;
  }

  /** Mobile browsers (iOS/iPadOS Safari and Android browsers): run standalone without desktop bridge. */
  function isMobileDevice(nav = root.navigator) {
    if (!nav) return false;
    if (isIOSDevice(nav)) return true;
    const ua = String(nav.userAgent || "");
    if (/Android/i.test(ua)) return true;
    return nav.userAgentData?.mobile === true;
  }

  // Mobile extension pages run standalone: tag the document so desktop-bridge UI
  // (`[data-desktop-only]`) is removed from layout and touch sizing applies.
  try {
    if (root.document?.documentElement) {
      if (isMobileDevice()) {
        root.document.documentElement.classList.add("hy-mobile");
      }
      if (isIOSDevice()) {
        root.document.documentElement.classList.add("hy-ios");
      }
    }
  } catch {
    // Non-DOM contexts (background/content) skip page tagging.
  }

  function codeToDisplayKey(code) {
    const s = String(code || "");
    if (s.startsWith("Key")) return s.slice(3);
    if (s.startsWith("Digit")) return s.slice(5);
    if (s === "Space") return "Space";
    if (s === "Backquote") return "`";
    if (s === "Minus") return "-";
    if (s === "Equal") return "=";
    if (s === "Slash") return "/";
    if (s === "Period") return ".";
    if (s === "Comma") return ",";
    return s;
  }

  function formatShortcut(sc, isMac = isMacPlatform()) {
    if (!sc || !sc.code) return "";
    const key = codeToDisplayKey(sc.code);
    if (isMac) {
      const parts = [];
      if (sc.ctrlKey) parts.push("⌃");
      if (sc.altKey) parts.push("⌥");
      if (sc.shiftKey) parts.push("⇧");
      if (sc.metaKey) parts.push("⌘");
      parts.push(key);
      return parts.join("");
    }
    const parts = [];
    if (sc.ctrlKey) parts.push("Ctrl");
    if (sc.altKey) parts.push("Alt");
    if (sc.shiftKey) parts.push("Shift");
    if (sc.metaKey) parts.push("Win");
    parts.push(key);
    return parts.join("+");
  }

  function matchesShortcut(ev, sc) {
    if (!ev || !sc || !sc.code) return false;
    return (
      Boolean(ev.altKey) === Boolean(sc.altKey) &&
      Boolean(ev.ctrlKey) === Boolean(sc.ctrlKey) &&
      Boolean(ev.shiftKey) === Boolean(sc.shiftKey) &&
      Boolean(ev.metaKey) === Boolean(sc.metaKey) &&
      ev.code === sc.code
    );
  }

  function shortcutFromKeyEvent(ev) {
    if (!ev || !ev.code) return null;
    const ignored = new Set([
      "AltLeft", "AltRight", "ControlLeft", "ControlRight",
      "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight",
      "Escape", "Tab", "Enter", "Backspace", "CapsLock",
    ]);
    if (ignored.has(ev.code)) return null;
    const isFn = /^F([1-9]|1[0-2])$/.test(ev.code);
    if (!isFn && !ev.altKey && !ev.ctrlKey && !ev.metaKey) {
      return null;
    }
    return {
      altKey: Boolean(ev.altKey),
      ctrlKey: Boolean(ev.ctrlKey),
      shiftKey: Boolean(ev.shiftKey),
      metaKey: Boolean(ev.metaKey),
      code: ev.code,
    };
  }

  function isHostBlocked(hostname, blockedSites) {
    const host = String(hostname || "").trim().toLowerCase().replace(/\.$/, "");
    if (!host || !Array.isArray(blockedSites) || blockedSites.length === 0) return false;
    for (const rawRule of blockedSites) {
      let rule = String(rawRule || "").trim().toLowerCase();
      if (!rule) continue;
      // Allow users to paste full URLs or wildcards like *.example.com
      rule = rule.replace(/^https?:\/\//, "").split("/")[0].split(":")[0];
      rule = rule.replace(/^\*\./, "").replace(/^\./, "").replace(/\.$/, "");
      if (!rule) continue;
      if (host === rule || host.endsWith(`.${rule}`)) {
        return true;
      }
    }
    return false;
  }

  function clampPopoverPosition(anchorRect, boxSize, viewport, margin = 10, gap = 8) {
    const vw = Math.max(200, Number(viewport?.width || 1024));
    const vh = Math.max(200, Number(viewport?.height || 768));
    const ox = Number.isFinite(Number(viewport?.offsetLeft)) ? Number(viewport.offsetLeft) : 0;
    const oy = Number.isFinite(Number(viewport?.offsetTop)) ? Number(viewport.offsetTop) : 0;
    const bw = Math.min(Number(boxSize?.width || 360), vw - margin * 2);
    const bh = Math.min(Number(boxSize?.height || 260), vh - margin * 2);

    const aLeft = Number(anchorRect?.left ?? ox + margin);
    const aTop = Number(anchorRect?.top ?? oy + margin);
    const aBottom = Number(anchorRect?.bottom ?? aTop + 20);

    const minLeft = ox + margin;
    const maxLeft = ox + vw - bw - margin;
    let left = aLeft;
    if (left > maxLeft) {
      left = maxLeft;
    }
    if (left < minLeft) {
      left = minLeft;
    }

    const minTop = oy + margin;
    const maxTop = oy + vh - bh - margin;
    let top = aBottom + gap;
    if (top > maxTop) {
      const above = aTop - bh - gap;
      if (above >= minTop) {
        top = above;
      } else {
        top = Math.max(minTop, maxTop);
      }
    }
    if (top < minTop) {
      top = minTop;
    }

    return { left: Math.round(left), top: Math.round(top) };
  }

  async function copyToClipboard(text) {
    const value = String(text || "");
    if (!value) return false;
    try {
      if (root.navigator?.clipboard?.writeText) {
        await root.navigator.clipboard.writeText(value);
        return true;
      }
    } catch {
      // Fall through to execCommand fallback
    }
    try {
      const doc = root.document;
      if (!doc?.body) return false;
      const ta = doc.createElement("textarea");
      ta.value = value;
      ta.setAttribute("readonly", "");
      ta.style.position = "fixed";
      ta.style.left = "-9999px";
      ta.style.opacity = "0";
      doc.body.appendChild(ta);
      ta.select();
      const ok = doc.execCommand("copy");
      ta.remove();
      return Boolean(ok);
    } catch {
      return false;
    }
  }

  function el(doc, tag, className, text) {
    const node = doc.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function renderTranslationBlock(doc, tr, opts = {}) {
    if (!tr) return null;
    const wrap = el(doc, "section", "hy-tr-card");

    const head = el(doc, "div", "hy-section-head");
    head.appendChild(el(doc, "span", "hy-section-title", "Translation"));
    if (tr.translation) {
      const copyBtn = el(doc, "button", "hy-btn hy-btn-ghost hy-btn-xs", "Copy");
      copyBtn.type = "button";
      copyBtn.addEventListener("click", async () => {
        const ok = await copyToClipboard(tr.translation);
        copyBtn.textContent = ok ? "Copied ✓" : "Copy failed";
        setTimeout(() => {
          copyBtn.textContent = "Copy";
        }, 1400);
      });
      head.appendChild(copyBtn);
    }
    wrap.appendChild(head);

    if (tr.status === "translated") {
      const segments = Array.isArray(tr.segments) ? tr.segments : [];
      if (segments.length > 1 && opts.bilingual !== false) {
        const list = el(doc, "div", "hy-bi-list");
        for (const seg of segments) {
          const item = el(doc, "div", `hy-bi-item${seg.line_break ? " hy-line-start" : ""}`);
          const srcText = `${seg.prefix || ""}${seg.source || ""}`;
          item.appendChild(el(doc, "div", "hy-bi-src", srcText));
          item.appendChild(el(doc, "div", "hy-bi-zh", seg.translation || ""));
          list.appendChild(item);
        }
        wrap.appendChild(list);
      } else {
        wrap.appendChild(el(doc, "div", "hy-tr-text", tr.translation || ""));
      }
    } else {
      const msg = el(
        doc,
        "div",
        "hy-muted-msg",
        tr.message || `Translation unavailable (${tr.status || "error"}).`
      );
      wrap.appendChild(msg);
      if (opts.onOpenOptions && (tr.status === "online_disabled" || tr.status === "not_configured")) {
        const optBtn = el(doc, "button", "hy-btn hy-btn-sm hy-mt-6", "Open Extension Options");
        optBtn.type = "button";
        optBtn.addEventListener("click", () => opts.onOpenOptions());
        wrap.appendChild(optBtn);
      }
    }

    const prov = [tr.provenance || "translation", tr.provider || "none", tr.network || "offline"]
      .filter(Boolean)
      .join(" · ");
    wrap.appendChild(el(doc, "div", "hy-foot-meta", prov));
    return wrap;
  }

  function renderStructuredContent(doc, structured, initialLimit) {
    const container = el(doc, "div", "hy-structured");

    // Phonetics row
    const phonetics = Array.isArray(structured?.phonetics) ? structured.phonetics : [];
    if (phonetics.length > 0) {
      const phRow = el(doc, "div", "hy-phonetics");
      for (const ph of phonetics) {
        const pill = el(doc, "span", "hy-phonetic-pill");
        const label = ph.label ? `${ph.label} ` : "";
        pill.textContent = `${label}${ph.ipa || ""}`.trim();
        phRow.appendChild(pill);
      }
      container.appendChild(phRow);
    }

    const groups = Array.isArray(structured?.groups) ? structured.groups : [];
    for (const grp of groups) {
      const grpEl = el(doc, "div", "hy-pos-group");
      const senses = Array.isArray(grp.senses) ? grp.senses : [];
      if (grp.pos || senses.length > 0) {
        const grpHead = el(doc, "div", "hy-pos-head");
        if (grp.pos) grpHead.appendChild(el(doc, "span", "hy-pos-badge", grp.pos));
        grpHead.appendChild(
          el(doc, "span", "hy-pos-count", `${senses.length} sense${senses.length === 1 ? "" : "s"}`)
        );
        grpEl.appendChild(grpHead);
      }

      const list = el(doc, "ol", "hy-sense-list");
      const hiddenItems = [];
      const limit = initialLimit > 0 ? initialLimit : senses.length;

      senses.forEach((sense, idx) => {
        const li = el(doc, "li", "hy-sense-item");
        if (idx >= limit) {
          li.classList.add("hy-hidden");
          hiddenItems.push(li);
        }
        if (sense.definition_en) {
          li.appendChild(el(doc, "div", "hy-def-en", sense.definition_en));
        }
        if (sense.definition_zh) {
          li.appendChild(el(doc, "div", "hy-def-zh", sense.definition_zh));
        }
        const examples = Array.isArray(sense.examples) ? sense.examples : [];
        if (examples.length > 0) {
          const exList = el(doc, "div", "hy-examples");
          for (const ex of examples.slice(0, 2)) {
            const exRow = el(doc, "div", "hy-example");
            if (ex.en) exRow.appendChild(el(doc, "div", "hy-ex-en", ex.en));
            if (ex.zh) exRow.appendChild(el(doc, "div", "hy-ex-zh", ex.zh));
            exList.appendChild(exRow);
          }
          li.appendChild(exList);
        }
        list.appendChild(li);
      });

      grpEl.appendChild(list);

      if (hiddenItems.length > 0) {
        const moreBtn = el(
          doc,
          "button",
          "hy-btn hy-btn-ghost hy-btn-xs hy-more-btn",
          `Show all ${senses.length} senses (+${hiddenItems.length})`
        );
        moreBtn.type = "button";
        let expanded = false;
        moreBtn.addEventListener("click", () => {
          expanded = !expanded;
          for (const li of hiddenItems) {
            li.classList.toggle("hy-hidden", !expanded);
          }
          moreBtn.textContent = expanded
            ? "Collapse extra senses"
            : `Show all ${senses.length} senses (+${hiddenItems.length})`;
        });
        grpEl.appendChild(moreBtn);
      }

      container.appendChild(grpEl);
    }

    // Optional compact extras: synonyms, phrases, etymology
    const synonyms = Array.isArray(structured?.synonyms) ? structured.synonyms : [];
    if (synonyms.length > 0) {
      const box = el(doc, "div", "hy-extra-row");
      box.appendChild(el(doc, "span", "hy-extra-label", "Synonyms: "));
      box.appendChild(el(doc, "span", "hy-extra-val", synonyms.slice(0, 8).join(", ")));
      container.appendChild(box);
    }
    const phrases = Array.isArray(structured?.phrases) ? structured.phrases : [];
    if (phrases.length > 0) {
      const box = el(doc, "div", "hy-extra-row");
      box.appendChild(el(doc, "span", "hy-extra-label", "Phrases: "));
      box.appendChild(el(doc, "span", "hy-extra-val", phrases.slice(0, 6).join(" · ")));
      container.appendChild(box);
    }
    const etymology = Array.isArray(structured?.etymology) ? structured.etymology : [];
    if (etymology.length > 0) {
      const box = el(doc, "div", "hy-extra-row");
      box.appendChild(el(doc, "span", "hy-extra-label", "Origin: "));
      box.appendChild(el(doc, "span", "hy-extra-val", etymology[0]));
      container.appendChild(box);
    }

    return container;
  }

  function renderHitCard(doc, hit, opts = {}) {
    const startsCollapsed = Boolean(opts.collapsed);
    const senseLimit = opts.senseLimit ?? 3;
    const hasStructured = hit?.structured?.status === "structured" && (hit.structured.total_senses || 0) > 0;
    let viewMode = hasStructured ? "structured" : "raw";

    const card = el(doc, "article", `hy-hit-card${startsCollapsed ? " hy-collapsed" : ""}`);

    const head = el(doc, "div", "hy-hit-head");
    const headLeft = el(doc, "div", "hy-hit-head-left");
    const chev = el(doc, "span", "hy-chev", startsCollapsed ? "▸" : "▾");
    const hw = el(doc, "strong", "hy-headword", hit.headword || "");
    headLeft.appendChild(chev);
    headLeft.appendChild(hw);

    const headRight = el(doc, "div", "hy-hit-head-right");
    headRight.appendChild(el(doc, "span", "hy-source-pill", hit.source_name || "Dictionary"));
    if (hasStructured) {
      const rawBtn = el(doc, "button", "hy-btn hy-btn-ghost hy-btn-xs", "Raw");
      rawBtn.type = "button";
      rawBtn.title = "Toggle complete raw entry text";
      rawBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        viewMode = viewMode === "structured" ? "raw" : "structured";
        rawBtn.textContent = viewMode === "structured" ? "Raw" : "Structured";
        renderBody();
      });
      headRight.appendChild(rawBtn);
    }
    head.appendChild(headLeft);
    head.appendChild(headRight);

    const body = el(doc, "div", `hy-hit-body${startsCollapsed ? " hy-hidden" : ""}`);

    function renderBody() {
      body.replaceChildren();
      if (viewMode === "structured" && hasStructured) {
        body.appendChild(renderStructuredContent(doc, hit.structured, senseLimit));
      } else {
        const pre = el(doc, "pre", "hy-raw-pre", hit.raw || "");
        body.appendChild(pre);
      }

      const meta = [hit.source_name || "Dictionary"];
      if (hit.match_kind === "inflection" && hit.matched_via) {
        meta.push(`inflection → ${hit.matched_via}`);
      } else if (hit.match_kind === "phrase_fallback" && hit.matched_via) {
        meta.push(`phrase → ${hit.matched_via}`);
      }
      if (hit.redirect === "followed" && hit.redirected_from) {
        meta.push(`from ${hit.redirected_from}`);
      } else if (hit.redirect && hit.redirect !== "none") {
        meta.push(`redirect: ${hit.redirect}`);
      }
      if (!hasStructured) {
        meta.push("raw fallback");
      }
      body.appendChild(el(doc, "div", "hy-foot-meta", meta.join(" · ")));
    }

    renderBody();

    head.addEventListener("click", () => {
      const collapsed = card.classList.toggle("hy-collapsed");
      body.classList.toggle("hy-hidden", collapsed);
      chev.textContent = collapsed ? "▸" : "▾";
    });

    card.appendChild(head);
    card.appendChild(body);
    return card;
  }

  function renderAiBlock(doc, res) {
    const box = el(doc, "section", "hy-ai-output");
    const badgeRow = el(doc, "div", "hy-section-head");
    badgeRow.appendChild(el(doc, "span", "hy-ai-badge", "AI Supplement · Not dictionary text"));

    const sections = Array.isArray(res?.output?.sections) ? res.output.sections : [];
    if (res?.status === "ok" && sections.length > 0) {
      const copyBtn = el(doc, "button", "hy-btn hy-btn-ghost hy-btn-xs", "Copy");
      copyBtn.type = "button";
      copyBtn.addEventListener("click", async () => {
        const plain = sections
          .map((s) => {
            const lines = [s.title ? `## ${s.title}` : "", s.summary || ""];
            for (const it of s.items || []) lines.push(`- ${it}`);
            if (s.notes) lines.push(s.notes);
            return lines.filter(Boolean).join("\n");
          })
          .join("\n\n");
        const ok = await copyToClipboard(plain);
        copyBtn.textContent = ok ? "Copied ✓" : "Copy failed";
        setTimeout(() => {
          copyBtn.textContent = "Copy";
        }, 1400);
      });
      badgeRow.appendChild(copyBtn);
    }
    box.appendChild(badgeRow);

    if (res?.status === "ok" && sections.length > 0) {
      for (const sec of sections) {
        const secEl = el(doc, "div", "hy-ai-sec");
        if (sec.title) secEl.appendChild(el(doc, "div", "hy-ai-sec-title", sec.title));
        if (sec.summary) secEl.appendChild(el(doc, "div", "hy-ai-sec-summary", sec.summary));
        if (Array.isArray(sec.items) && sec.items.length > 0) {
          const ul = el(doc, "ul", "hy-ai-sec-list");
          for (const item of sec.items) {
            ul.appendChild(el(doc, "li", "", item));
          }
          secEl.appendChild(ul);
        }
        if (sec.notes) secEl.appendChild(el(doc, "div", "hy-ai-sec-notes", sec.notes));
        box.appendChild(secEl);
      }
    } else {
      box.appendChild(
        el(
          doc,
          "div",
          "hy-muted-msg",
          res?.message || `AI supplement unavailable (${res?.status || "error"}).`
        )
      );
    }

    const metaParts = [res?.mode === "bridge" ? "desktop bridge" : "standalone"];
    if (res?.profile_name) metaParts.push(res.profile_name);
    if (res?.model) metaParts.push(res.model);
    if (res?.cached) metaParts.push("cached");
    box.appendChild(el(doc, "div", "hy-foot-meta", metaParts.join(" · ")));
    return box;
  }

  root.__HY_SHARED__ = Object.freeze({
    AI_TASKS,
    TARGET_LANGUAGES,
    DEFAULT_IMMERSIVE_STYLE,
    normalizeImmersiveStyle,
    applyImmersiveBlockStyle,
    getExt,
    sendMessage,
    normalizeSelectionText,
    detectScriptLang,
    isPrimarilyChineseText,
    isTranslatableParagraph,
    isMacPlatform,
    isIOSDevice,
    isMobileDevice,
    formatShortcut,
    matchesShortcut,
    shortcutFromKeyEvent,
    isHostBlocked,
    clampPopoverPosition,
    copyToClipboard,
    el,
    renderTranslationBlock,
    renderHitCard,
    renderAiBlock,
  });
})(globalThis);
