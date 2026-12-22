// The frame Janus serves around a published page (`http::artifacts::shell`): the page in a
// sandboxed iframe, and beside it what the person is to send the agent: comments on spots of the
// page, a comment on the whole of it, and the forms the page handed in (`bridge.js`). They are kept in
// this browser until sent, and sent together as one message (`POST` to this same address). The
// words come from the server, in the run's language (`#janus-page`).
// @project-doc docs/domains/20261209-artifacts.md#page_frame
(() => {
  const data = JSON.parse(document.getElementById("janus-page").textContent);
  const T = data.text;
  const kept = `janus:artifact:${data.key}:v${data.version}:comments`;
  const stateKey = `janus:artifact:${data.key}:state`;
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
  let saved = {};
  try {
    saved = JSON.parse(store.get(kept) || "{}") || {};
  } catch {}
  let comments = Array.isArray(saved.comments) ? saved.comments : [];
  let whole = typeof saved.whole === "string" ? saved.whole : "";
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

  // The bar, the page and the panel.
  const commentBtn = h("button", { class: "btn", type: "button", "aria-pressed": "false", "data-janus": "comment", onclick: () => setCommenting(!commenting) }, T.comment);
  const countEl = h("span", { class: "count" });
  const pendingBtn = h("button", { class: "btn", type: "button", "data-janus": "pending", onclick: () => setPanel(panel.hidden) }, T.pending, countEl);
  const bar = h(
    "header",
    { class: "bar" },
    h("span", { class: "title" }, data.title),
    h("span", { class: "version" }, `v${data.version}`),
    data.newer ? h("span", { class: "newer" }, data.newer) : null,
    h("span", { class: "grow" }),
    commentBtn,
    pendingBtn,
  );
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
  document.body.append(bar, hint, h("div", { class: "main" }, frame, panel));

  const toFrame = (m) => frame.contentWindow && frame.contentWindow.postMessage(Object.assign({ janus: 1 }, m), "*");
  const keep = () => store.set(kept, comments.length || whole.trim() ? JSON.stringify({ comments, whole }) : null);
  const ready = () => comments.filter((n) => n.kind === "form" || (n.text || "").trim()).length + (whole.trim() ? 1 : 0);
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
      store.set(stateKey, m.value);
    } else if (m.type === "load") {
      toFrame({ type: "loaded", id: m.id, value: store.get(stateKey) || "null" });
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
  if (ready()) setPanel(true);
  // What the end-to-end tests read of the frame.
  window.__janusFrame = { state: () => ({ commenting, panel: !panel.hidden, comments: comments.map((n, i) => ({ n: i + 1, kind: n.kind, text: n.text || "", label: n.label || "", anchor: n.anchor || null, data: n.data ?? null })), whole, ready: ready(), status: status.textContent }) };
})();
