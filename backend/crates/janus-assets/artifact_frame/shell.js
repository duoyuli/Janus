// The frame Janus serves around a published page (`http::artifacts::shell`): the page in a
// sandboxed iframe, and beside it what the person is to send the agent: comments on spots of the
// page, a comment on the whole of it, and the forms the page handed in (`bridge.js`). They are kept in
// this browser until sent, each version's apart, and sent together as one message (`POST` to this
// same address). The bar switches between the artifact's versions, each at its own address, and is
// brought up to date when the person comes back to the tab. On this Mac it also lists the links that
// open the page on other devices, where there is nothing to comment with (`mayComment`). The words
// come from the server, in the run's language (`#janus-page`).
// @project-doc docs/domains/20261209-artifacts.md#page_frame
(() => {
  const data = JSON.parse(document.getElementById("janus-page").textContent);
  const T = data.text;
  const keptAt = (version) => `janus:artifact:${data.key}:v${version}:comments`;
  const stateAt = (version) => `janus:artifact:${data.key}:v${version}:state`;
  const kept = keptAt(data.version);
  const MAX_STATE = 1024 * 1024;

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
  };
  // What is kept of a version's page and not sent yet.
  const unsent = (version) => {
    let saved = {};
    try {
      saved = JSON.parse(store.get(keptAt(version)) || "{}") || {};
    } catch {}
    return { comments: Array.isArray(saved.comments) ? saved.comments : [], whole: typeof saved.whole === "string" ? saved.whole : "" };
  };
  const sendable = (u) => u.comments.filter((n) => n.kind === "form" || (n.text || "").trim()).length + (u.whole.trim() ? 1 : 0);
  // What the page keeps (`janus.save`) is each version's own, so an old version looked at again
  // writes nothing over a newer one's; a version that has kept nothing yet starts from the nearest
  // one before it. What was kept for all versions together is the first one's, for all to start from.
  const together = `janus:artifact:${data.key}:state`;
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
  let { comments, whole } = unsent(data.version);
  let next = comments.reduce((m, n) => Math.max(m, n.id || 0), 0) + 1;
  let commenting = false;
  let sending = false;
  let focused = 0;

  const h = (tag, props = {}, ...children) => {
    const el = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (k === "class") el.className = v;
      else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
      else if (v !== undefined && v !== null && v !== false) el.setAttribute(k, v === true ? "" : v);
    }
    el.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
    return el;
  };

  // The versions to switch between: a menu under the bar's version, once there is more than one.
  let versions = data.versions;
  const versionOnly = h("span", { class: "version" }, `v${data.version}`);
  const menu = h("div", { class: "versions", id: "janus-versions", role: "menu", "aria-label": T.versions, hidden: true });
  const versionBtn = h(
    "button",
    { class: "btn version-btn", type: "button", title: T.versions, "aria-label": `${T.versions} v${data.version}`, "aria-haspopup": "menu", "aria-expanded": "false", "aria-controls": "janus-versions", onclick: () => setMenu(menu.hidden) },
    `v${data.version}`,
  );
  const olderText = h("span");
  const toNewest = h("a", { class: "btn", "data-janus": "newest" }, T.toNewest);
  const older = h("div", { class: "older", role: "status" }, olderText, toNewest);
  // Puts what `button` opens right under it, inside the window.
  const below = (button, box) => {
    const under = button.getBoundingClientRect();
    box.style.top = `${under.bottom + 4}px`;
    box.style.left = `${Math.max(8, Math.min(under.left, innerWidth - box.offsetWidth - 8))}px`;
  };
  const items = () => [...menu.querySelectorAll("a")];
  const drawMenu = () => {
    // The title only where it tells the versions apart.
    const renamed = versions.list.some((v) => v.title !== versions.list[0].title);
    menu.replaceChildren(
      ...versions.list.map((v) => {
        const n = sendable(v.here ? { comments, whole } : unsent(v.version));
        return h(
          "a",
          { role: "menuitem", tabindex: "-1", href: v.path, "data-version": String(v.version), "aria-current": v.here ? "page" : null },
          h(
            "span",
            { class: "version-head" },
            h("span", { class: "version-no" }, `v${v.version}`),
            v.newest ? h("span", { class: "tag newest" }, T.newest) : null,
            v.here ? h("span", { class: "tag" }, T.here) : null,
            n ? h("span", { class: "tag unsent" }, `${T.pending} ${n}`) : null,
            h("span", { class: "version-at" }, v.at),
          ),
          renamed ? h("span", { class: "version-title" }, v.title) : null,
          v.description ? h("span", { class: "version-about" }, v.description) : null,
        );
      }),
    );
  };
  const setMenu = (open) => {
    if (open) drawMenu();
    menu.hidden = !open;
    versionBtn.setAttribute("aria-expanded", String(open));
    if (!open) return;
    below(versionBtn, menu);
    const here = menu.querySelector("[aria-current]") || items()[0];
    here.focus();
    here.scrollIntoView({ block: "nearest" });
  };
  const drawVersions = () => {
    const several = versions.list.length > 1;
    versionOnly.hidden = several;
    versionBtn.hidden = !several;
    olderText.textContent = versions.older;
    older.hidden = !versions.older;
    toNewest.href = versions.list[0].path;
    if (!menu.hidden) {
      const at = document.activeElement && document.activeElement.getAttribute("data-version");
      drawMenu();
      const same = at && menu.querySelector(`[data-version="${at}"]`);
      if (same) same.focus();
    }
  };
  // One published while the page was open is there once the person is back at it; nothing asks
  // while they are away, and nothing moves them off the version they are on.
  let asking = false;
  const refresh = async () => {
    if (asking || document.hidden) return;
    asking = true;
    try {
      const r = await fetch(".versions");
      const now = r.ok ? await r.json() : versions;
      if (JSON.stringify(now) !== JSON.stringify(versions)) {
        versions = now;
        drawVersions();
      }
    } catch {
    } finally {
      asking = false;
    }
  };
  document.addEventListener("visibilitychange", refresh);
  addEventListener("focus", refresh);
  addEventListener("pageshow", (e) => {
    if (!e.persisted) return;
    closeAll();
    refresh();
  });

  versionBtn.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown") return;
    e.preventDefault();
    setMenu(true);
  });
  menu.addEventListener("keydown", (e) => {
    const all = items();
    const at = all.indexOf(document.activeElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[e.key];
    if (to !== undefined) all[Math.max(0, Math.min(to, all.length - 1))].focus();
    else if (e.key === " ") document.activeElement.click();
    else if (e.key === "Escape") {
      setMenu(false);
      versionBtn.focus();
    } else {
      if (e.key === "Tab") setMenu(false);
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  });
  // The version looked at is not opened again.
  menu.addEventListener("click", (e) => {
    const item = e.target.closest("a");
    if (!item || e.metaKey || e.ctrlKey || e.shiftKey) return;
    if (item.hasAttribute("aria-current")) e.preventDefault();
    setMenu(false);
  });
  addEventListener("pointerdown", (e) => {
    if (!menu.hidden && !menu.contains(e.target) && !versionBtn.contains(e.target)) setMenu(false);
    if (!links.hidden && !links.contains(e.target) && !linksBtn.contains(e.target)) setLinks(false);
  });
  const closeAll = () => {
    setMenu(false);
    setLinks(false);
  };
  // A click inside the page takes the focus from this window without a pointer event here.
  addEventListener("blur", closeAll);
  addEventListener("resize", closeAll);

  // The links for other devices, asked for anew each time they are shown: this Mac's addresses
  // change with the network it is on.
  const links = h("div", { class: "links", id: "janus-links", role: "dialog", "aria-label": T.devices, tabindex: "-1", hidden: true });
  const linksBtn = h(
    "button",
    { class: "btn links-btn", type: "button", title: T.devices, "aria-label": T.devices, "aria-haspopup": "dialog", "aria-expanded": "false", "aria-controls": "janus-links", "data-janus": "devices", onclick: () => setLinks(links.hidden) },
    h("span", { class: "links-icon", "aria-hidden": "true" }),
    h("span", { class: "links-label" }, T.devices),
  );
  const copied = (said) => {
    links.querySelectorAll(".link-copy").forEach((b) => (b.textContent = T.copy));
    said.textContent = T.copied;
  };
  const copy = async (url, said) => {
    try {
      await navigator.clipboard.writeText(url);
    } catch {
      // The browser refused it (a setting, a policy): the older way, from a selected field.
      const field = h("textarea", { class: "offscreen", readonly: true });
      field.value = url;
      links.append(field);
      field.select();
      const done = document.execCommand("copy");
      field.remove();
      said.focus();
      if (!done) return;
    }
    copied(said);
  };
  const drawLinks = (now) => {
    links.replaceChildren(
      h("div", { class: "links-title" }, T.devices),
      h("div", { class: "links-about" }, now.about),
      ...now.list.map((l) => {
        const said = h("button", { class: "btn link-copy", type: "button", "aria-label": `${T.copy} ${l.network} ${l.host}`, "aria-live": "polite", onclick: () => copy(l.url, said) }, T.copy);
        return h("div", { class: "link", "data-url": l.url }, h("div", { class: "link-where" }, h("span", { class: "link-network" }, l.network), h("span", { class: "link-host", title: l.url }, l.host)), said);
      }),
    );
  };
  let linksAsked = 0;
  const setLinks = async (open) => {
    const mine = ++linksAsked;
    if (!open) {
      links.hidden = true;
      linksBtn.setAttribute("aria-expanded", "false");
      return;
    }
    let now = { about: T.devicesFailed, list: [] };
    try {
      const r = await fetch(".devices");
      if (r.ok) now = await r.json();
    } catch {}
    // Closed, or asked for again, while it waited.
    if (mine !== linksAsked) return;
    drawLinks(now);
    links.hidden = false;
    linksBtn.setAttribute("aria-expanded", "true");
    below(linksBtn, links);
    (links.querySelector(".link-copy") || links).focus();
  };
  links.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    setLinks(false);
    linksBtn.focus();
    e.stopPropagation();
  });

  // The bar, the page and the panel.
  const commentBtn = h("button", { class: "btn", type: "button", "aria-pressed": "false", "data-janus": "comment", onclick: () => setCommenting(!commenting) }, T.comment);
  const countEl = h("span", { class: "count" });
  const pendingBtn = h("button", { class: "btn", type: "button", "data-janus": "pending", onclick: () => setPanel(panel.hidden) }, T.pending, countEl);
  const bar = h(
    "header",
    { class: "bar" },
    h("span", { class: "title" }, data.title),
    versionOnly,
    versionBtn,
    h("span", { class: "grow" }),
    data.onThisMac ? linksBtn : null,
    data.mayComment ? [commentBtn, pendingBtn] : null,
  );
  const viewOnly = h("div", { class: "view-only", role: "status", hidden: data.mayComment }, T.viewOnly);
  const hint = h("div", { class: "hint", hidden: true }, T.commenting);
  const frame = h("iframe", { src: data.page, title: data.title, sandbox: "allow-scripts allow-forms allow-popups allow-modals allow-downloads" });
  const list = h("div", { class: "list" });
  const wholeBox = h("textarea", { id: "janus-whole", placeholder: T.wholePlaceholder, oninput: () => ((whole = wholeBox.value), keep(), counts()) });
  wholeBox.value = whole;
  const sendBtn = h("button", { class: "btn primary", type: "button", "data-janus": "send", onclick: () => send() }, T.send);
  const status = h("div", { class: "status", role: "status" });
  const panel = h(
    "aside",
    { class: "panel", hidden: true },
    h("h2", {}, T.pending),
    list,
    h("div", { class: "foot" }, h("label", { for: "janus-whole" }, T.whole), wholeBox, sendBtn, status, h("div", { class: "notice" }, T.notice)),
  );
  document.body.append(bar, older, hint, h("div", { class: "main" }, frame, panel), viewOnly, menu, links);

  const toFrame = (m) => frame.contentWindow && frame.contentWindow.postMessage(Object.assign({ janus: 1 }, m), "*");
  const keep = () => store.set(kept, comments.length || whole.trim() ? JSON.stringify({ comments, whole }) : null);
  const ready = () => sendable({ comments, whole });
  const counts = () => {
    const n = ready();
    countEl.textContent = String(n);
    countEl.hidden = n === 0;
    sendBtn.disabled = sending || n === 0;
  };
  const say = (text, bad) => {
    status.textContent = text || "";
    status.classList.toggle("bad", !!bad);
  };
  const setPanel = (open) => {
    panel.hidden = !open;
  };
  const setCommenting = (on) => {
    commenting = on;
    commentBtn.setAttribute("aria-pressed", String(on));
    hint.hidden = !on;
    toFrame({ type: "mode", on });
  };
  const pins = () => toFrame({ type: "pins", pins: comments.map((n, i) => ({ n: i + 1, selector: n.anchor ? n.anchor.selector : "" })).filter((p) => p.selector) });

  const where = (n) => {
    if (n.kind === "form") return n.label ? `${T.form}「${n.label}」` : T.form;
    const a = n.anchor || {};
    return a.quote ? `「${a.quote}」` : a.label || a.selector;
  };
  const render = () => {
    list.replaceChildren();
    if (!comments.length) list.append(h("div", { class: "empty" }, T.empty));
    comments.forEach((n, i) => {
      const head = h(
        "div",
        { class: "comment-head" },
        h("span", { class: "num" }, String(i + 1)),
        h("span", { class: "where", title: where(n), onclick: () => n.anchor && toFrame({ type: "focus", selector: n.anchor.selector }) }, where(n)),
        h("button", { class: "remove", type: "button", title: T.remove, "aria-label": T.remove, onclick: () => remove(n.id) }, "✕"),
      );
      let body;
      if (n.kind === "form") {
        body = h("dl", { class: "fields" }, Object.entries(n.data && typeof n.data === "object" ? n.data : { "": n.data }).map(([k, v]) => [h("dt", {}, k), h("dd", {}, [v].flat().map((x) => (typeof x === "string" ? x : JSON.stringify(x))).join(" · "))]));
      } else {
        body = h("textarea", { placeholder: T.commentPlaceholder, "data-comment": String(n.id), oninput: (e) => ((n.text = e.target.value), keep(), counts()) });
        body.value = n.text || "";
      }
      list.append(h("div", { class: `comment${n.id === focused ? " on" : ""}`, "data-n": String(i + 1) }, head, body));
    });
    counts();
    pins();
  };
  const remove = (id) => {
    comments = comments.filter((n) => n.id !== id);
    keep();
    render();
  };
  const focusComment = (id) => {
    focused = id;
    setPanel(true);
    render();
    const box = list.querySelector(`[data-comment="${id}"]`);
    const card = box ? box.closest(".comment") : list.querySelector(".comment.on");
    if (card) card.scrollIntoView({ block: "nearest" });
    if (box) box.focus();
  };

  addEventListener("message", (e) => {
    const m = e.data;
    if (e.source !== frame.contentWindow || !m || m.janus !== 1) return;
    if (m.type === "ready") {
      toFrame({ type: "mode", on: commenting });
      pins();
    } else if (!data.mayComment && ["pick", "mode", "open", "form"].includes(m.type)) {
      // Nothing goes from here: a form says so, and what the page itself keeps still works below.
      if (m.type !== "form") return;
      viewOnly.textContent = T.formNotSent;
      viewOnly.classList.add("bad");
    } else if (m.type === "pick" && m.anchor && typeof m.anchor.selector === "string") {
      const a = m.anchor;
      const comment = { id: next++, kind: "comment", text: "", anchor: { selector: String(a.selector).slice(0, 300), quote: String(a.quote || "").slice(0, 1000), html: String(a.html || "").slice(0, 400), label: String(a.label || "").slice(0, 60) } };
      comments.push(comment);
      keep();
      say("");
      focusComment(comment.id);
    } else if (m.type === "mode") {
      setCommenting(!!m.on);
    } else if (m.type === "open") {
      const n = comments[(m.n | 0) - 1];
      if (n) focusComment(n.id);
    } else if (m.type === "form") {
      const label = String(m.label || "").slice(0, 120);
      const old = comments.find((n) => n.kind === "form" && n.label === label);
      const comment = { id: old ? old.id : next++, kind: "form", label, data: m.data };
      comments = old ? comments.map((n) => (n === old ? comment : n)) : [...comments, comment];
      keep();
      focusComment(comment.id);
      say(T.formAdded);
    } else if (m.type === "save" && typeof m.value === "string" && m.value.length <= MAX_STATE) {
      store.set(stateAt(data.version), m.value);
    } else if (m.type === "load") {
      toFrame({ type: "loaded", id: m.id, value: stateFor(data.version) });
    }
  });
  addEventListener("keydown", (e) => {
    if (e.key === "Escape" && commenting) setCommenting(false);
  });

  const send = async () => {
    const out = [];
    for (const n of comments) {
      if (n.kind === "form") out.push({ kind: "form", label: n.label, data: n.data });
      else if ((n.text || "").trim()) out.push({ kind: "comment", text: n.text.trim(), anchor: n.anchor });
    }
    if (whole.trim()) out.push({ kind: "comment", text: whole.trim() });
    if (!out.length || sending) return;
    sending = true;
    counts();
    say(T.sending);
    try {
      const r = await fetch(location.pathname, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ comments: out }) });
      if (!r.ok) {
        let why = `${r.status}`;
        try {
          why = (await r.json()).message || why;
        } catch {}
        throw new Error(why);
      }
      comments = [];
      whole = "";
      wholeBox.value = "";
      keep();
      setCommenting(false);
      render();
      say(T.sent);
      toFrame({ type: "sent" });
    } catch (err) {
      say(`${T.failed}${err.message}`, true);
    } finally {
      sending = false;
      counts();
    }
  };

  render();
  drawVersions();
  if (data.mayComment && ready()) setPanel(true);
  // What the end-to-end tests read of the frame.
  window.__janusFrame = { state: () => ({ commenting, panel: !panel.hidden, comments: comments.map((n, i) => ({ n: i + 1, kind: n.kind, text: n.text || "", label: n.label || "", anchor: n.anchor || null, data: n.data ?? null })), whole, ready: ready(), status: status.textContent }) };
})();
