// What Janus puts into each HTML file of a published page it serves (`api/artifacts`, `page`),
// ahead of the page's own scripts; the stored file is unchanged. It runs in the page's sandbox, with
// no more than the page has, and talks only to the frame around it (`shell.js`), by postMessage:
//
// - `window.janus`: `submit(data, name)` hands a result in, `save(value)` and `await load()` keep
//   the page's state, as the sandbox has no localStorage. Outside the frame they do nothing.
// - A `<form data-janus="name">` is handed in when submitted, without leaving the page.
// - It says what the person points at, clicks or drags out in comment mode, where the pins of the
//   comments go and how far the page is scrolled; it finds words in the page, takes the look the
//   person chose and prints, and hears the keys that move through it. It is told where comments are, never what they say: the page's own
//   scripts could read that.
//
// A page with a strict policy of its own (a `<meta>` CSP) may keep this from running: the person can
// then only comment on the whole page, which the frame does without it.
//
// How a spot is named, where its pin goes and how one is picked are magpie's (`runtime.js`), MIT,
// Copyright (c) 2026 yetone: see LICENSE-magpie beside this file.
(() => {
  if (window.janus) return;
  const framed = window.parent !== window;
  const send = (m) => {
    if (framed) window.parent.postMessage(Object.assign({ janus: 1 }, m), "*");
  };
  const waiting = new Map();
  let asked = 0;
  const plain = (v) => {
    try {
      return JSON.parse(JSON.stringify(v === undefined ? null : v));
    } catch {
      return String(v);
    }
  };
  Object.defineProperty(window, "janus", {
    value: Object.freeze({
      submit(data, name) {
        send({ type: "form", label: String(name ?? ""), data: plain(data) });
      },
      save(value) {
        send({ type: "save", value: JSON.stringify(plain(value)) });
      },
      load() {
        if (!framed) return Promise.resolve(null);
        return new Promise((resolve) => {
          const id = ++asked;
          waiting.set(id, resolve);
          send({ type: "load", id });
          setTimeout(() => waiting.delete(id) && resolve(null), 3000);
        });
      },
    }),
  });
  if (!framed) return;

  document.addEventListener(
    "submit",
    (e) => {
      const form = e.target;
      if (!(form instanceof HTMLFormElement) || !form.hasAttribute("data-janus")) return;
      e.preventDefault();
      const data = {};
      for (const [k, v] of new FormData(form, e.submitter || undefined)) {
        const value = typeof v === "string" ? v : v.name;
        data[k] = k in data ? [].concat(data[k], value) : value;
      }
      const label = form.getAttribute("data-janus") || form.getAttribute("name") || form.id || "";
      send({ type: "form", label, data });
    },
    true,
  );

  // Styles of ours, which no policy of the page's keeps out.
  const styled = (css) => {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    return (on) => {
      const others = [...document.adoptedStyleSheets].filter((s) => s !== sheet);
      document.adoptedStyleSheets = on ? [...others, sheet] : others;
    };
  };

  // -- a spot of the page -----------------------------------------------
  // An element's path: from the nearest id, else from body, by each element's place among its kind.
  const pathOf = (node) => {
    const parts = [];
    for (let e = node; e && e.nodeType === 1 && e !== document.documentElement; e = e.parentElement) {
      if (e === document.body) {
        parts.unshift("body");
        break;
      }
      if (e.id && document.querySelectorAll(`#${CSS.escape(e.id)}`).length === 1) {
        parts.unshift(`#${CSS.escape(e.id)}`);
        break;
      }
      let nth = 1;
      for (let s = e.previousElementSibling; s; s = s.previousElementSibling) if (s.localName === e.localName) nth++;
      parts.unshift(`${CSS.escape(e.localName)}:nth-of-type(${nth})`);
    }
    return parts.join(" > ") || "body";
  };
  const find = (path) => {
    try {
      return path ? document.querySelector(path) : null;
    } catch {
      return null;
    }
  };
  const cut = (s, n) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
  const wordsOf = (e) => (e.innerText || e.textContent || "").replace(/\s+/g, " ").trim();
  const labelOf = (e) => cut(e.getAttribute("aria-label") || e.getAttribute("alt") || e.getAttribute("title") || wordsOf(e) || `<${e.localName}>`, 60);
  const selected = () => {
    const sel = document.getSelection();
    return sel && !sel.isCollapsed && sel.rangeCount ? { words: String(sel).replace(/\s+/g, " ").trim(), range: sel.getRangeAt(0) } : null;
  };
  const elementOf = (n) => (n && n.nodeType !== 1 ? n.parentElement : n);
  const share = (n, of) => (of ? Math.min(1, Math.max(0, n / of)) : 0.5);
  // Says the person picked a spot: `(x, y)` in `e`, the part `w` by `h` from there on when dragged out.
  const pick = (e, x, y, w, h) => {
    const r = e.getBoundingClientRect();
    const sel = selected();
    const own = wordsOf(e);
    // All the words of a large part of the page say nothing of the spot.
    const quote = sel && sel.words && e.contains(sel.range.commonAncestorContainer) ? sel.words : own.length > 300 ? "" : own;
    const anchor = { path: pathOf(e), label: labelOf(e), quote: cut(quote, 500), html: cut(e.outerHTML, 400), x: share(x - r.left, r.width), y: share(y - r.top, r.height) };
    if (w) Object.assign(anchor, { w: Math.max(0.01, share(w, r.width)), h: Math.max(0.01, share(h, r.height)) });
    send({ type: "pick", anchor, at: { x: x + (w || 0), y: y + (h || 0) } });
  };

  // -- pins ---------------------------------------------------------------
  // Where each pin goes, in the page's window: its point (x, y), and the corner (left, top) of the
  // box it is drawn in, with the corner of the box that points back (tip). The box has its tip at the
  // point where that covers no words, and stands beside the nearest ones else; where the page has no
  // room for it, over as little of them as can be. It is kept as a distance from the point, so
  // scrolling measures nothing; a page that changes is measured again, twice a second at most.
  const PIN = 26;
  const REACH = 120;
  let pins = [];
  let seats = {};
  let stale = true;
  let measured = 0;
  let again = 0;
  let placing = false;
  const pointOf = (p) => {
    const e = find(p.path);
    const r = e && e.getBoundingClientRect();
    return r && (r.width || r.height) ? { x: r.left + p.x * r.width, y: r.top + p.y * r.height, w: (p.w || 0) * r.width, h: (p.h || 0) * r.height, r } : null;
  };
  // The words within reach of any of the points, a box for each run of them on a line, about as tall
  // as its letters.
  const wordsNear = (points) => {
    const out = [];
    const range = document.createRange();
    let left = 20000;
    const near = (top, bottom) => points.some((p) => p && bottom > p.y - REACH && top < p.y + REACH);
    const add = (r) => {
      if (!r.width || !r.height || !near(r.top, r.bottom)) return;
      const o = { l: r.left, r: r.right, t: r.top + r.height * 0.15, b: r.bottom - r.height * 0.15 };
      const was = out[out.length - 1];
      if (was && Math.abs(was.t - o.t) < 3 && Math.abs(was.b - o.b) < 3 && o.l > was.l && o.l - was.r < 10) was.r = Math.max(was.r, o.r);
      else out.push(o);
    };
    const { FILTER_ACCEPT: take, FILTER_REJECT: leave, FILTER_SKIP: into } = NodeFilter;
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, (n) => {
      if (--left < 0) return leave;
      if (n.nodeType === 3) return /\S/.test(n.data) ? take : into;
      if (/^(script|style|template|noscript)$/i.test(n.tagName)) return leave;
      const r = n.getBoundingClientRect();
      if ((r.width || r.height) && !near(r.top, Math.max(r.bottom, r.top + (n.scrollHeight || 0)))) return leave;
      return /^(input|textarea|select)$/i.test(n.tagName) ? take : into;
    });
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (n.nodeType === 1) {
        add(n.getBoundingClientRect());
        continue;
      }
      range.selectNodeContents(n);
      for (const r of range.getClientRects()) add(r);
    }
    return out;
  };
  const measure = (points) => {
    const all = document.body && points.some(Boolean) ? wordsNear(points) : [];
    const taken = [];
    const doc = document.documentElement;
    const [sx, sy] = [scrollX, scrollY];
    const tall = Math.max(doc.scrollHeight, innerHeight);
    seats = {};
    pins.forEach((pin, i) => {
      const p = points[i];
      if (!p) return;
      // The page's own edges; what is off to its side is not to be found.
      const wide = p.x + sx <= doc.clientWidth ? doc.clientWidth : doc.scrollWidth;
      const words = all.filter((o) => o.b > p.y - REACH - 2 * PIN && o.t < p.y + REACH + 2 * PIN);
      let best = null;
      const over = (o, x, y) => Math.max(0, Math.min(o.r, x + PIN) - Math.max(o.l, x)) * Math.max(0, Math.min(o.b, y + PIN) - Math.max(o.t, y));
      const offer = (x, y, more) => {
        if (x + sx < 0 || x + sx + PIN > wide || y + sy < 0 || y + sy + PIN > tall) return;
        const hid = [...words, ...taken].reduce((n, o) => n + over(o, x, y), 0);
        const [dx, dy] = [Math.max(x - p.x, 0, p.x - x - PIN), Math.max(y - p.y, 0, p.y - y - PIN)];
        const cost = Math.hypot(dx, dy) + more + (hid > 4 ? 1e5 + 10 * hid : 0);
        if (!best || cost < best.cost) best = { cost, x, y };
      };
      for (const [dx, dy] of [[-4, 4 - PIN], [4 - PIN, 4 - PIN], [-4, -4], [4 - PIN, -4]]) offer(p.x + dx, p.y + dy, 0);
      for (const o of words) {
        const mid = (o.t + o.b) / 2;
        if (o.r < p.r.left || o.l > p.r.right || mid < p.r.top || mid > p.r.bottom || Math.abs(mid - p.y) > REACH) continue;
        // Beside a line rather than over or under it: it is that line's then.
        for (let k = 0; k < 3; k++) {
          const by = 3 + k * (PIN + 2);
          offer(k ? o.r + by : Math.min(o.r + by, wide - sx - PIN), mid - PIN / 2, 0);
          offer(k ? o.l - by - PIN : Math.max(o.l - by - PIN, -sx), mid - PIN / 2, 0);
        }
        const x = Math.max(o.l, Math.min(p.x - PIN / 2, o.r - PIN));
        offer(x, o.t - 1 - PIN, 60);
        offer(x, o.b + 1, 60);
      }
      best = best || { x: Math.max(-sx, Math.min(p.x - 4, wide - sx - PIN)), y: Math.max(-sy, p.y + 4 - PIN) };
      taken.push({ l: best.x, r: best.x + PIN, t: best.y, b: best.y + PIN });
      seats[pin.id] = { x: best.x - p.x, y: best.y - p.y, tip: (p.y < best.y + PIN / 2 - 1 ? "t" : "b") + (p.x > best.x + PIN / 2 ? "r" : "l") };
    });
  };
  const place = () => {
    if (placing) return;
    placing = true;
    requestAnimationFrame(() => {
      placing = false;
      const map = {};
      const points = pins.map(pointOf);
      const now = Date.now();
      if (stale && now - measured >= 500) {
        stale = false;
        measured = now;
        measure(points);
      } else if (stale && !again) {
        again = setTimeout(() => {
          again = 0;
          place();
        }, 500 - (now - measured));
      }
      pins.forEach((p, i) => {
        const at = points[i];
        const s = seats[p.id];
        if (at) map[p.id] = { x: at.x, y: at.y, w: at.w, h: at.h, left: at.x + (s ? s.x : -4), top: at.y + (s ? s.y : 4 - PIN), tip: s ? s.tip : "bl" };
      });
      send({ type: "placed", map });
    });
  };
  // The page isn't as it was measured.
  const moved = () => {
    stale = true;
    if (pins.length) place();
  };

  // -- comment mode -------------------------------------------------------
  // A click on the page is a comment there, and a drag of 12px or more one on what it frames. The
  // page itself hears neither.
  let commenting = false;
  let drag = null;
  let dragged = false;
  let pointed = null;
  const crosshair = styled("* { cursor: crosshair !important; }");
  const point = (e) => {
    pointed = e;
    const r = e && e !== document.body && e !== document.documentElement ? e.getBoundingClientRect() : null;
    send({ type: "hover", rect: r && { x: r.left, y: r.top, w: r.width, h: r.height } });
  };
  const boxOf = (d) => ({ x: Math.min(d.sx, d.x), y: Math.min(d.sy, d.y), w: Math.abs(d.x - d.sx), h: Math.abs(d.y - d.sy) });
  const inMode = (kind, act) =>
    addEventListener(
      kind,
      (e) => {
        if (!commenting || !e.isTrusted) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        if (act) act(e);
      },
      true,
    );
  inMode("pointerdown", (e) => {
    dragged = false;
    if (e.button === 0) drag = { sx: e.clientX, sy: e.clientY, x: e.clientX, y: e.clientY, far: false };
  });
  inMode("pointermove", (e) => {
    if (drag && !e.buttons) drag = null;
    if (!drag) {
      if (e.target !== pointed) point(e.target);
      return;
    }
    Object.assign(drag, { x: e.clientX, y: e.clientY });
    if (!drag.far && Math.hypot(drag.x - drag.sx, drag.y - drag.sy) >= 12) {
      drag.far = true;
      point(null);
    }
    if (drag.far) send({ type: "drag", rect: boxOf(drag) });
  });
  inMode("pointerup", (e) => {
    const d = drag;
    drag = null;
    if (!d || !d.far) return;
    dragged = true;
    send({ type: "drag", rect: null });
    const b = boxOf(Object.assign(d, { x: e.clientX, y: e.clientY }));
    const from = document.elementFromPoint(b.x + b.w / 2, b.y + b.h / 2) || document.body;
    // What holds all of it, so the area stays inside the element it is kept by.
    let e2 = from;
    const holds = (r) => r.left <= b.x + 1 && r.top <= b.y + 1 && r.right >= b.x + b.w - 1 && r.bottom >= b.y + b.h - 1;
    while (e2.parentElement && e2 !== document.body && !holds(e2.getBoundingClientRect())) e2 = e2.parentElement;
    pick(e2, b.x, b.y, b.w, b.h);
  });
  inMode("pointercancel", () => {
    drag = null;
    send({ type: "drag", rect: null });
  });
  for (const kind of ["mousedown", "mouseup", "dblclick", "auxclick", "submit", "dragstart"]) inMode(kind);
  inMode("click", (e) => {
    if (dragged) dragged = false;
    else if (elementOf(e.target)) pick(elementOf(e.target), e.clientX, e.clientY);
  });
  const mode = (on) => {
    if (on === commenting) return;
    commenting = on;
    drag = null;
    crosshair(on);
    if (!on) return point(null);
    // Words selected before are what the first comment is on.
    const sel = selected();
    if (!sel || !sel.words) return;
    const r = sel.range.getBoundingClientRect();
    pick(elementOf(sel.range.commonAncestorContainer), r.left, r.bottom);
    document.getSelection().removeAllRanges();
  };
  addEventListener("keydown", (e) => e.key === "Escape" && e.isTrusted && send({ type: "escape" }), true);

  // -- words in the page --------------------------------------------------
  // Shown with the browser's own highlights, which leave the page as it is.
  const FOUND = "janus-found";
  const NOW = "janus-found-now";
  const marks = window.CSS && CSS.highlights && window.Highlight ? styled(`::highlight(${FOUND}) { background: rgba(255, 214, 10, 0.55); } ::highlight(${NOW}) { background: #ff9f0a; color: #000; }`) : null;
  let found = [];
  let current = -1;
  let query = "";
  const forget = () => {
    if (marks && found.length) {
      CSS.highlights.delete(FOUND);
      CSS.highlights.delete(NOW);
      marks(false);
    }
    found = [];
    current = -1;
    query = "";
  };
  const search = (words) => {
    const low = words.toLowerCase();
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, (n) => {
      const e = n.parentElement;
      if (!e || e.closest("script, style, noscript, template, textarea, select")) return NodeFilter.FILTER_REJECT;
      return n.data.toLowerCase().includes(low) && e.getClientRects().length ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
    });
    for (let n = walk.nextNode(); n && found.length < 500; n = walk.nextNode()) {
      const text = n.data.toLowerCase();
      for (let at = text.indexOf(low); at >= 0 && at + low.length <= n.length; at = text.indexOf(low, at + low.length)) {
        const range = document.createRange();
        range.setStart(n, at);
        range.setEnd(n, at + low.length);
        found.push(range);
      }
    }
  };
  const look = (words, step) => {
    if (words !== query || !found.length) {
      forget();
      query = words;
      if (words && document.body) search(words);
      current = found.length ? 0 : -1;
    } else current = (current + step + found.length) % found.length;
    const at = found[current];
    if (at) {
      if (marks) {
        marks(true);
        CSS.highlights.set(FOUND, new Highlight(...found));
        const now = new Highlight(at);
        now.priority = 1;
        CSS.highlights.set(NOW, now);
      } else {
        const sel = document.getSelection();
        sel.removeAllRanges();
        sel.addRange(at);
      }
      const e = elementOf(at.startContainer);
      if (e) e.scrollIntoView({ block: "center" });
    }
    send({ type: "found", total: found.length, current: current + 1 });
  };

  // -- the frame's word -----------------------------------------------------
  let themed = false;
  // A new version comes in place of the one being read: it starts where the person was, with what
  // they had typed in the fields that are still there. `typed` goes by the field's path; `missing` are
  // those of it a script has yet to draw, looked for until the person does something on the page.
  let back = null;
  let typed = new Map();
  let missing = new Map();
  const ticks = (e) => e.type === "checkbox" || e.type === "radio";
  // As the person would: React puts a setter of its own on a field, and takes what is written through that for what
  // it wrote itself, so the page never hears of it.
  const fill = (e, value) => {
    if (ticks(e)) {
      // A radio button is only ever turned on.
      if (e.checked !== value && (value || e.type === "checkbox")) e.click();
      return;
    }
    if (e.value === value) return;
    const kind = { input: HTMLInputElement, textarea: HTMLTextAreaElement, select: HTMLSelectElement }[e.localName];
    Object.getOwnPropertyDescriptor(kind.prototype, "value").set.call(e, value);
    for (const kind of ["input", "change"]) e.dispatchEvent(new Event(kind, { bubbles: true }));
  };
  const refill = (fields) => {
    for (const [path, was] of [...fields]) {
      const e = find(path);
      if (e && e.localName === was.tag && (e.name || "") === was.name) {
        missing.delete(path);
        fill(e, was.value);
      } else missing.set(path, was);
    }
  };
  const resume = () => {
    if (back) scrollTo({ left: back.x, top: back.y, behavior: "instant" });
    refill(typed);
  };
  addEventListener(
    "input",
    (e) => {
      const t = e.target;
      if (!e.isTrusted || !(t instanceof Element) || !t.matches("input:not([type=password], [type=file]), textarea, select")) return;
      // The last one typed in comes last: of radio buttons it is the one that is on.
      typed.delete(pathOf(t));
      typed.set(pathOf(t), { tag: t.localName, name: t.name || "", value: ticks(t) ? t.checked : t.value });
      send({ type: "typed", typed: [...typed] });
    },
    true,
  );
  for (const kind of ["wheel", "touchstart", "keydown", "pointerdown"]) addEventListener(kind, () => ((back = null), missing.clear()), { capture: true, passive: true });
  const heard = {
    mode: (m) => mode(!!m.on),
    pins: (m) => {
      pins = Array.isArray(m.pins) ? m.pins : [];
      stale = true;
      measured = 0;
      place();
    },
    reveal: (m) => {
      const e = find(m.path);
      if (!e) return;
      const r = e.getBoundingClientRect();
      const y = r.top + m.y * r.height;
      if (r.height < innerHeight) e.scrollIntoView({ block: y < 40 || y > innerHeight - 40 ? "center" : "nearest", behavior: "smooth" });
      else if (y < 40 || y > innerHeight - 40) scrollBy({ top: y - innerHeight / 2, behavior: "smooth" });
    },
    theme: (m) => {
      const root = document.documentElement;
      if (m.theme !== "system") root.dataset.theme = m.theme;
      else if (themed) delete root.dataset.theme;
      themed = m.theme !== "system";
    },
    find: (m) => look(String(m.query || ""), m.step | 0),
    print: () => print(),
    resume: (m) => {
      back = m.scroll;
      typed = new Map(m.typed);
      if (document.readyState !== "loading") resume();
    },
    loaded: (m) => {
      const resolve = waiting.get(m.id);
      if (!resolve) return;
      waiting.delete(m.id);
      let value = null;
      try {
        value = JSON.parse(m.value);
      } catch {}
      resolve(value);
    },
    sent: () => dispatchEvent(new CustomEvent("janus:sent")),
    // A key pressed while the frame had the keys: the page's own listeners first, else what the browser does with it.
    key: (m) => {
      const key = String(m.key);
      const said = new KeyboardEvent("keydown", { key, code: String(m.code), shiftKey: !!m.shift, bubbles: true, cancelable: true });
      if (!(document.body || document.documentElement).dispatchEvent(said)) return;
      const page = innerHeight * 0.9;
      const by = { ArrowUp: [0, -40], ArrowDown: [0, 40], ArrowLeft: [-40, 0], ArrowRight: [40, 0], PageUp: [0, -page], PageDown: [0, page], " ": [0, m.shift ? -page : page] }[key];
      if (by) scrollBy(...by);
      else if (key === "Home") scrollTo(scrollX, 0);
      else if (key === "End") scrollTo(scrollX, document.documentElement.scrollHeight);
    },
  };
  addEventListener("message", (e) => {
    const m = e.data;
    if (e.source === window.parent && m && m.janus === 1 && Object.hasOwn(heard, m.type)) heard[m.type](m);
  });
  addEventListener(
    "scroll",
    (e) => {
      if (pins.length) place();
      if (commenting && pointed) point(null);
      if (e.target === document) send({ type: "scrolled", x: scrollX, y: scrollY });
    },
    true,
  );
  addEventListener("resize", moved);
  // A picture's too.
  addEventListener("load", moved, true);
  addEventListener("load", () => {
    resume();
    back = null;
  });
  send({ type: "ready" });
  document.addEventListener("DOMContentLoaded", () => {
    resume();
    moved();
    new MutationObserver(() => {
      if (missing.size) refill(missing);
      moved();
    }).observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
  });
})();
