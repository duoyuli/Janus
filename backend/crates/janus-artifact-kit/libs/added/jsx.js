// Each `<script type="text/babel">` (or `text/jsx`, `text/tsx`) of the page is compiled and run once the
// page is read, in order. What it imports are the libraries the page loaded, by their usual names; a
// component it exports as default is put in `#root` when the script has not drawn there itself.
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
  const require = (name) => {
    if (name === "lucide-react") return icons;
    const [global, file] = loaded[name] || [];
    if (!global) throw new Error(`import "${name}": a page has only the libraries it loads from _lib/`);
    if (!globalThis[global]) throw new Error(`import "${name}": load _lib/${file} before this script`);
    return globalThis[global];
  };
  const run = async (el) => {
    const code = el.src ? await (await fetch(el.src)).text() : el.textContent;
    const compiled = globalThis.Sucrase.transform(code, { transforms: ["typescript", "jsx", "imports"], production: true }).code;
    const exports = {};
    new Function("require", "exports", "module", "React", compiled)(require, exports, { exports }, globalThis.React);
    const root = document.getElementById("root");
    if (typeof exports.default === "function" && root && !root.hasChildNodes() && !Object.keys(root).some((k) => k.startsWith("__reactContainer"))) {
      globalThis.ReactDOM.createRoot(root).render(globalThis.React.createElement(exports.default));
    }
  };
  addEventListener("DOMContentLoaded", async () => {
    for (const el of document.querySelectorAll('script[type="text/babel"], script[type="text/jsx"], script[type="text/tsx"]')) {
      try {
        await run(el);
      } catch (e) {
        console.error(e);
      }
    }
  });
})();
