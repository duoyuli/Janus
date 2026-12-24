// What Janus puts into each HTML file of a published page it serves (`api/artifacts.rs`, `page`),
// ahead of the page's own scripts; the stored file is unchanged. It runs in the page's sandbox, with
// no more than the page has, and talks only to the frame around it (`shell.js`), by postMessage:
//
// - `window.janus`: `submit(data, name)` hands a result in, `save(value)` and `await load()` keep
//   the page's state, as the sandbox has no localStorage. Outside the frame they do nothing.
// - A `<form data-janus="name">` is handed in when submitted, without leaving the page.
// - In comment mode it outlines what is under the pointer and reports the element clicked or the
//   words selected; it draws the numbers of the comments where they are.
//
// A page with a strict policy of its own (a `<meta>` CSP) may keep this from running: the person can
// then only comment on the whole page, which the frame does without it.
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

  // What is drawn over the page, out of reach of its styles.
  const host = document.createElement("janus-overlay");
  const shadow = host.attachShadow({ mode: "closed" });
  const style = document.createElement("style");
  style.textContent = `
    :host { all: initial; }
    .box { position: fixed; pointer-events: none; z-index: 2147483646; border: 2px solid #2f6fed;
      background: rgba(47, 111, 237, 0.08); border-radius: 3px; display: none; }
    .flash { border-color: #e8833a; background: rgba(232, 131, 58, 0.12); }
    .pin { position: fixed; z-index: 2147483647; min-width: 22px; height: 22px; padding: 0 6px; box-sizing: border-box;
      border-radius: 11px 11px 11px 3px; background: #2f6fed; color: #fff; font: 600 12px/22px -apple-system, system-ui, sans-serif;
      text-align: center; cursor: pointer; box-shadow: 0 1px 4px rgba(0, 0, 0, 0.3); }
  `;
  const box = document.createElement("div");
  box.className = "box";
  const pinsLayer = document.createElement("div");
  shadow.append(style, box, pinsLayer);
  const attach = () => document.documentElement.appendChild(host);
  if (document.body) attach();
  else document.addEventListener("DOMContentLoaded", attach);

  const outline = (el, flash) => {
    if (!el) {
      box.style.display = "none";
      return;
    }
    const r = el.getBoundingClientRect();
    Object.assign(box.style, { display: "block", left: `${r.left - 2}px`, top: `${r.top - 2}px`, width: `${r.width + 4}px`, height: `${r.height + 4}px` });
    box.classList.toggle("flash", !!flash);
  };

  const selectorOf = (el) => {
    const parts = [];
    for (let e = el; e && e.nodeType === 1 && e !== document.documentElement; e = e.parentElement) {
      if (e.id) {
        parts.unshift(`#${CSS.escape(e.id)}`);
        break;
      }
      let part = e.localName;
      const same = e.parentElement ? [...e.parentElement.children].filter((c) => c.localName === e.localName) : [];
      if (same.length > 1) part += `:nth-of-type(${same.indexOf(e) + 1})`;
      parts.unshift(part);
    }
    return parts.join(" > ");
  };
  const opening = (el) => {
    const html = el.outerHTML;
    return html.length > 400 ? `${html.slice(0, 400)}…` : html;
  };
  const elementOf = (node) => (node && node.nodeType === 1 ? node : node && node.parentElement);
  const pick = (el, quote) => {
    if (!el || el === host) return;
    // What the frame shows of the spot: the element's words, else its tag.
    const words = (el.innerText || el.textContent || "").replace(/\s+/g, " ").trim();
    const label = words ? (words.length > 40 ? `${words.slice(0, 40)}…` : words) : `<${el.localName}>`;
    send({ type: "pick", anchor: { selector: selectorOf(el), quote: (quote || "").slice(0, 1000), html: opening(el), label } });
  };

  let commenting = false;
  let picked = false;
  const over = (e) => {
    const el = e.target;
    outline(el === host || el === document.documentElement || el === document.body ? null : el);
  };
  const up = () => {
    const sel = document.getSelection();
    const quote = sel && !sel.isCollapsed ? sel.toString().trim() : "";
    if (!quote) return;
    pick(elementOf(sel.getRangeAt(0).commonAncestorContainer), quote);
    sel.removeAllRanges();
    picked = true;
  };
  const click = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (picked) {
      picked = false;
      return;
    }
    if (e.target !== host) pick(e.target, "");
  };
  const key = (e) => {
    if (e.key === "Escape") send({ type: "mode", on: false });
  };
  const mode = (on) => {
    if (on === commenting) return;
    commenting = on;
    picked = false;
    const act = on ? "addEventListener" : "removeEventListener";
    document[act]("mouseover", over, true);
    document[act]("mouseup", up, true);
    document[act]("click", click, true);
    document[act]("keydown", key, true);
    document.documentElement.style.cursor = on ? "crosshair" : "";
    if (!on) outline(null);
  };

  let pins = [];
  let drawing = 0;
  const draw = () => {
    drawing = 0;
    pinsLayer.replaceChildren();
    for (const p of pins) {
      let el = null;
      try {
        el = p.selector ? document.querySelector(p.selector) : null;
      } catch {}
      if (!el) continue;
      // At the end of what the element shows, not of the box around it: a heading's box is as
      // wide as the page.
      const box = el.getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(el);
      const content = range.getBoundingClientRect();
      const r = content.width && content.height ? content : box;
      if (r.bottom < 0 || r.top > innerHeight) continue;
      const pin = document.createElement("div");
      pin.className = "pin";
      pin.textContent = String(p.n);
      pin.style.left = `${Math.min(Math.max(r.right + 4, 2), innerWidth - 26)}px`;
      pin.style.top = `${Math.max(r.top - 8, 2)}px`;
      pin.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        send({ type: "open", n: p.n });
      });
      pinsLayer.append(pin);
    }
  };
  const redraw = () => {
    if (!drawing) drawing = requestAnimationFrame(draw);
  };
  addEventListener("scroll", redraw, true);
  addEventListener("resize", redraw);

  addEventListener("message", (e) => {
    const m = e.data;
    if (e.source !== window.parent || !m || m.janus !== 1) return;
    if (m.type === "mode") mode(!!m.on);
    else if (m.type === "pins") {
      pins = Array.isArray(m.pins) ? m.pins : [];
      redraw();
    } else if (m.type === "focus") {
      let el = null;
      try {
        el = document.querySelector(m.selector);
      } catch {}
      if (!el) return;
      el.scrollIntoView({ block: "center", behavior: "smooth" });
      setTimeout(() => {
        outline(el, true);
        setTimeout(() => commenting || outline(null), 1200);
      }, 300);
    } else if (m.type === "loaded" && waiting.has(m.id)) {
      const resolve = waiting.get(m.id);
      waiting.delete(m.id);
      let value = null;
      try {
        value = JSON.parse(m.value);
      } catch {}
      resolve(value);
    } else if (m.type === "sent") dispatchEvent(new CustomEvent("janus:sent"));
  });
  addEventListener("load", redraw);
  send({ type: "ready" });
})();
