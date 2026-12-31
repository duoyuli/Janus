// The frame Janus serves around a published page (`api/artifacts`, `shell`): the page in a sandboxed
// iframe that fills the window, and over it a small bar and what it opens. On this Mac the person
// writes comments on spots of the page, on areas of it or on the whole of it; the server keeps them
// and says who reads them, how far that is and what was answered (`.live`, a stream of all of it each
// time something changes). The frame draws that and does what the person does (`.comments`). Forms
// the page hands in (`bridge.js`) wait in this browser until the person sends them: the page's own
// scripts can hand one in, and write nothing on the server by it. On another device there is no `key`:
// the page can be read there, its versions switched, and nothing written.
//
// The page is not trusted. Only messages of this frame's own iframe are heard; none of them writes a
// comment or sends one, and the page is told where the comments are, not what they say.
//
// The frame's looks and how it works are magpie's (`shell.js`, `shell.css`), MIT, Copyright (c) 2026
// yetone: see LICENSE-magpie beside this file. The words come from the server (`#janus-page`).
(() => {
  const data = JSON.parse(document.getElementById("janus-page").textContent);
  const T = data.text;
  const words = (key, n) => T[key].replace("{n}", n);
  const mayWrite = !!data.key;
  const MAX_STATE = 1024 * 1024;
  const MAX_FORM = 64 * 1024;
  const MAX_FORMS = 20;

  // -- the DOM ------------------------------------------------------------
  const h = (tag, props = {}, ...children) => {
    const el = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (k === "class") el.className = v;
      else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
      else if (v !== undefined && v !== null && v !== false) el.setAttribute(k, v === true ? "" : v);
    }
    el.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false && c !== ""));
    return el;
  };
  const line = (d, w = 1.7) => `<path d="${d}" fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;
  const dot = (x) => `<circle cx="${x}" cy="12" r="1.6" fill="currentColor"/>`;
  const SVG = {
    comment: line("M4 5.5A2.5 2.5 0 0 1 6.5 3h11A2.5 2.5 0 0 1 20 5.5v8a2.5 2.5 0 0 1-2.5 2.5H10l-4.2 3.6c-.5.4-1.3.1-1.3-.6V16A2.5 2.5 0 0 1 4 13.5zM12 6.5v6M9 9.5h6"),
    list: line("M4 6h16M4 12h16M4 18h10"),
    check: line("m5 12.5 4.5 4.5L19 7.5", 1.9),
    reopen: line("M5 12a7 7 0 1 0 2.1-5M6.5 3.5v4h4"),
    trash: line("M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"),
    close: line("m7 7 10 10M17 7 7 17", 1.8),
    edit: line("M16.5 3.5a2.1 2.1 0 0 1 3 3L8 18l-4 1 1-4z"),
    down: line("m7 10 5 5 5-5", 2),
    up: line("m7 14 5-5 5 5", 2),
    right: line("m10 7 5 5-5 5", 2),
    left: line("m14 7-5 5 5 5", 2),
    more: dot(6) + dot(12) + dot(18),
    code: line("m8.5 8-4 4 4 4M15.5 8l4 4-4 4M13.5 6l-3 12"),
    compare: line("M9 4.5H5.5v15H9M15 4.5h3.5v15H15M12 3v18"),
    search: line("M17 11a6 6 0 1 1-12 0 6 6 0 0 1 12 0zM15.8 15.8l4 4"),
    download: line("M12 4.5v10.5M8 11.5l4 4 4-4M5 19h14"),
    print: line("M7 8V4.5h10V8M7 15.5H5.5A2 2 0 0 1 3.5 13.5v-3a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H17M7 13.5h10v6H7z", 1.6),
    devices: line("M3.5 5.5h13a1 1 0 0 1 1 1V9M3.5 5.5a1 1 0 0 0-1 1v8h9M1.5 17.5h10M15 11.5h5.5a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H15a1 1 0 0 1-1-1v-6a1 1 0 0 1 1-1z"),
  };
  const glyph = (name, cls) => {
    const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    s.setAttribute("viewBox", "0 0 24 24");
    s.setAttribute("aria-hidden", "true");
    if (cls) s.setAttribute("class", cls);
    s.innerHTML = SVG[name] || "";
    return s;
  };
  const icon = (name, label, onclick, props = {}) => h("button", { class: "icon", type: "button", title: label, "aria-label": label, onclick, ...props }, glyph(name));
  const button = (label, onclick, cls = "") => h("button", { class: `btn ${cls}`.trim(), type: "button", onclick }, label);
  const mac = /Mac/.test(navigator.platform);

  // -- what this browser keeps ----------------------------------------------
  const at = (name) => `janus:artifact:${data.artifact}:${name}`;
  const store = {
    get(key) {
      try {
        return localStorage.getItem(key);
      } catch {
        return null;
      }
    },
    set(key, value) {
      try {
        if (value === null) localStorage.removeItem(key);
        else localStorage.setItem(key, value);
      } catch {}
    },
    json(key, or) {
      try {
        return JSON.parse(this.get(key)) || or;
      } catch {
        return or;
      }
    },
  };
  // What the page keeps (`janus.save`) is each version's own, so an old version looked at again
  // writes nothing over a newer one's; a version that has kept nothing yet starts from the nearest
  // one before it. What was kept for all versions together is the first one's, for all to start from.
  const stateAt = (version) => at(`v${version}:state`);
  const together = at("state");
  const before = store.get(together);
  if (before !== null) {
    // Gone first, to make room for it under its new name; put back when there is none even so.
    store.set(together, null);
    if (store.get(stateAt(1)) === null) {
      store.set(stateAt(1), before);
      if (store.get(stateAt(1)) === null) store.set(together, before);
    }
  }
  const stateFor = (version) => {
    for (let v = version; v > 0; v--) {
      const value = store.get(stateAt(v));
      if (value !== null) return value;
    }
    return store.get(together) ?? "null";
  };
  // The forms handed in and not sent yet, one for each name.
  let forms = store.json(at("forms"), []);
  const keepForms = (now) => {
    forms = now;
    store.set(at("forms"), forms.length ? JSON.stringify(forms) : null);
  };
  // What is being written: on the whole page, on a spot (with where), in reply to a thread.
  const drafts = { page: "", spot: null, replies: {}, ...store.json(at("drafts"), {}) };
  const keepDrafts = () => {
    const any = drafts.page || drafts.spot || Object.keys(drafts.replies).length;
    store.set(at("drafts"), any ? JSON.stringify(drafts) : null);
  };
  addEventListener("storage", (e) => {
    if (e.key !== at("forms")) return;
    forms = store.json(at("forms"), []);
    render();
  });

  // -- what there is ----------------------------------------------------------
  let versions = data.versions;
  let here = versions.list.find((v) => v.version === data.version);
  let comments = { threads: [], unsent: 0 };
  let commenting = false;
  let tab = "open";
  let writer = "everyone";
  let filter = "";
  let othersOpen = false;
  const newest = () => versions.list[0];
  const thread = (id) => comments.threads.find((t) => t.id === id);

  // What the server says no to is thrown in its words.
  const ask = async (path, name, init = {}) => {
    let r;
    try {
      r = await fetch(path + name, { ...init, headers: { ...init.headers, ...(mayWrite ? { "x-janus-frame": data.key } : {}) }, cache: "no-store" });
    } catch (e) {
      if (init.signal && init.signal.aborted) throw e;
      throw new Error(T.failed);
    }
    if (r.ok) return r;
    let why = "";
    try {
      why = (await r.json()).message;
    } catch {}
    throw Object.assign(new Error(why || T.failed), { status: r.status });
  };
  let heardAt = 0;
  // Does something with the comments of the version at `path`. Its answer is all of them as they are then; the
  // stream may have told of something later meanwhile, and will tell of this too.
  const act = async (what, path = here.path) => {
    const asked = heardAt;
    const r = await ask(path, ".comments", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(what) });
    const now = await r.json();
    if (path === here.path && heardAt === asked) take(now);
    return now.done;
  };
  const answersIn = (all) => all.threads.flatMap((t) => t.entries.filter((e) => e.by === "agent").map((e) => ({ thread: t.id, id: e.id })));
  let known = false;
  const take = (now) => {
    const followed = here.version === newest().version;
    if (now.comments) {
      const seen = Math.max(0, ...answersIn(comments).map((a) => a.id));
      const answers = known ? answersIn(now.comments).filter((a) => a.id > seen) : [];
      comments = now.comments;
      known = true;
      if (answers.length) {
        const [first] = answers;
        toast(words("answered", answers.length), { go: () => (answers.length === 1 ? openCard(first.thread) : openDrawer()) });
      }
    }
    versions = now.versions;
    // The one shown is the newest, and the person goes on to the next with it. On another device nothing moves by itself.
    if (mayWrite && followed && newest().version > here.version) {
      show(newest(), "replaceState", true);
      toast(words("updated", here.version));
      return;
    }
    render();
  };

  // -- the stream -------------------------------------------------------------
  // Read while the tab is seen: a browser keeps few connections to one address, for all its tabs.
  let listening = null;
  // The stream of the version the frame went on from: kept until the new one is there, so the service knows all along
  // that the newest is in front of the person, and the app opens it nowhere else.
  let leaving = null;
  const left = () => {
    if (leaving) leaving.abort();
    leaving = null;
  };
  const pause = (ms) => new Promise((done) => setTimeout(done, ms));
  const listen = async () => {
    if (!mayWrite || document.hidden || listening) return;
    const mine = (listening = new AbortController());
    const { path } = here;
    for (let wait = 1000; listening === mine; wait = Math.min(wait * 2, 10000)) {
      try {
        const follows = here.version === newest().version;
        const r = await ask(path, `.live?follows=${follows}`, { signal: mine.signal });
        left();
        const reader = r.body.pipeThrough(new TextDecoderStream()).getReader();
        let rest = "";
        for (;;) {
          const { done, value } = await reader.read();
          if (done || listening !== mine) break;
          const parts = (rest + value).split("\n\n");
          rest = parts.pop();
          for (const part of parts) {
            const said = part.split("\n").filter((l) => l.startsWith("data:")).map((l) => l.slice(5)).join("\n");
            if (!said || listening !== mine) continue;
            wait = 1000;
            heardAt++;
            take(JSON.parse(said));
          }
        }
      } catch (e) {
        // Deleted, or no longer this address's: there is nothing to come.
        if (e.status === 403 || e.status === 404) return;
      }
      if (listening === mine) await pause(wait);
    }
  };
  const hush = () => {
    left();
    if (listening) listening.abort();
    listening = null;
  };
  // On another device: a version published meanwhile is there to switch to once the person is back.
  const refresh = async () => {
    if (mayWrite || document.hidden) return;
    const { path } = here;
    try {
      const now = await (await ask(path, ".versions")).json();
      if (path === here.path) take({ versions: now });
    } catch {}
  };
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) hush();
    else {
      listen();
      refresh();
    }
  });
  addEventListener("pageshow", (e) => {
    if (!e.persisted) return;
    hush();
    listen();
    refresh();
  });

  // -- the page -----------------------------------------------------------------
  let frame = null;
  // Whether it answers, and where it says the pins go, once it has.
  let ready = false;
  let placed = {};
  let placedOnce = false;
  let scrolled = { x: 0, y: 0 };
  let typed = [];
  let resume = null;
  const toPage = (m) => frame.contentWindow && frame.contentWindow.postMessage({ janus: 1, ...m }, "*");
  // The version shown, in a new iframe: one whose address is changed adds a step to the browser's
  // history. The one before stays over it until it is there.
  const mount = () => {
    const old = frame;
    frame = h("iframe", { class: "page", src: here.path + data.page, title: here.title, sandbox: "allow-scripts allow-forms allow-popups allow-modals allow-downloads" });
    ready = false;
    placed = {};
    placedOnce = false;
    hover(null);
    dragBox(null);
    fitWidth();
    paint();
    if (!old) return document.body.prepend(frame);
    old.before(frame);
    old.inert = true;
    const gone = () => old.remove();
    frame.addEventListener("load", gone, { once: true });
    setTimeout(gone, 3000);
  };
  // Goes to version `v`, scrolled to where this one is; `step` is how the browser's history takes it. One that
  // comes by itself (`follows`) gets what the person had typed in the page too, and leaves the thread they are in open.
  const show = (v, step, follows = false) => {
    resume = { scroll: scrolled, typed: follows ? typed : [] };
    here = v;
    // What it says is of the version before, until the stream tells again.
    versions = { ...versions, older: "" };
    if (step) history[step](null, "", v.path);
    document.title = `${v.title} · v${v.version}`;
    closeMenu();
    closeFind();
    if (card && card.thread && !follows) closePop();
    if (follows) [leaving, listening] = [listening, null];
    else hush();
    mount();
    render();
    listen();
    refresh();
  };
  addEventListener("popstate", () => {
    const v = versions.list.find((o) => o.path === location.pathname);
    if (!v) location.reload();
    else if (v.version !== here.version) show(v);
  });

  // -- looks ----------------------------------------------------------------------
  const THEME = "janus:artifact:theme";
  let theme = ["light", "dark"].includes(store.get(THEME)) ? store.get(THEME) : "system";
  let width = 0;
  const paint = () => {
    if (theme === "system") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme;
    // A page that goes by the system's look goes by its frame's.
    frame.style.colorScheme = theme === "system" ? "light dark" : theme;
    toPage({ type: "theme", theme });
  };
  const fitWidth = () => {
    document.body.classList.toggle("framed", width > 0);
    frame.style.width = width ? `${Math.min(width, innerWidth)}px` : "";
    drawPins();
  };

  // -- comment mode ------------------------------------------------------------------
  const ui = h("div", { id: "ui" });
  const boxes = {};
  // A box drawn over the page, at `r` of its window.
  const outline = (name, r) => {
    if (!r) {
      if (boxes[name]) boxes[name].remove();
      delete boxes[name];
      return;
    }
    if (!boxes[name]) ui.prepend((boxes[name] = h("div", { class: `${name} through` })));
    const f = frame.getBoundingClientRect();
    Object.assign(boxes[name].style, { left: `${f.left + r.x}px`, top: `${f.top + r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
  };
  const hover = (r) => outline("hover", commenting && !card ? r : null);
  const dragBox = (r) => outline("dragbox", commenting ? r : null);
  const setMode = (on) => {
    if (on === commenting) return;
    commenting = on;
    if (on) {
      closeMenu();
      closeSide();
      if (!comments.threads.length) toast(T.commentHint, { hint: true });
    } else {
      hinted();
      hover(null);
      dragBox(null);
      if (card && card.spot) closePop();
    }
    toPage({ type: "mode", on });
    render();
  };

  // -- pins ------------------------------------------------------------------------------
  const pins = {};
  const onPage = (t) => t.here && t.anchor && (!t.resolved || (drawer && tab === "resolved") || (card && card.thread === t.id));
  const busy = (t) => t.stage && !t.stage.again;
  const sendPins = () => toPage({ type: "pins", pins: comments.threads.filter(onPage).map((t) => ({ id: t.id, ...where(t.anchor) })) });
  const where = ({ path, x, y, w, h }) => ({ path, x, y, w, h });
  const drawPins = () => {
    const f = frame.getBoundingClientRect();
    const seen = new Set();
    for (const t of comments.threads.filter(onPage)) {
      const p = placed[t.id];
      if (!p) continue;
      seen.add(t.id);
      const pin = (pins[t.id] ||= ui.insertBefore(h("button", { class: "pin", type: "button", "data-thread": t.id, onclick: () => openCard(t.id) }, String(t.id)), ui.firstChild));
      const first = t.entries[0];
      pin.title = first ? first.text.slice(0, 80) : "";
      pin.setAttribute("aria-label", `${t.id} ${placeOf(t)}`);
      pin.classList.toggle("resolved", t.resolved);
      pin.classList.toggle("working", !!busy(t));
      pin.classList.toggle("unsent", t.unsent > 0);
      pin.classList.toggle("open", !!card && card.thread === t.id);
      // Shown while its place is in the page's window, and kept inside that.
      const [x, y] = [f.left + p.left, f.top + p.top];
      pin.hidden = x + 13 < f.left || y + 13 < f.top || x + 13 > f.right || y + 13 > f.bottom;
      pin.style.left = `${Math.min(Math.max(x, f.left), f.right - 28)}px`;
      pin.style.top = `${Math.min(Math.max(y, f.top + 2), f.bottom - 28)}px`;
      pin.dataset.tip = p.tip;
    }
    for (const id of Object.keys(pins)) {
      if (seen.has(Number(id))) continue;
      pins[id].remove();
      delete pins[id];
    }
    // The area a comment is on shows while it is read.
    const open = card && placed[card.thread];
    outline("area", open && open.w ? open : null);
  };

  // -- what floats --------------------------------------------------------------------------
  const appear = (node) => requestAnimationFrame(() => node.classList.add("in"));
  const leave = (node) => {
    // At once: the browser takes the focus out of it only when it next draws, and a key pressed before would go there.
    if (node.contains(document.activeElement)) document.activeElement.blur();
    node.classList.remove("in");
    node.inert = true;
    setTimeout(() => node.remove(), 200);
  };
  let said = null;
  // How to comment, said until they do.
  const hinted = () => said && said.classList.contains("hint") && said.remove();
  const toast = (text, { bad, go, hint } = {}) => {
    if (said) said.remove();
    const mine = (said = h(go ? "button" : "div", { class: `toast${bad ? " bad" : hint ? " hint" : ""}${go ? "" : " through"}`, role: "status", onclick: () => (mine.remove(), go && go()) }, text));
    ui.append(mine);
    appear(mine);
    setTimeout(() => leave(mine), bad ? 8000 : 4000);
  };
  const sorry = (e) => toast(e.message, { bad: true });
  // One card at a time: the box a comment on a spot is written in (`spot`), or a thread (`thread`).
  let card = null;
  const closePop = () => {
    if (!card) return;
    const was = card;
    card = null;
    leave(was.node);
    render();
  };
  // Puts `node` by the point (x, y) of the window, inside it and clear of the drawer.
  const place = (node, x, y) => {
    ui.append(node);
    const [w, tall] = [node.offsetWidth, node.offsetHeight];
    const right = innerWidth - 12 - (drawer && innerWidth > 720 ? drawer.node.offsetWidth : 0);
    let left = x + 14;
    if (left + w > right) left = Math.max(12, Math.min(x, right) - w - 14);
    const top = Math.max(12, Math.min(y - 20, innerHeight - tall - 12));
    Object.assign(node.style, { left: `${left}px`, top: `${top}px`, transformOrigin: `${left > x ? 0 : "100%"} ${Math.max(0, Math.min(tall, y - top))}px` });
    appear(node);
  };

  // -- writing ---------------------------------------------------------------------------------
  const grow = (box) => {
    box.style.height = "auto";
    box.style.height = `${Math.min(box.scrollHeight + 1, 200)}px`;
  };
  // Where a comment is written: kept for later, or sent at once. `submit(text, send)` does either;
  // `draft` is what was being written, told each time it changes.
  const composer = ({ hint, keepWord, draft, changed, submit, onEscape }) => {
    const box = h("textarea", { placeholder: hint, "aria-label": hint, rows: 1 });
    const err = h("div", { class: "err", role: "alert" });
    const sendBtn = button(T.send, () => go(true));
    const keepBtn = button(keepWord, () => go(false), "primary");
    sendBtn.title = mac ? "⇧⌘↩" : "Ctrl+Shift+Enter";
    keepBtn.title = mac ? "⌘↩" : "Ctrl+Enter";
    let going = false;
    const sync = () => {
      sendBtn.disabled = keepBtn.disabled = going || !box.value.trim();
      grow(box);
    };
    const go = async (send) => {
      const text = box.value.trim();
      if (!text || going) return;
      going = true;
      err.textContent = "";
      sync();
      try {
        const done = await submit(text, send);
        box.value = "";
        changed("");
        if (done.problem) toast(T.notSent + done.problem, { bad: true });
        else if (send) toast(T.sent);
      } catch (e) {
        err.textContent = e.message;
      }
      going = false;
      sync();
    };
    box.value = draft;
    box.addEventListener("input", () => {
      err.textContent = "";
      changed(box.value);
      sync();
    });
    box.addEventListener("keydown", (e) => {
      if (e.isComposing) return;
      if (e.key === "Enter" && (mac ? e.metaKey : e.ctrlKey)) {
        e.preventDefault();
        go(e.shiftKey);
      } else if (e.key === "Escape" && onEscape) {
        e.preventDefault();
        e.stopPropagation();
        onEscape();
      }
    });
    const node = h("div", { class: "compose" }, box, h("div", { class: "row" }, err, sendBtn, keepBtn));
    requestAnimationFrame(sync);
    return { node, box };
  };
  const head = (text, ...acts) => h("div", { class: "head" }, h("div", { class: "where", title: text }, text), acts);

  // A new thread on a spot. The words written and not posted stay for the next one opened. It is of the version it was
  // opened on, however many come meanwhile.
  const openComposer = (anchor, point) => {
    if (card) closePop();
    hinted();
    hover(null);
    const { path } = here;
    const text = (drafts.spot && drafts.spot.text) || "";
    const keep = (now, open = true) => {
      drafts.spot = now.trim() ? { text: now, anchor, version: here.version, open } : null;
      keepDrafts();
    };
    const label = anchor.w ? `${T.area} · ${anchor.label}` : anchor.label;
    const close = () => {
      keep(c.box.value, false);
      closePop();
    };
    const c = composer({
      hint: T.write,
      keepWord: T.keep,
      draft: text,
      changed: keep,
      onEscape: close,
      submit: async (said, send) => {
        const done = await act({ do: "start", anchor, text: said, send }, path);
        if (card && card.node === node) closePop();
        return done;
      },
    });
    const node = h("div", { class: "pop", role: "dialog", "aria-label": T.comment }, head(label, icon("close", T.close, close)), anchor.quote !== anchor.label && h("div", { class: "quote" }, anchor.quote), c.node);
    card = { node, spot: true, close };
    const f = frame.getBoundingClientRect();
    place(node, point ? f.left + point.x : innerWidth / 2 - 160, point ? f.top + point.y : innerHeight / 3);
    c.box.focus();
    render();
  };

  // -- a thread ------------------------------------------------------------------------------------
  const placeOf = (t) => {
    if (t.entries[0] && t.entries[0].form) return t.entries[0].text ? `${T.form} · ${t.entries[0].text}` : T.form;
    if (!t.anchor) return T.wholePage;
    return t.anchor.w ? `${T.area} · ${t.anchor.label}` : t.anchor.label || t.anchor.path;
  };
  const fields = (rows) => h("dl", { class: "fields" }, rows.map(([k, v]) => [k && h("dt", {}, k), h("dd", {}, v)]));
  const openCard = (id, from) => {
    if (card && card.thread === id) return closePop();
    if (!thread(id)) return;
    closePop();
    closeMenu();
    const msgs = h("div", { class: "msgs" });
    const stage = h("div");
    const top = h("div");
    const gone = h("div", { class: "gone" }, T.gone);
    const c = composer({
      hint: T.reply,
      keepWord: T.keepReply,
      draft: drafts.replies[id] || "",
      changed: (now) => {
        if (now.trim()) drafts.replies[id] = now;
        else delete drafts.replies[id];
        keepDrafts();
      },
      onEscape: () => closePop(),
      submit: (text, send) => act({ do: "reply", thread: id, text, send }),
    });
    const node = h("div", { class: "pop card", role: "dialog", "aria-label": T.comment, "data-thread": id }, top, msgs, stage, c.node);
    // What is being changed keeps its box while the rest is drawn anew.
    let editing = null;
    let sure = 0;
    const edit = (e) => {
      const box = h("textarea", { "aria-label": T.edit });
      const err = h("div", { class: "err", role: "alert" });
      const stop = () => {
        editing = null;
        fill();
      };
      const save = async () => {
        if (!box.value.trim()) return;
        try {
          await act({ do: "edit", thread: id, entry: e.id, text: box.value.trim() });
          stop();
        } catch (why) {
          err.textContent = why.message;
        }
      };
      box.value = e.text;
      box.addEventListener("input", () => grow(box));
      box.addEventListener("keydown", (k) => {
        if (k.isComposing) return;
        if (k.key === "Enter" && (mac ? k.metaKey : k.ctrlKey)) save();
        else if (k.key !== "Escape") return;
        else stop();
        k.preventDefault();
        k.stopPropagation();
      });
      editing = { id: e.id, node: h("div", { class: "editbox" }, box, h("div", { class: "row" }, err, button(T.cancel, stop), button(T.save, save, "primary"))) };
      fill();
      grow(box);
      box.focus();
    };
    const remove = (entry) => act({ do: "delete", thread: id, entry }).catch(sorry);
    const entry = (e, i) => {
      const acts = e.editable && editing?.id !== e.id && [icon("edit", T.edit, () => edit(e)), i > 0 && icon("trash", T.delete, () => remove(e.id))];
      const words = e.form ? fields(e.form) : h("div", { class: "text" }, e.text);
      return h(
        "div",
        { class: "msg", "data-by": e.by },
        h("div", { class: "who" }, h("bdi", {}, e.who), h("time", {}, e.at), e.edited && h("span", { class: "edited" }, T.edited), e.unsent && h("span", { class: "tag" }, T.unsent), acts && h("span", { class: "acts" }, acts)),
        editing && editing.id === e.id ? editing.node : words,
      );
    };
    const sendThis = async (e) => {
      e.currentTarget.disabled = true;
      try {
        await act({ do: "send", thread: id });
        toast(T.sent);
      } catch (why) {
        toast(T.notSent + why.message, { bad: true });
      }
      fill();
    };
    // Whether its place is there, which the page says again at every move in it.
    const mark = () => {
      const t = thread(id);
      gone.hidden = !(t && t.here && t.anchor && placedOnce && !placed[id]);
    };
    // Drawn anew only when the thread is another: a button being pressed, words selected and the focus stay.
    let drawn = "";
    const refresh = () => {
      mark();
      if (JSON.stringify(thread(id)) !== drawn) fill();
    };
    const fill = () => {
      const t = thread(id);
      if (!t) return closePop();
      drawn = JSON.stringify(t);
      mark();
      const resolve = async () => {
        try {
          await act({ do: "resolve", thread: id, resolved: !t.resolved });
          if (card && card.thread === id) closePop();
        } catch (e) {
          sorry(e);
        }
      };
      // Asked once more, in place, for three seconds.
      const removeAll = () => {
        if (sure) {
          clearTimeout(sure);
          return remove(t.entries[0].id);
        }
        sure = setTimeout(() => {
          sure = 0;
          if (card && card.node === node) fill();
        }, 3000);
        fill();
      };
      const del = sure ? h("button", { class: "icon danger", type: "button", onclick: removeAll }, T.deleteSure) : icon("trash", T.delete, removeAll);
      top.replaceChildren(
        head(placeOf(t), h("span", { class: "no" }, `#${id}`), icon(t.resolved ? "reopen" : "check", t.resolved ? T.reopen : T.resolve, resolve), del, icon("close", T.close, () => closePop())),
        ...(t.anchor && t.anchor.quote && t.anchor.quote !== t.anchor.label ? [h("div", { class: "quote" }, t.anchor.quote)] : []),
        gone,
      );
      const low = msgs.scrollTop + msgs.clientHeight >= msgs.scrollHeight - 4;
      const at = editing && document.activeElement && editing.node.contains(document.activeElement) ? document.activeElement : null;
      msgs.replaceChildren(...t.entries.map(entry));
      if (at) at.focus();
      if (low) msgs.scrollTop = msgs.scrollHeight;
      const row = t.stage
        ? h("div", { class: "run", "data-stage": t.stage.kind }, busy(t) && h("span", { class: "spin" }), h("span", { class: "grow" }, t.stage.text), t.stage.again && h("button", { type: "button", onclick: sendThis }, T.again))
        : t.unsent > 0 && h("div", { class: "run", "data-stage": "unsent" }, h("span", { class: "grow" }, T.unsent), h("button", { type: "button", onclick: sendThis }, T.send));
      stage.replaceChildren(...(row ? [row] : []));
    };
    card = { node, thread: id, mark, refresh };
    fill();
    sendPins();
    const p = placed[id];
    const f = frame.getBoundingClientRect();
    if (p && !from) place(node, f.left + p.left + 4, f.top + p.top + 22);
    else place(node, from ? from.x : innerWidth - 380, from ? from.y : innerHeight / 3);
    msgs.scrollTop = msgs.scrollHeight;
    const t = thread(id);
    if (t.anchor && t.here) toPage({ type: "reveal", path: t.anchor.path, y: t.anchor.y });
    c.box.focus({ preventScroll: true });
    render();
  };

  // -- the bar -----------------------------------------------------------------------------------------
  const tool = (name, label, onclick, props) => h("button", { type: "button", title: label, "aria-label": label, "data-tool": name, onclick, ...props }, glyph(name));
  const popup = { "aria-haspopup": "menu", "aria-expanded": "false" };
  const count = h("span", { class: "count" });
  const modeBtn = tool("comment", T.comment, () => setMode(!commenting));
  const listBtn = tool("list", T.comments, () => (drawer ? closeSide() : openDrawer()));
  const verBtn = h("button", { class: "ver", type: "button", title: T.versions, "data-tool": "versions", ...popup, onclick: () => toggleMenu(verBtn, "ver-menu", T.versions, versionRows) });
  const devicesBtn = tool("devices", T.devices, () => toggleMenu(devicesBtn, "links", T.devices, linkRows), popup);
  const moreBtn = tool("more", T.more, () => toggleMenu(moreBtn, "more-menu", T.more, moreRows), popup);
  const TUCKED = "janus:artifact:bar";
  const tuck = (away) => {
    store.set(TUCKED, away ? "away" : null);
    closeMenu();
    bar.classList.toggle("away", away);
    for (const b of bar.children) b.inert = away !== (b === showBtn);
    (away ? showBtn : hideBtn).focus({ preventScroll: true });
  };
  // Out of the way of what lies under it: only a sliver at the window's edge is left.
  const hideBtn = tool("right", T.hide, () => tuck(true), { class: "tuck" });
  const showBtn = tool("left", T.show, () => tuck(false), { class: "untuck" });
  listBtn.append(count);
  const bar = h("div", { class: "bar", role: "toolbar", "aria-label": T.bar }, mayWrite && [modeBtn, listBtn], verBtn, data.devices && devicesBtn, moreBtn, hideBtn, showBtn);
  const olderText = h("span");
  const older = h("div", { class: "older", role: "status", hidden: true }, olderText, button(T.older, () => show(newest(), "pushState")), icon("close", T.close, () => ((olderSeen = versions.older), render())));
  let olderSeen = "";

  // -- menus over the bar ---------------------------------------------------------------------------------
  let menu = null;
  const closeMenu = (refocus) => {
    if (!menu) return;
    const { node, from } = menu;
    menu = null;
    node.remove();
    from.classList.remove("on");
    from.setAttribute("aria-expanded", "false");
    if (refocus) from.focus();
  };
  const toggleMenu = async (from, cls, label, rows) => {
    if (menu && menu.from === from) return closeMenu(true);
    closeMenu();
    const node = h("div", { class: `menu ${cls}`, role: cls === "links" ? "dialog" : "menu", "aria-label": label, tabindex: "-1" });
    menu = { node, from, rows };
    from.classList.add("on");
    from.setAttribute("aria-expanded", "true");
    node.append(...(await rows()).filter(Boolean));
    // Closed while it waited.
    if (!menu || menu.node !== node) return;
    ui.append(node);
    const r = from.getBoundingClientRect();
    const right = Math.max(8, Math.min(innerWidth - r.right, innerWidth - 8 - node.offsetWidth));
    Object.assign(node.style, { right: `${right}px`, bottom: `${innerHeight - r.top + 6}px` });
    appear(node);
    (node.querySelector("[aria-checked=true]") || node.querySelector("[role^=menuitem], .copy") || node).focus({ preventScroll: true });
    node.addEventListener("keydown", (e) => {
      const all = [...node.querySelectorAll("[role^=menuitem]")];
      const i = all.indexOf(document.activeElement);
      const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: all.length - 1 }[e.key];
      if (to === undefined || !all.length) return;
      e.preventDefault();
      all[(to + all.length) % all.length].focus();
    });
  };
  addEventListener("pointerdown", (e) => menu && !menu.node.contains(e.target) && !menu.from.contains(e.target) && closeMenu(), true);
  // A click inside the page takes the focus from this window without a pointer event here.
  addEventListener("blur", () => closeMenu());
  const item = (name, label, onclick) => h("button", { class: "mi", type: "button", role: "menuitem", "data-item": name, onclick: () => (closeMenu(), onclick()) }, glyph(name, "mic"), h("span", {}, label));

  const versionRows = () => {
    // The title only where it tells the versions apart.
    const renamed = versions.list.some((v) => v.title !== versions.list[0].title);
    return versions.list.map((v) => {
      const now = v.version === here.version;
      const diff = mayWrite && !now && h("span", { class: "chip", role: "button", tabindex: "0", onclick: (e) => (e.stopPropagation(), closeMenu(), openChanges(Math.min(v.version, here.version), Math.max(v.version, here.version))) }, T.diff);
      return h(
        "div",
        { class: "mrow" },
        h(
          "button",
          { class: "mi", type: "button", role: "menuitemradio", "aria-checked": String(now), "data-version": v.version, onclick: () => (closeMenu(), now || show(v, "pushState")) },
          glyph(now ? "check" : "", "tick"),
          h("span", { class: "mi-body" }, h("span", { class: "mi-title" }, h("span", { class: "mi-name" }, `v${v.version}`, renamed && ` · ${v.title}`), v.newest && h("span", { class: "mi-tag" }, T.latest)), v.description && h("span", { class: "mi-note" }, v.description), h("span", { class: "mi-note" }, v.at)),
        ),
        diff,
      );
    });
  };
  const copy = async (text, from) => {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      // The browser refused it (a setting, a policy): the older way, from a selected field.
      const field = h("textarea", { class: "offscreen", readonly: true });
      field.value = text;
      from.after(field);
      field.select();
      const done = document.execCommand("copy");
      field.remove();
      from.focus();
      if (!done) return;
    }
    const was = from.textContent;
    from.textContent = T.copied;
    setTimeout(() => (from.textContent = was), 1500);
  };
  // Asked for anew each time they are shown: this Mac's addresses change with the network it is on.
  const linkRows = async () => {
    let now;
    try {
      now = await (await ask(here.path, ".devices")).json();
    } catch (e) {
      now = { about: e.message, list: [] };
    }
    return [
      h("div", { class: "mlbl" }, T.devices),
      h("div", { class: "about" }, now.about),
      ...now.list.map((l) => {
        const b = h("button", { class: "btn copy", type: "button", "aria-label": `${T.copyLink} ${l.network} ${l.host}`, "aria-live": "polite", onclick: () => copy(l.url, b) }, T.copyLink);
        return h("div", { class: "link", "data-url": l.url }, h("div", { class: "link-where" }, h("span", {}, l.network), h("span", { class: "link-host", title: l.url }, l.host)), b);
      }),
    ];
  };
  const choice = (label, name, options, now, pick) => {
    const all = options.map(([value, text]) =>
      h("button", { type: "button", "aria-pressed": String(value === now), "data-value": value, onclick: (e) => (all.forEach((b) => b.setAttribute("aria-pressed", String(b === e.currentTarget))), pick(value)) }, text),
    );
    return h("div", { class: "mgrp", role: "group", "aria-label": label, "data-choice": name }, h("div", { class: "mlbl" }, label), h("div", { class: "mseg" }, all));
  };
  const save = async (as) => {
    try {
      const blob = await (await ask(here.path, `.export?as=${as}`)).blob();
      const a = h("a", { href: URL.createObjectURL(blob), download: `${here.file}.${as}` });
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 60000);
    } catch (e) {
      sorry(e);
    }
  };
  const moreRows = () => [
    choice(T.appearance, "theme", [["system", T.system], ["light", T.light], ["dark", T.dark]], theme, (now) => {
      theme = now;
      store.set(THEME, now === "system" ? null : now);
      paint();
    }),
    choice(T.width, "width", [[0, T.full], [1280, "1280"], [700, "700"], [400, "400"]], width, (now) => {
      width = now;
      fitWidth();
    }),
    h("div", { class: "msep" }),
    mayWrite && item("code", T.source, openSource),
    mayWrite && versions.list.length > 1 && item("compare", T.compare, () => {
      const earlier = versions.list.find((v) => v.version < here.version);
      if (earlier) openChanges(earlier.version, here.version);
      else openChanges(here.version, newest().version);
    }),
    item("search", T.find, openFind),
    mayWrite && item("download", T.exportHtml, () => save("html")),
    mayWrite && item("download", T.exportZip, () => save("zip")),
    item("print", T.print, () => toPage({ type: "print" })),
    h("div", { class: "msep" }),
    h("div", { class: "about" }, T.notice),
  ];

  // -- words in the page ------------------------------------------------------------------------------------
  let finder = null;
  const closeFind = () => {
    if (!finder) return;
    finder.node.remove();
    finder = null;
    toPage({ type: "find", query: "", step: 0 });
  };
  const openFind = () => {
    if (finder) return finder.input.select();
    const input = h("input", { type: "search", placeholder: T.find, "aria-label": T.find });
    const count = h("span", { class: "fcnt", role: "status" });
    const look = (step) => toPage({ type: "find", query: input.value.trim(), step });
    input.addEventListener("input", () => look(0));
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing) return;
      e.preventDefault();
      look(e.shiftKey ? -1 : 1);
    });
    const node = h("div", { class: "findbar", role: "search" }, input, count, icon("up", T.previous, () => look(-1)), icon("down", T.next, () => look(1)), icon("close", T.close, closeFind));
    finder = { node, input, count };
    ui.append(node);
    input.focus();
  };

  // -- the drawers at the side ----------------------------------------------------------------------------------
  // One at a time: the comments (`drawer`), or a look into the versions (`source`).
  let drawer = null;
  let source = null;
  const aside = (label, cls, ...top) => {
    const node = h("aside", { class: `drawer ${cls}`, "aria-label": label }, h("div", { class: "top" }, h("h2", {}, label), top, icon("close", T.close, () => closeSide())));
    ui.append(node);
    appear(node);
    return node;
  };
  const closeSide = () => {
    const was = drawer || source;
    if (!was) return;
    drawer = source = null;
    sendProblem = "";
    leave(was.node);
    tab = "open";
    render();
  };
  const openDrawer = () => {
    if (drawer) return;
    closeSide();
    closeMenu();
    setMode(false);
    const node = aside(T.comments, "comments");
    const seg = h("div", { class: "seg", role: "tablist" });
    const chips = h("div", { class: "chips" });
    const input = h("input", { type: "search", placeholder: T.search, "aria-label": T.search });
    const list = h("div", { class: "list" });
    const all = h("div", { class: "sendall" });
    const whole = composer({
      hint: T.whole,
      keepWord: T.keep,
      draft: drafts.page,
      changed: (now) => {
        drafts.page = now;
        keepDrafts();
      },
      submit: (text, send) => act({ do: "start", text, send }),
    });
    input.value = filter;
    input.addEventListener("input", () => {
      filter = input.value;
      render();
    });
    node.append(seg, h("div", { class: "filters" }, chips, input), list, all, whole.node);
    drawer = { node, seg, chips, list, all };
    render();
  };
  // Draws `to` anew with `nodes`: what has the focus there keeps it, and the list its place.
  const redraw = (to, nodes) => {
    const at = to.contains(document.activeElement) ? document.activeElement.dataset.key : null;
    const top = to.scrollTop;
    to.replaceChildren(...nodes.flat(Infinity).filter(Boolean));
    to.scrollTop = top;
    const again = at && [...to.querySelectorAll("[data-key]")].find((n) => n.dataset.key === at);
    if (again) again.focus({ preventScroll: true });
  };
  const matches = (t) => {
    if (writer !== "everyone" && !t.entries.some((e) => e.by === writer)) return false;
    const q = filter.trim().toLowerCase();
    const said = [placeOf(t), t.anchor && t.anchor.quote, ...t.entries.flatMap((e) => [e.text, ...(e.form || []).flat()])];
    return !q || said.some((s) => s && s.toLowerCase().includes(q));
  };
  const row = (t) => {
    const [first] = t.entries;
    const replies = t.entries.length - 1;
    const note = t.stage ? t.stage.text : "";
    const meta = [!t.here && `v${t.home}`, first && first.who, first && first.at, replies > 0 && words("replies", replies)].filter(Boolean).join(" · ");
    const open = (e) => {
      // On the version that has it, when this one has not.
      if (!t.here) {
        const home = versions.list.find((v) => v.version === t.home);
        if (home && home.version !== here.version) {
          opening = t.id;
          return show(home, "pushState");
        }
      }
      const r = e.currentTarget.getBoundingClientRect();
      openCard(t.id, t.anchor && placed[t.id] ? null : { x: r.left - 14, y: r.top + 20 });
    };
    return h(
      "button",
      { class: `item${card && card.thread === t.id ? " on" : ""}`, type: "button", "data-thread": t.id, "data-key": `t${t.id}`, onclick: open },
      h("div", { class: "where" }, h("span", { class: "num" }, String(t.id)), busy(t) && h("span", { class: "spin" }), h("span", { class: "at" }, placeOf(t)), t.unsent > 0 && h("span", { class: "tag" }, T.unsent)),
      h("div", { class: "first" }, first ? (first.form ? first.form.map(([k, v]) => (k ? `${k}: ${v}` : v)).join(" · ") : first.text) : ""),
      note && h("div", { class: `note${t.stage.kind === "failed" ? " bad" : ""}` }, note),
      h("div", { class: "meta" }, meta),
    );
  };
  const read = (v) => (typeof v === "string" ? v : v === null || v === undefined ? "" : Array.isArray(v) && v.every((x) => typeof x === "string") ? v.join(", ") : JSON.stringify(v));
  const formRow = (f) =>
    h(
      "div",
      { class: "item form", "data-form": f.label },
      h("div", { class: "where" }, h("span", { class: "at" }, f.label ? `${T.form} · ${f.label}` : T.form), h("span", { class: "tag" }, T.unsent)),
      fields(f.data && typeof f.data === "object" && !Array.isArray(f.data) ? Object.entries(f.data).map(([k, v]) => [k, read(v)]) : [["", read(f.data)]]),
      h("button", { class: "discard", type: "button", onclick: () => (keepForms(forms.filter((o) => o.label !== f.label)), render()) }, T.discard),
    );
  let sending = false;
  let sendProblem = "";
  const sendAll = async () => {
    if (sending) return;
    sending = true;
    sendProblem = "";
    render();
    const gone = JSON.stringify(forms);
    try {
      await act({ do: "send", forms });
      // One handed in meanwhile is not sent yet.
      keepForms(forms.filter((f) => !gone.includes(JSON.stringify(f))));
      if (gone !== "[]") toPage({ type: "sent" });
      toast(T.sent);
    } catch (e) {
      sendProblem = T.notSent + e.message;
    }
    sending = false;
    render();
  };
  const drawDrawer = () => {
    const inTab = (t) => t.resolved === (tab === "resolved");
    const at = comments.threads.filter((t) => t.here);
    const n = (resolved) => at.filter((t) => t.resolved === resolved).length + (resolved ? 0 : forms.length);
    const pick = (now, label, on, go) => h("button", { type: "button", class: on ? "on" : "", "data-key": label, ...go }, now);
    redraw(drawer.seg, [["open", T.open], ["resolved", T.resolved]].map(([key, label]) => pick(`${label} ${n(key === "resolved")}`, key, tab === key, { role: "tab", "aria-selected": String(tab === key), onclick: () => ((tab = key), (drawer.list.scrollTop = 0), render()) })));
    redraw(drawer.chips, [["everyone", T.everyone], ["person", T.you], ["agent", T.agent]].map(([key, label]) => pick(label, key, writer === key, { "aria-pressed": String(writer === key), onclick: () => ((writer = key), render()) })));
    const listed = at.filter((t) => inTab(t) && matches(t)).reverse();
    const waiting = tab === "open" && writer !== "agent" ? forms.filter((f) => !filter.trim() || `${f.label} ${JSON.stringify(f.data)}`.toLowerCase().includes(filter.trim().toLowerCase())) : [];
    const others = comments.threads.filter((t) => !t.here && inTab(t) && matches(t)).sort((a, b) => b.home - a.home || b.id - a.id);
    const filtered = writer !== "everyone" || filter.trim();
    const none = !listed.length && !waiting.length && h("div", { class: "empty" }, filtered ? T.noneFound : tab === "open" ? T.noneOpen : T.noneResolved);
    redraw(drawer.list, [
      waiting.map(formRow),
      listed.map(row),
      none,
      others.length > 0 && h("button", { class: "others", type: "button", "data-key": "others", "aria-expanded": String(othersOpen), onclick: () => ((othersOpen = !othersOpen), render()) }, words("otherVersions", others.length), glyph("down")),
      othersOpen && others.map(row),
    ]);
    const unsent = comments.unsent + forms.length;
    redraw(drawer.all, [
      sendProblem && h("div", { class: "err", role: "alert" }, sendProblem),
      unsent > 0 && h("button", { class: "btn primary", type: "button", "data-key": "all", disabled: sending, onclick: sendAll }, sending ? T.sending : words("sendAll", unsent)),
    ]);
  };

  // -- a look into the versions -----------------------------------------------------------------------------------
  const look = (label) => {
    closeSide();
    closePop();
    setMode(false);
    const node = aside(label, "source");
    source = { node };
    render();
    return node;
  };
  const openSource = async () => {
    const node = look(T.source);
    const tabs = h("div", { class: "src-tabs", role: "tablist" });
    const about = h("div", { class: "src-bar" });
    const code = h("pre", { class: "src-code", tabindex: "0" }, "…");
    node.append(tabs, about, code);
    try {
      const { files } = await (await ask(here.path, ".source")).json();
      const open = (f) => {
        tabs.replaceChildren(...files.map((o) => h("button", { class: `src-tab${o === f ? " on" : ""}`, type: "button", role: "tab", "aria-selected": String(o === f), onclick: () => open(o) }, o.path)));
        const b = f.text !== null && button(T.copy, () => copy(f.text, b));
        about.replaceChildren(h("span", {}, `${f.path} · ${f.size}`), ...(b ? [b] : []));
        code.textContent = f.text ?? f.note;
        code.scrollTop = 0;
      };
      open(files[0]);
    } catch (e) {
      code.textContent = e.message;
    }
  };
  const SIGN = { added: "+", removed: "−" };
  const openChanges = (from, to) => {
    const node = look(T.compare);
    const choose = (label, now) => {
      const s = h("select", { "aria-label": label, onchange: () => draw() }, versions.list.map((v) => h("option", { value: v.version, selected: v.version === now }, `v${v.version}`)));
      return s;
    };
    const [a, b] = [choose(T.from, from), choose(T.to, to)];
    const list = h("div", { class: "src-code diff", tabindex: "0" });
    let asked = 0;
    const draw = async () => {
      const mine = ++asked;
      list.textContent = "…";
      try {
        const { files, none } = await (await ask(here.path, `.changes?from=${a.value}&to=${b.value}`)).json();
        if (mine !== asked) return;
        list.replaceChildren(
          ...files.flatMap((f) => [
            h("div", { class: "dfile" }, f.path, f.what && h("span", { class: "what" }, f.what)),
            f.note && h("div", { class: "dskip" }, f.note),
            ...f.rows.map((r) => (r.kind === "skipped" ? h("div", { class: "dskip" }, r.text) : h("div", { class: `dl ${r.kind}` }, h("span", { class: "dk" }, SIGN[r.kind] || ""), h("span", { class: "dt" }, r.text)))),
          ].filter(Boolean)),
          ...(files.length ? [] : [h("div", { class: "empty" }, none)]),
        );
      } catch (e) {
        if (mine === asked) list.textContent = e.message;
      }
    };
    node.append(h("div", { class: "src-bar pick" }, a, h("span", {}, "→"), b), list);
    draw();
  };

  // -- all of it ------------------------------------------------------------------------------------------------------
  const render = () => {
    const open = comments.threads.filter((t) => t.here && !t.resolved).length + forms.length;
    count.textContent = String(open);
    count.hidden = !open;
    modeBtn.classList.toggle("on", commenting);
    modeBtn.setAttribute("aria-pressed", String(commenting));
    modeBtn.title = commenting ? T.commenting : T.comment;
    listBtn.classList.toggle("on", !!drawer);
    listBtn.setAttribute("aria-expanded", String(!!drawer));
    document.body.classList.toggle("beside", !!drawer);
    verBtn.hidden = versions.list.length < 2;
    verBtn.setAttribute("aria-label", `${T.versions} v${here.version}`);
    verBtn.replaceChildren(h("span", {}, `v${here.version}`), glyph("down"));
    olderText.textContent = versions.older;
    older.hidden = !versions.older || versions.older === olderSeen;
    if (menu && menu.from === verBtn) {
      const at = document.activeElement && document.activeElement.dataset.version;
      menu.node.replaceChildren(...versionRows());
      const same = at && menu.node.querySelector(`[data-version="${at}"]`);
      if (same) same.focus();
    }
    if (drawer) drawDrawer();
    if (card && card.refresh) card.refresh();
    if (opening && known && thread(opening) && thread(opening).here) {
      const id = opening;
      opening = 0;
      if (thread(id).resolved) tab = "resolved";
      openCard(id);
      return;
    }
    sendPins();
    drawPins();
  };
  // The thread to open once the version it is on is shown.
  let opening = 0;

  // -- the page's word ---------------------------------------------------------------------------------------------------
  const text = (v, n) => String(v ?? "").slice(0, n);
  const num = (v) => (Number.isFinite(v) ? v : 0);
  const rect = (r) => (r && typeof r === "object" ? { x: num(r.x), y: num(r.y), w: num(r.w), h: num(r.h) } : null);
  const heard = {
    ready: () => {
      ready = true;
      toPage({ type: "theme", theme });
      if (resume) toPage({ type: "resume", ...resume });
      typed = resume ? resume.typed : [];
      resume = null;
      toPage({ type: "mode", on: commenting });
      sendPins();
    },
    scrolled: (m) => (scrolled = { x: num(m.x), y: num(m.y) }),
    typed: (m) => (typed = Array.isArray(m.typed) ? m.typed.slice(0, 200) : []),
    placed: (m) => {
      placed = {};
      placedOnce = true;
      for (const [id, p] of Object.entries(Object(m.map))) placed[id] = { ...rect(p), left: num(p.left), top: num(p.top), tip: text(p.tip, 2) };
      drawPins();
      if (card && card.mark) card.mark();
    },
    found: (m) => finder && (finder.count.textContent = !finder.input.value.trim() ? "" : m.total ? `${num(m.current)} / ${num(m.total)}` : T.noMatch),
    escape: () => escape(),
    hover: (m) => hover(rect(m.rect)),
    drag: (m) => dragBox(rect(m.rect)),
    // Only while the person is commenting, and it but opens a box for them to write in.
    pick: (m) => {
      const a = m.anchor;
      if (!commenting || !a || typeof a.path !== "string") return;
      const anchor = { path: text(a.path, 600), label: text(a.label, 60), quote: text(a.quote, 500), html: text(a.html, 400), x: num(a.x), y: num(a.y), ...(num(a.w) ? { w: num(a.w), h: num(a.h) } : {}) };
      openComposer(anchor, rect(m.at));
    },
    form: (m) => {
      if (!mayWrite) return toast(T.formNotKept, { bad: true });
      const f = { label: text(m.label, 120), data: m.data ?? null };
      if (JSON.stringify(f).length > MAX_FORM) return toast(T.failed, { bad: true });
      const others = forms.filter((o) => o.label !== f.label);
      keepForms([...others, f].slice(-MAX_FORMS));
      tab = "open";
      openDrawer();
      render();
      toast(T.formKept);
    },
    save: (m) => typeof m.value === "string" && m.value.length <= MAX_STATE && store.set(stateAt(here.version), m.value),
    load: (m) => toPage({ type: "loaded", id: m.id, value: stateFor(here.version) }),
  };
  addEventListener("message", (e) => {
    const m = e.data;
    if (e.source === frame.contentWindow && m && m.janus === 1 && Object.hasOwn(heard, m.type)) heard[m.type](m);
  });

  // -- keys ----------------------------------------------------------------------------------------------------------------
  const MOVES = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "PageUp", "PageDown", "Home", "End", " "];
  const escape = () => {
    if (menu) closeMenu(true);
    else if (finder) closeFind();
    else if (card) (card.close || closePop)();
    else if (commenting) setMode(false);
    else closeSide();
  };
  addEventListener("keydown", (e) => {
    if (e.defaultPrevented || e.isComposing) return;
    if (e.key === "Escape") return escape();
    // With nothing here in use, the keys that move through a page are the page's, before it was ever clicked. They
    // are told rather than the page given the focus: moved as the page comes up, it leaves Chrome's processes at
    // odds over who has the keys, and words written after it are lost.
    if (document.activeElement !== document.body || e.metaKey || e.ctrlKey || e.altKey || !MOVES.includes(e.key)) return;
    e.preventDefault();
    toPage({ type: "key", key: e.key, code: e.code, shift: e.shiftKey });
  });
  addEventListener("resize", () => {
    closeMenu();
    fitWidth();
  });

  // Comments written before they were kept on the server, and not sent then: they go there now.
  const bringOver = async () => {
    for (const v of versions.list) {
      const key = at(`v${v.version}:comments`);
      const was = store.json(key, null);
      if (!was) continue;
      const list = Array.isArray(was.comments) ? was.comments : [];
      for (const { label, data } of list.filter((c) => c.kind === "form")) keepForms([...forms.filter((o) => o.label !== label), { label, data }]);
      let left = list.filter((c) => c.kind !== "form" && (c.text || "").trim());
      if ((was.whole || "").trim()) left.push({ text: was.whole });
      try {
        for (; left.length; left = left.slice(1)) {
          const [{ text, anchor }] = left;
          await act({ do: "start", text, anchor: anchor && { ...anchor, path: anchor.selector, x: 0.5, y: 0.5 } }, v.path);
        }
      } catch {}
      store.set(key, left.length ? JSON.stringify({ comments: left }) : null);
    }
    render();
  };

  document.body.append(ui);
  ui.append(older, bar);
  mount();
  if (store.get(TUCKED)) tuck(true);
  else showBtn.inert = true;
  render();
  listen();
  if (mayWrite) {
    bringOver();
    if (drafts.spot && drafts.spot.open && drafts.spot.version === here.version) openComposer(drafts.spot.anchor);
  }
  // What the end-to-end tests read of the frame.
  window.__janusFrame = {
    state: () => ({ version: here.version, ready, commenting, live: heardAt, drawer: !!drawer, card: card ? card.thread || "spot" : null, threads: comments.threads, unsent: comments.unsent, forms, pins: Object.values(pins).filter((p) => !p.hidden).map((p) => Number(p.dataset.thread)), scrolled }),
  };
})();
