// Each `<script type="text/babel">` (or `text/jsx`, `text/tsx`) of the page is compiled and run once the
// page is read, in order. What it imports are the libraries the page loaded, by their usual names; a
// component it exports as default is put in `#root` when the script has not drawn there itself. What cannot
// be drawn says so, and why, where it would have been.
(() => {
  const icon = (name) => {
    const { React, lucide } = globalThis;
    const parts = lucide?.icons?.[name.replace(/Icon$/, "")];
    if (!parts) throw new Error(`lucide-react: no icon ${name}, or lucide.js is not loaded`);
    const camel = (attrs) => Object.fromEntries(Object.entries(attrs).map(([k, v]) => [k.replace(/-(\w)/g, (_, c) => c.toUpperCase()), v]));
    return ({ size = 20, color = "currentColor", strokeWidth = 2, ...rest }) =>
      React.createElement(
        "svg",
        { xmlns: "http://www.w3.org/2000/svg", width: size, height: size, viewBox: "0 0 24 24", fill: "none", stroke: color,
          strokeWidth, strokeLinecap: "round", strokeLinejoin: "round", "aria-hidden": rest["aria-label"] ? undefined : true, ...rest },
        ...parts.map(([tag, attrs], i) => React.createElement(tag, { key: i, ...camel(attrs) })),
      );
  };
  const made = {};
  const icons = new Proxy({}, { get: (_, name) => (typeof name === "string" && /^[A-Z]/.test(name) ? (made[name] ??= icon(name)) : undefined) });
  const loaded = {
    react: ["React", "react.js"], "react-dom": ["ReactDOM", "react-dom.js"], "react-dom/client": ["ReactDOM", "react-dom.js"],
    "chart.js": ["Chart", "chart.js"], "chart.js/auto": ["Chart", "chart.js"], mermaid: ["mermaid", "mermaid.js"],
    marked: ["marked", "marked.js"], katex: ["katex", "katex.js"], "highlight.js": ["hljs", "highlight.js"],
  };
  // Chart.js in one file has everything on `Chart`, all of it registered; as a package each is an export of its own.
  let charts;
  const chart = () => {
    const { Chart } = globalThis;
    const { controllers, elements, plugins, scales } = Chart;
    return (charts ??= Object.assign(Object.create(Chart), { __esModule: true, default: Chart, Chart, registerables: [controllers, elements, plugins, scales].filter(Boolean) }));
  };
  const require = (name) => {
    if (name === "lucide-react") return icons;
    const [global, file] = loaded[name] || [];
    if (!global) throw new Error(`import "${name}": a page has only the libraries it loads from _lib/`);
    if (!globalThis[global]) throw new Error(`import "${name}": load _lib/${file} before this script`);
    return global === "Chart" ? chart() : globalThis[global];
  };
  // Nothing is in it, and React is not about to draw there.
  const free = (root) => root && !root.hasChildNodes() && !Object.keys(root).some((k) => k.startsWith("__reactContainer"));
  const why = (e) => (document.documentElement.lang.startsWith("zh") ? "这一块没显示出来：" : "This part could not be shown: ") + (e?.message ?? e);
  // React takes away all it drew when a component fails, and leaves nothing: what a root draws is caught here.
  // The window's `error` would not say why, for a script of another origin, which every one is to a page in its frame.
  const caught = () => {
    const { React, ReactDOM } = globalThis;
    if (!React || !ReactDOM) return;
    class Part extends React.Component {
      state = {};
      static getDerivedStateFromError = (e) => ({ why: why(e) });
      render() {
        return this.state.why ? React.createElement("p", { className: "note bad", role: "alert" }, this.state.why) : this.props.children;
      }
    }
    const { createRoot } = ReactDOM;
    ReactDOM.createRoot = (...args) => {
      const root = createRoot(...args);
      const { render } = root;
      root.render = (node) => render.call(root, React.createElement(Part, null, node));
      return root;
    };
  };
  const run = async (el) => {
    const code = el.src ? await (await fetch(el.src)).text() : el.textContent;
    const compiled = globalThis.Sucrase.transform(code, { transforms: ["typescript", "jsx", "imports"], production: true }).code;
    const exports = {};
    new Function("require", "exports", "module", "React", compiled)(require, exports, { exports }, globalThis.React);
    const root = document.getElementById("root");
    if (typeof exports.default === "function" && free(root)) {
      globalThis.ReactDOM.createRoot(root).render(globalThis.React.createElement(exports.default));
    }
  };
  addEventListener("DOMContentLoaded", async () => {
    caught();
    for (const el of document.querySelectorAll('script[type="text/babel"], script[type="text/jsx"], script[type="text/tsx"]')) {
      try {
        await run(el);
      } catch (e) {
        console.error(e);
        const said = Object.assign(document.createElement("p"), { className: "note bad", role: "alert", textContent: why(e) });
        const root = document.getElementById("root");
        if (free(root)) root.append(said);
        else if (document.body.contains(el)) el.after(said);
        else document.body.append(said);
      }
    }
  });
})();
