/* Push-4 landing page: progressive enhancement over plain HTML. */
(() => {
  "use strict";

  document.documentElement.classList.add("js");

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  // ------------------------------------------------------------------ syntax highlighting
  const P4_WORDS = new Set(
    "device palette layer combo color idle press tap hold repeat macro none off media mouse type wait keydown keyup bootloader click move scroll down up next prev previous to toggle while".split(" "),
  );
  const P4_EFFECTS = new Set("solid breathe rainbow gradient flash fade ripple dim".split(" "));
  const P4_MODIFIERS = new Set("cmd command gui win meta super ctrl control alt opt option shift rcmd rgui rctrl ralt ropt rshift".split(" "));
  const P4_KEYS = new Set(
    "enter return esc escape backspace tab space minus equal lbracket rbracket backslash semicolon quote grave comma period dot slash capslock printscreen scrolllock pause insert home pageup delete end pagedown left right".split(" "),
  );
  const P4_MEDIA = new Set(
    "play_pause play pause next prev previous stop eject fast_forward rewind mute volume_up volume_down brightness_up brightness_down white black".split(" "),
  );
  const P4_TOKEN =
    /(#[0-9a-fA-F]{6}(?![A-Za-z0-9_])|#[^\n]*|"(?:\\.|[^"\\])*"|\b(?:device|palette|layer|combo|color|idle|press|tap|hold|repeat|macro|none|off|media|mouse|type|wait|keydown|keyup|bootloader|click|move|scroll|down|up|next|prev|previous|to|toggle|while|solid|breathe|rainbow|gradient|flash|fade|ripple|dim)\b|\b(?:cmd|command|gui|win|meta|super|ctrl|control|alt|opt|option|shift|rcmd|rgui|rctrl|ralt|ropt|rshift|enter|return|esc|escape|backspace|tab|space|minus|equal|lbracket|rbracket|backslash|semicolon|quote|grave|comma|period|dot|slash|capslock|printscreen|scrolllock|pause|insert|home|pageup|delete|end|pagedown|left|right|play_pause|play|pause|next|prev|previous|stop|eject|fast_forward|rewind|mute|volume_up|volume_down|brightness_up|brightness_down|white|black)\b|\bk[1-4]\b|\b0x[0-9a-fA-F]+\b|\b\d+(?:ms|s|%)?\b)/g;

  const escapeHtml = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

  function p4TokenClass(token) {
    if (token.startsWith("#")) {
      return /^#[0-9a-fA-F]{6}(?![A-Za-z0-9_])$/.test(token) ? "tok-col" : "tok-c";
    }
    if (token.startsWith('"')) return "tok-s";
    if (/^(?:0x[0-9a-fA-F]+|\d+(?:ms|s|%)?)$/.test(token)) return "tok-n";
    if (P4_EFFECTS.has(token)) return "tok-e";
    if (P4_MODIFIERS.has(token) || P4_KEYS.has(token) || /^k[1-4]$/.test(token)) return "tok-key";
    if (P4_MEDIA.has(token)) return "tok-m";
    if (P4_WORDS.has(token)) return "tok-k";
    return "";
  }

  function highlightP4(source) {
    let html = "";
    for (const line of source.split("\n")) {
      let out = "";
      let last = 0;
      line.replace(P4_TOKEN, (match, _group, offset) => {
        out += escapeHtml(line.slice(last, offset));
        const cls = p4TokenClass(match);
        out += cls ? `<span class="${cls}">${escapeHtml(match)}</span>` : escapeHtml(match);
        last = offset + match.length;
        return match;
      });
      out += escapeHtml(line.slice(last));
      html += out + "\n";
    }
    return html.replace(/\n$/, "");
  }

  $$(".code-p4").forEach((block) => {
    if (!block.innerHTML.trim()) return;
    block.innerHTML = highlightP4(block.textContent);
  });

  // ------------------------------------------------------------------ copy buttons
  async function writeClipboard(text) {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch {
        /* fall through to the selection fallback */
      }
    }
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch {
      ok = false;
    }
    area.remove();
    return ok;
  }

  $$(".copy-btn").forEach((button) => {
    const original = button.textContent;
    button.addEventListener("click", async () => {
      let text = "";
      if (button.dataset.copy) {
        const target = document.getElementById(button.dataset.copy);
        text = target ? target.textContent : "";
      } else {
        const wrapper = button.closest(".code-wrap, .editor-window, .terminal");
        const pre = wrapper ? wrapper.querySelector("pre") : null;
        text = pre ? pre.textContent : "";
      }
      const ok = await writeClipboard(text);
      button.textContent = ok ? "Copied" : "Press Ctrl+C";
      button.classList.toggle("copied", ok);
      window.setTimeout(() => {
        button.textContent = original;
        button.classList.remove("copied");
      }, 1600);
    });
  });

  // ------------------------------------------------------------------ install commands
  function initInstallCommands() {
    $$("[data-install-cmd]").forEach((root) => {
      const tabs = $$(".os-tab", root);
      const panels = $$("[data-os-panel]", root);
      if (!tabs.length) return;
      const choose = (os) => {
        tabs.forEach((tab) => {
          const on = tab.dataset.os === os;
          tab.setAttribute("aria-selected", String(on));
          tab.tabIndex = on ? 0 : -1;
        });
        panels.forEach((panel) => {
          panel.hidden = panel.dataset.osPanel !== os;
        });
      };
      tabs.forEach((tab, index) => {
        tab.addEventListener("click", () => choose(tab.dataset.os));
        tab.addEventListener("keydown", (event) => {
          if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
          event.preventDefault();
          const next = tabs[(index + (event.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length];
          next.focus();
          choose(next.dataset.os);
        });
      });
      const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || navigator.userAgent || "";
      choose(/win/i.test(platform) ? "windows" : "unix");
    });
  }
  initInstallCommands();

  // ------------------------------------------------------------------ header and reveals
  const header = $("#site-header");
  if (header) {
    const onScroll = () => header.classList.toggle("scrolled", window.scrollY > 8);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
  }

  const revealItems = $$(".reveal");
  if ("IntersectionObserver" in window && !reducedMotion.matches) {
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-visible");
            observer.unobserve(entry.target);
          }
        }
      },
      { rootMargin: "0px 0px -7% 0px", threshold: 0.06 },
    );
    revealItems.forEach((item) => observer.observe(item));
  } else {
    revealItems.forEach((item) => item.classList.add("is-visible"));
  }

  // ------------------------------------------------------------------ hero: the default layout, live
  // The 275-byte config the firmware ships with (examples/default.p4). The
  // preview below reads this blob just like the engine does.
  const DEFAULT_HEX =
    "5034010413017ef928a0000a0050ff0100000d2a00021e0050ff000072007c008600980000ff3c0100002a0a00021e00ff3c0000a500af00b9009800ffc80001002a210000021effc8000000c700d500e3009800b400ff01001e002a00021eb400ff0000f100ff000d01980004b600000500016c0070000004cd000001780070000004b500000182007000000c0000000afa0afa0a640d00028c0000009000000004ea000001a10070000004e2000001ab0070000004e9000001b500700000010806000208060001bf00c30000010819000208190001cd00d1000001081d0002081d0001db00df000001082c0002082c0001e900ed0000010a2100020a210001f700fb00000109140002091400010501090100";

  function initHero() {
    const board = $("#hero-board");
    const keysRoot = $("#hero-keys");
    if (!board || !keysRoot) return;

    const bytes = Uint8Array.from(DEFAULT_HEX.match(/../g), (h) => parseInt(h, 16));
    const u16 = (o) => bytes[o] | (bytes[o + 1] << 8);
    const rec = (l) => 12 + 24 * l;
    const bindOf = (l, k) => u16(rec(l) + 16 + 2 * k);
    const layerCount = bytes[3];
    const tappingMs = bytes[8] * 5;
    const HOLD_MS = 3000;
    const layerNames = ["media", "volume", "edit", "system"];
    const hex = (arr) => "#" + arr.map((v) => v.toString(16).padStart(2, "0")).join("");
    const modsText = (m) => `${m & 1 ? "⌃" : ""}${m & 4 ? "⌥" : ""}${m & 2 ? "⇧" : ""}${m & 8 ? "⌘" : ""}`;
    const KEY_USAGE = { 0x06: "C", 0x19: "V", 0x1d: "Z", 0x2c: "Space", 0x21: "4", 0x14: "Q" };
    const MEDIA_LABEL = { 0xb6: "prev", 0xcd: "⏯", 0xb5: "next", 0xea: "vol −", 0xe2: "mute", 0xe9: "vol +" };
    const MEDIA_ACTION = { 0xb6: "previous track", 0xcd: "play/pause", 0xb5: "next track", 0xea: "volume down", 0xe2: "mute", 0xe9: "volume up" };
    const opLen = (o) => {
      const c = bytes[o];
      return c === 11 ? 2 + bytes[o + 1] : ({ 0: 1, 1: 3, 2: 3, 3: 3, 4: 3, 5: 1, 6: 2, 7: 2, 8: 3, 9: 2, 10: 2, 12: 3, 13: 1 })[c] || 1;
    };
    const layerRgb = (l) => [bytes[rec(l)], bytes[rec(l) + 1], bytes[rec(l) + 2]];
    const idleRgb = (l) => [bytes[rec(l) + 5], bytes[rec(l) + 6], bytes[rec(l) + 7]];
    const pressRgb = (l) => [bytes[rec(l) + 11], bytes[rec(l) + 12], bytes[rec(l) + 13]];
    const pressMs = (l) => Math.max(10, bytes[rec(l) + 10] * 10);
    const boost = (v) => Math.round(255 * Math.sqrt(Math.min(255, Math.max(0, v)) / 255));

    function bindingInfo(layer, key) {
      const b = bindOf(layer, key);
      if (bytes[b] === 1) {
        const p = u16(b + 1);
        const code = bytes[p];
        if (code === 4 || code === 3) {
          const usage = u16(p + 1);
          return { pair: false, main: MEDIA_LABEL[usage] || "media", sub: usage === 0xcd ? "play/pause" : "media", action: `media ${MEDIA_ACTION[usage] || "key"}` };
        }
        if (code === 1) {
          const label = modsText(bytes[p + 1]) + (KEY_USAGE[bytes[p + 2]] || "?");
          return { pair: false, main: label, sub: "shortcut", action: `shortcut ${label}` };
        }
        return { pair: false, main: "action", sub: "", action: "action" };
      }
      // A tap-hold binding: tap press at +1, hold press at +5.
      const tap = u16(b + 1);
      const hold = u16(b + 5);
      if (bytes[tap] === 12 && bytes[tap + 1] === 0) {
        let wait = 0;
        for (let o = hold; o < bytes.length && bytes[o] === 10; o += opLen(o)) wait += bytes[o + 1] * 5;
        return { pair: true, main: "layer →", sub: "hold: boot", tapAction: "layer next", holdMs: wait, action: "hold: bootloader" };
      }
      return { pair: true, main: "tap / hold", sub: "two actions", tapAction: "tap", holdMs: 0, action: "tap or hold" };
    }

    const layerCodeAll = [
      [
        "layer media color #0050ff",
        "  idle solid(dim(layer))",
        "  press fade(300ms) {",
        "  k1 media prev",
        "  k2 media play_pause",
        "  k3 media next",
        "  k4 tap layer next | hold { wait 3s  bootloader }",
        "}",
      ],
      [
        "layer volume color #00ff3c",
        "  idle solid(dim(layer))",
        "  press fade(300ms) {",
        "  k1 media volume_down",
        "  k2 media mute",
        "  k3 media volume_up",
        "  k4 tap layer next | hold { wait 3s  bootloader }",
        "}",
      ],
      [
        "layer edit color #ffc800",
        "  idle solid(dim(layer))",
        "  press fade(300ms) {",
        "  k1 cmd+c",
        "  k2 cmd+v",
        "  k3 cmd+z",
        "  k4 tap layer next | hold { wait 3s  bootloader }",
        "}",
      ],
      [
        "layer system color #b400ff",
        "  idle solid(dim(layer))",
        "  press fade(300ms) {",
        "  k1 cmd+space",
        "  k2 cmd+shift+4",
        "  k3 ctrl+cmd+q",
        "  k4 tap layer next | hold { wait 3s  bootloader }",
        "}",
      ],
    ];

    const keyEls = $$(".key", keysRoot);
    const codeEl = $("#hero-code");
    const layerLabel = $("#hero-layer-label");
    const layerDot = $("#hero-layer-dot");
    const statusEl = $("#hero-status");

    const state = {
      layer: 0,
      booting: false,
      bootStart: 0,
      keys: keyEls.map(() => ({ down: false, level: 0, pressedAt: 0, holdStarted: false, pair: false })),
      lastFrame: performance.now(),
    };

    function setStatus(html) {
      statusEl.innerHTML = html;
    }

    function setLayer(layer) {
      state.layer = layer;
      layerLabel.textContent = `Layer ${layer + 1} · ${layerNames[layer]}`;
      const color = hex(layerRgb(layer));
      layerDot.style.background = color;
      layerDot.style.color = color;
      codeEl.innerHTML = highlightP4(layerCodeAll[layer].join("\n"));
      keyEls.forEach((el, k) => {
        const info = bindingInfo(layer, k);
        const cap = $(".cap", el);
        $("b", cap).textContent = info.main;
        $("small", cap).textContent = info.sub;
        el.setAttribute("aria-label", `Key ${k + 1}: ${info.pair ? "tap for next layer, hold for bootloader" : info.action}`);
      });
    }

    function startBootloader(now) {
      state.booting = true;
      state.bootStart = now;
      board.classList.add("is-booting");
      state.keys.forEach((key) => {
        key.holdStarted = false;
      });
      setStatus("<b>Bootloader mode</b> — simulated, as if key 4 was held for 3.2 s. The board would restart here.");
    }

    function finishBoot(now) {
      state.booting = false;
      board.classList.remove("is-booting");
      state.keys.forEach((key, k) => {
        key.down = false;
        key.holdStarted = false;
        key.level = 0;
        keyEls[k].classList.remove("is-down");
      });
      setLayer(0);
      setStatus(`Back on layer 1 · <b>media</b> after the simulated reboot`);
      void now;
    }

    function press(k) {
      const key = state.keys[k];
      if (!key || key.down || state.booting) return;
      const now = performance.now();
      const info = bindingInfo(state.layer, k);
      key.down = true;
      key.level = 1;
      key.pressedAt = now;
      key.holdStarted = false;
      key.pair = info.pair;
      keyEls[k].classList.add("is-down");
      if (info.pair) {
        setStatus(`Key ${k + 1} down — release before ${tappingMs} ms for a <b>tap</b>, or keep holding for the bootloader`);
      } else {
        setStatus(`Key ${k + 1} → <b>${escapeHtml(info.action)}</b>`);
      }
    }

    function release(k) {
      const key = state.keys[k];
      if (!key || !key.down) return;
      const now = performance.now();
      key.down = false;
      keyEls[k].classList.remove("is-down");
      if (state.booting) return;
      if (key.pair) {
        const held = now - key.pressedAt;
        if (!key.holdStarted && held < tappingMs) {
          setLayer((state.layer + 1) % layerCount);
          setStatus(`Tap → layer ${state.layer + 1} · <b>${layerNames[state.layer]}</b>`);
        } else if (!key.holdStarted) {
          setStatus("Hold released before 3 s — <b>nothing happens</b>");
        } else {
          setStatus("Hold released early — the hold program is <b>cancelled</b>");
        }
      }
      key.holdStarted = false;
    }

    keyEls.forEach((el, k) => {
      el.addEventListener("pointerdown", (event) => {
        event.preventDefault();
        if (el.setPointerCapture) {
          try {
            el.setPointerCapture(event.pointerId);
          } catch {
            /* ignore */
          }
        }
        press(k);
      });
      el.addEventListener("pointerup", () => release(k));
      el.addEventListener("pointercancel", () => release(k));
      el.addEventListener("lostpointercapture", () => release(k));
      el.addEventListener("keydown", (event) => {
        if ((event.key === " " || event.key === "Enter") && !event.repeat) {
          event.preventDefault();
          press(k);
        }
      });
      el.addEventListener("keyup", (event) => {
        if (event.key === " " || event.key === "Enter") {
          event.preventDefault();
          release(k);
        }
      });
    });

    window.addEventListener("keydown", (event) => {
      if (event.repeat || event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.target.closest("input, textarea, select, [contenteditable]")) return;
      const k = "1234".indexOf(event.key);
      if (k >= 0) {
        event.preventDefault();
        press(k);
      }
    });
    window.addEventListener("keyup", (event) => {
      const k = "1234".indexOf(event.key);
      if (k >= 0) release(k);
    });
    window.addEventListener("blur", () => {
      state.keys.forEach((_, k) => release(k));
    });

    function frame(now) {
      const dt = Math.min(100, now - state.lastFrame);
      state.lastFrame = now;
      const layer = state.layer;

      if (state.booting && now - state.bootStart > 1400) {
        finishBoot(now);
      }

      state.keys.forEach((key, k) => {
        const el = keyEls[k];
        const led = $(".led", el);
        const bar = $(".hold i", el);
        const info = bindingInfo(layer, k);

        if (!state.booting && key.down && info.pair) {
          const held = now - key.pressedAt;
          if (!key.holdStarted && held >= tappingMs) {
            key.holdStarted = true;
            setStatus("Hold started — keep holding for 3 s to reach the <b>bootloader</b>");
          }
          if (key.holdStarted && held >= tappingMs + (info.holdMs || HOLD_MS)) {
            startBootloader(now);
          }
        }

        if (!key.down) {
          key.level = Math.max(0, key.level - dt / pressMs(layer));
        } else if (!info.pair) {
          key.level = 1;
        } else {
          key.level = 1;
        }

        let rgb;
        if (state.booting) {
          rgb = [255, 110, 20];
        } else {
          const idle = idleRgb(layer);
          const press = pressRgb(layer);
          rgb = [0, 1, 2].map((i) => boost(idle[i] + (press[i] - idle[i]) * key.level));
        }
        led.style.background = `rgb(${rgb.join(",")})`;
        led.style.boxShadow = key.level > 0.02 || state.booting ? `0 0 16px 3px rgba(${rgb.join(",")},${state.booting ? 0.65 : 0.55 * key.level + 0.2})` : "0 0 0 rgba(0,0,0,0)";

        let progress = 0;
        if (!state.booting && key.down && info.pair) {
          progress = Math.min(1, (now - key.pressedAt) / (tappingMs + (info.holdMs || HOLD_MS)));
        }
        bar.style.width = `${progress * 100}%`;
        el.classList.toggle("is-booting", state.booting);
      });

      window.requestAnimationFrame(frame);
    }

    setLayer(0);
    setStatus("Layer 1 of 4 · <b>media</b> — tap a key, or press 1–4");
    window.requestAnimationFrame(frame);
  }
  initHero();

  // ------------------------------------------------------------------ tabs helper
  function initTabs(tabs, panels, tabKey, panelKey) {
    if (!tabs.length) return;
    const select = (key, focus) => {
      tabs.forEach((tab) => {
        const on = tab.dataset[tabKey] === key;
        tab.setAttribute("aria-selected", String(on));
        tab.tabIndex = on ? 0 : -1;
        if (on && focus) tab.focus();
      });
      panels.forEach((panel) => {
        panel.hidden = panel.dataset[panelKey] !== key;
      });
    };
    const initial = tabs.find((tab) => tab.getAttribute("aria-selected") === "true") || tabs[0];
    tabs.forEach((tab, index) => {
      tab.addEventListener("click", () => select(tab.dataset[tabKey], false));
      tab.addEventListener("keydown", (event) => {
        let nextIndex = null;
        if (event.key === "ArrowRight") nextIndex = (index + 1) % tabs.length;
        if (event.key === "ArrowLeft") nextIndex = (index - 1 + tabs.length) % tabs.length;
        if (event.key === "Home") nextIndex = 0;
        if (event.key === "End") nextIndex = tabs.length - 1;
        if (nextIndex === null) return;
        event.preventDefault();
        select(tabs[nextIndex].dataset[tabKey], true);
      });
    });
    select(initial.dataset[tabKey], false);
  }

  initTabs($$(".lab-tab"), $$("[data-lab-panel]"), "lab", "labPanel");
  initTabs($$(".editor-tab"), $$("[data-editor-panel]"), "editorTab", "editorPanel");

  // ------------------------------------------------------------------ language lab widgets
  function initLab() {
    // Layers
    const layerNext = $("#layer-stage-next");
    if (layerNext) {
      const colors = ["#0050ff", "#ffc800"];
      const layers = [
        {
          name: "media",
          labels: [
            ["prev", "media"],
            ["play/pause", "media"],
            ["next", "media"],
            ["layer →", "hold: boot"],
          ],
          note: 'Both layers sit in one file. Each has its own <code>color</code>, <code>idle</code> and <code>press</code> effect. Tap key 4 on <code>media</code>: the next layer takes over.',
        },
        {
          name: "edit",
          labels: [
            ["⌘C", "shortcut"],
            ["⌘V", "shortcut"],
            ["⌘Z", "shortcut"],
            ["layer →", "next"],
          ],
          note: 'Same four keys, different jobs. On <code>edit</code>, <code>idle solid(dim(layer))</code> keeps the amber keys dim until pressed; <code>press ripple(300ms, white)</code> sends a wave across them.',
        },
      ];
      let current = 0;
      const draw = () => {
        const layer = layers[current];
        $$("[data-layer-key]", $("#layer-stage-board")).forEach((key, i) => {
          key.style.setProperty("--led", colors[current]);
          $("b", key).textContent = layer.labels[i][0];
          $("small", key).textContent = layer.labels[i][1];
        });
        $("#layer-stage-label").textContent = `Layer ${current + 1} · ${layer.name}`;
        $("#layer-stage-note").innerHTML = layer.note;
      };
      layerNext.addEventListener("click", () => {
        current = (current + 1) % layers.length;
        draw();
      });
      draw();
    }

    // Tap and hold
    const range = $("#tap-hold-range");
    if (range) {
      const label = $("#tap-hold-label");
      const cursor = $("#tap-hold-cursor");
      const out = $("#tap-hold-out");
      const message = (ms) => {
        if (ms < 200) {
          return `${ms} ms: released before 200 ms, so it is a <b>tap</b>. The next layer becomes active.`;
        }
        if (ms < 3200) {
          return `${ms} ms: the hold action starts at 200 ms and the macro is waiting. Letting go now <b>cancels it</b>: nothing happens.`;
        }
        return `${ms} ms: at 3.2 s the macro reaches <code>bootloader</code>. The chip jumps to the USB bootloader.`;
      };
      // Every message sits in the same grid cell, and only the current one is
      // visible, so the box is always as tall as the longest. Otherwise the text
      // would change line count mid-drag and move the slider under the finger.
      out.classList.add("stack");
      out.innerHTML = [190, 3190, 3500]
        .map((ms) => `<span aria-hidden="true">${message(ms)}</span>`)
        .join("");
      const live = document.createElement("span");
      out.append(live);
      const draw = () => {
        const ms = Number(range.value);
        label.textContent = `${ms} ms`;
        cursor.style.left = `${(ms / 3500) * 100}%`;
        live.innerHTML = message(ms);
      };
      range.addEventListener("input", draw);
      draw();
    }

    // Combos
    const comboTimers = [];
    const comboKeys = $$("#combo-board .mini-key");
    const comboOut = $("#combo-out");
    const comboLabel = $("#combo-stage-label");
    const comboBoard = $("#combo-board");
    const clearCombo = () => {
      while (comboTimers.length) window.clearTimeout(comboTimers.pop());
      comboKeys.forEach((key) => key.classList.remove("is-down", "is-combo"));
      comboLabel.textContent = "combo_term 50ms";
    };
    $$("[data-combo-play]").forEach((button) => {
      button.addEventListener("click", () => {
        clearCombo();
        if (button.dataset.comboPlay === "together") {
          comboLabel.textContent = "together · within 50 ms";
          comboKeys[0].classList.add("is-down");
          comboKeys[2].classList.add("is-down");
          comboOut.innerHTML = "Both keys land inside the <code>combo_term</code> window. The engine holds them for a moment…";
          comboTimers.push(
            window.setTimeout(() => {
              comboKeys[0].classList.add("is-combo");
              comboKeys[2].classList.add("is-combo");
              comboOut.innerHTML = "Both keys were part of <code>k1+k3</code>, so one action fires: <b>media mute</b>. Neither key acts alone.";
            }, 520),
          );
          comboTimers.push(
            window.setTimeout(() => {
              comboKeys.forEach((key) => key.classList.remove("is-down", "is-combo"));
              comboLabel.textContent = "combo fired";
            }, 1700),
          );
        } else {
          comboLabel.textContent = "too slow";
          comboKeys[0].classList.add("is-down");
          comboOut.innerHTML = "k1 went down first. Because k1 belongs to a combo, it waits for the combo window…";
          comboTimers.push(
            window.setTimeout(() => {
              comboKeys[0].classList.remove("is-down");
              comboKeys[2].classList.add("is-down");
              comboOut.innerHTML = "More than 50 ms later, k3 arrives. The window has closed: <b>k1 acts alone</b> (previous track) and k3 acts alone (next track). No combo.";
            }, 560),
          );
          comboTimers.push(
            window.setTimeout(() => {
              comboKeys.forEach((key) => key.classList.remove("is-down", "is-combo"));
            }, 1900),
          );
        }
      });
    });

    // Macro
    const macroRun = $("#macro-run");
    if (macroRun) {
      const steps = $$("#macro-steps li");
      const out = $("#macro-out");
      const timers = [];
      let running = false;
      const setStep = (index, status) => {
        steps.forEach((step, i) => {
          step.classList.toggle("is-active", i === index && status === "active");
          step.classList.toggle("is-done", i < index || (i === index && status === "done"));
        });
      };
      macroRun.addEventListener("click", () => {
        if (running) return;
        running = true;
        while (timers.length) window.clearTimeout(timers.pop());
        macroRun.disabled = true;
        macroRun.innerHTML = "Running…";
        steps.forEach((step) => step.classList.remove("is-active", "is-done"));
        const messages = [
          "Step 1: <code>cmd+a</code> selects everything.",
          "Step 2: <code>wait 30ms</code> yields to the engine for six ticks. Other keys can still run.",
          "Step 3: <code>cmd+c</code> copies the selection.",
          'Step 4: <code>type "copied!"</code> sends seven characters, one per tick.',
        ];
        const beat = reducedMotion.matches ? 170 : 500;
        out.innerHTML = "Macro started. One key press, four steps.";
        messages.forEach((message, i) => {
          timers.push(
            window.setTimeout(() => {
              setStep(i, "active");
              out.innerHTML = message;
            }, i * beat),
          );
          timers.push(
            window.setTimeout(() => {
              setStep(i, "done");
            }, i * beat + beat * 0.72),
          );
        });
        timers.push(
          window.setTimeout(() => {
            out.innerHTML = 'Done: everything is selected, copied, and <code>“copied!”</code> has been typed. The engine stayed responsive during the wait.';
            running = false;
            macroRun.disabled = false;
            macroRun.innerHTML = 'Run macro <span aria-hidden="true">▸</span>';
          }, messages.length * beat + 250),
        );
      });
    }
  }
  initLab();

  // ------------------------------------------------------------------ editor completion preview
  function initCompletionDemo() {
    const codeEl = $("#editor-code");
    const docEl = $("#completion-doc");
    if (!codeEl || !docEl) return;
    const items = {
      ripple: {
        label: "ripple",
        sig: "ripple(DURATION[, COLOR])",
        kind: "press LED effect",
        summary: "Send a wave from the pressed key to its neighbours.",
        details: [
          "DURATION is 10 ms to 2.55 s in steps of 10 ms.",
          "Neighbours light more dimly the further they are from the pressed key.",
          "COLOR defaults to the layer colour; omit it to use `layer`.",
        ],
        example: "press ripple(300ms, white)",
      },
      flash: {
        label: "flash",
        sig: "flash(DURATION[, COLOR])",
        kind: "press LED effect",
        summary: "Light the key at full colour for a fixed time.",
        details: [
          "DURATION is 10 ms to 2.55 s in steps of 10 ms.",
          "The key returns to its idle effect after the flash.",
          "COLOR defaults to the layer colour.",
        ],
        example: "press flash(150ms, white)",
      },
      fade: {
        label: "fade",
        sig: "fade(DURATION[, COLOR])",
        kind: "press LED effect",
        summary: "Jump to full colour on press, then fade back to idle.",
        details: [
          "DURATION is 10 ms to 2.55 s in steps of 10 ms.",
          "This is the default press effect when a layer omits `press`.",
          "COLOR defaults to the layer colour.",
        ],
        example: "press fade(300ms)",
      },
      none: {
        label: "none",
        sig: "none",
        kind: "press LED effect",
        summary: "Do not draw a press effect.",
        details: ["Takes no arguments. The idle effect stays unchanged.", "Useful when the resting glow should be the whole show."],
        example: "press none",
      },
    };

    const optionButtons = $$(".completion-option");
    let current = "ripple";

    function draw() {
      const item = items[current];
      const code = [
        "layer media color #0050ff",
        "  idle solid(dim(layer))",
        `  press ${item.label}(${item.label === "none" ? "" : item.label === "ripple" ? "300ms, white" : item.label === "flash" ? "150ms, white" : "300ms"}) {`,
        "  k1 media play_pause",
        "  k2 none",
        "  k3 none",
        "  k4 tap layer next | hold { wait 3s  bootloader }",
        "}",
      ].join("\n");
      codeEl.innerHTML = highlightP4(code.replace("press none()", "press none"));
      optionButtons.forEach((button) => button.setAttribute("aria-pressed", String(button.dataset.completion === current)));
      const detailText = (text) => escapeHtml(text).replace(/`([^`]+)`/g, "<code>$1</code>");
      docEl.innerHTML = `
        <div class="doc-dots" aria-hidden="true"><i></i><i></i><i></i></div>
        <p class="doc-kind">${escapeHtml(item.kind)}</p>
        <code class="doc-sig">${escapeHtml(item.sig)}</code>
        <p class="doc-summary">${escapeHtml(item.summary)}</p>
        <ul class="doc-detail-list">${item.details.map((detail) => `<li>${detailText(detail)}</li>`).join("")}</ul>
        <p class="doc-example-label">Example</p>
        <div class="code-wrap"><pre class="code-p4">${highlightP4(item.example)}</pre></div>`;
    }

    optionButtons.forEach((button, index) => {
      button.addEventListener("click", () => {
        current = button.dataset.completion;
        draw();
      });
      button.addEventListener("keydown", (event) => {
        if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
        event.preventDefault();
        const next = optionButtons[(index + (event.key === "ArrowDown" ? 1 : -1) + optionButtons.length) % optionButtons.length];
        next.focus();
        current = next.dataset.completion;
        draw();
      });
    });
    draw();
  }
  initCompletionDemo();

  // ------------------------------------------------------------------ terminal walkthrough
  function initTerminal() {
    const screen = $("#terminal-screen");
    if (!screen) return;
    const prompt = '<span class="t-prompt">$</span> <span class="t-cmd">';
    const outputs = {
      check:
        `${prompt}push4 check examples/default.p4</span>\n` +
        `examples/default.p4: ok, 4 layers, 0 combos, <span class="t-ok">275 of 508 bytes</span>`,
      sim:
        `${prompt}push4 sim examples/demo.p4 --script "tap 4; hold 1 400ms; tap 1+3"</span>\n` +
        `   start  layer 0 (media)   #220200 #061e00 #000f15 #0b0019\n` +
        `    20ms  tap k4\n` +
        `          <span class="t-layer">layer → 1 (typing)  (+55ms)</span>\n` +
        `          #9f9f9f #9f9f9f #9f9f9f #9f9f9f\n` +
        `   170ms  hold k1 400ms\n` +
        `          key shift  (+300ms)\n` +
        `          keys up  (+405ms)\n` +
        `   670ms  tap k1+k3\n` +
        `          <span class="t-ok">media mute  (+10ms)</span>\n` +
        `          media up  (+55ms)\n` +
        `\n` +
        `<span class="t-dim">The same C engine the chip runs, compiled for your computer. No board needed.</span>`,
      upload:
        `${prompt}push4 upload examples/demo.p4</span>\n` +
        `uploaded examples/demo.p4: 4 layers, 1 combo, 275 of 508 bytes (live)\n` +
        `<span class="t-ok">RAM only: the flash was not touched.</span> Unplug the board or run \`push4 load-default\` to undo it.\n` +
        `To keep it, run \`push4 save\` (writes one config-flash slot; asks first).`,
      save:
        `${prompt}push4 save</span>\n` +
        `About to write to config flash (not a firmware update):\n` +
        `  • Saves the live config into the next of 4 config-flash slots at 0x3000-0x37FF.\n` +
        `  • It will survive unplugging and firmware updates; this is not the engine firmware.\n` +
        `  • Wear: one config-flash save. The board has saved 129 times so far; 4 slots at the rated ~200 cycles each give about 800 saves.\n` +
        `  • Want no flash wear at all? Use \`push4 upload FILE\` without \`--save\` (RAM only, undone by unplugging).\n` +
        `<span class="t-key">Continue and write to flash? [y/N]</span> y\n` +
        `<span class="t-ok">saved to config flash (save #130)</span>`,
      update:
        `${prompt}push4 flash-firmware push4-firmware.bin</span>\n` +
        `About to update the engine firmware: push4-firmware.bin\n` +
        `  • Image: 10761 bytes, written to code flash at 0x0000-0x2FFF (the 12 KB code area).\n` +
        `  • Wear: one code-flash program cycle. The CH552 is rated for about 200 program cycles.\n` +
        `  • Saved configs in the 4 config-flash slots at 0x3000-0x37FF are kept. The bootloader at 0x3800 is untouched.\n` +
        `  • The board reboots into its bootloader, writes, verifies and restarts. Layout changes never need this.\n` +
        `  • To check what is installed without writing, use \`push4 flash-firmware --verify-only\`.\n` +
        `<span class="t-key">Continue and write to flash? [y/N]</span> y\n` +
        `asked the Push-4 to reboot into its bootloader\n` +
        `found CH552 (bootloader 2.50)\n` +
        `  writing  100%\n` +
        `  verifying 100%\n` +
        `<span class="t-ok">flashed and verified; restarted into the new firmware</span>`,
    };
    const buttons = $$(".term-cmd");
    buttons.forEach((button) => {
      button.addEventListener("click", () => {
        const key = button.dataset.term;
        if (!outputs[key]) return;
        buttons.forEach((other) => other.setAttribute("aria-pressed", String(other === button)));
        screen.innerHTML = outputs[key];
        screen.scrollTop = 0;
      });
    });
  }
  initTerminal();

  // ------------------------------------------------------------------ flash operations
  function initFlashOps() {
    const map = $("#mem-map");
    const readout = $("#flash-readout");
    const note = $("#memory-note");
    if (!map || !readout) return;
    const copy = {
      ram: {
        readout: "RAM uploads write nothing here. The layout lives in RAM until you unplug or restart the board.",
        note: "The built-in default config also lives in code flash, so the board always has something safe to fall back to.",
      },
      save: {
        readout: "One of the four config-flash slots is written, rotating on every save. Saved configs survive unplugging and firmware updates.",
        note: "Saves rotate across four slots so wear is spread evenly. A failed save is detected and the previous slot stays in use. Rated total: about 800 saves (4 × ~200).",
      },
      firmware: {
        readout: "The 12 KB engine code area is erased, written and verified. Saved configs and the bootloader are left alone.",
        note: "One code-flash program cycle, from a rated ~200. Uploading layouts never costs one of these; only engine updates do.",
      },
    };
    const cards = $$(".op-card");
    cards.forEach((card) => {
      card.addEventListener("click", () => {
        const op = card.dataset.op;
        if (!copy[op]) return;
        cards.forEach((other) => {
          const on = other === card;
          other.classList.toggle("is-active", on);
          other.setAttribute("aria-pressed", String(on));
        });
        map.dataset.activeOp = op;
        readout.textContent = copy[op].readout;
        if (note) note.textContent = copy[op].note;
      });
      card.addEventListener("keydown", (event) => {
        if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
        event.preventDefault();
        const index = cards.indexOf(card);
        const next = cards[(index + (event.key === "ArrowRight" ? 1 : -1) + cards.length) % cards.length];
        next.focus();
        next.click();
      });
    });
  }
  initFlashOps();
})();
