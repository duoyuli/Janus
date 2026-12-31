// Put after Chart.js and Mermaid, ahead of what sets each up: the page's colors as they are now, and
// word of when they change. A color is read from the page's own tokens (`page.css`, or the same names in
// the page's style), and is Janus's default for a light or a dark page where it has none.
(() => {
  if (globalThis.pageTheme) return;
  const media = matchMedia("(prefers-color-scheme: dark)");
  const root = document.documentElement;
  const dark = () => {
    const set = root.dataset.theme;
    return set === "dark" || (set !== "light" && media.matches);
  };
  const DEFAULTS = {
    light: {
      surface: "#ffffff", text: "#1a1d23", muted: "#5d6470", line: "#e3e6ea", "line-strong": "#c4cad3",
      accent: "#2458c5", "accent-soft": "#eaf0fc", "accent-line": "#b3c6ef", plane: "#f5f6f8",
      series: ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17", "#6a4ce2", "#ec4647"],
    },
    dark: {
      surface: "#1a1d21", text: "#e8eaed", muted: "#a3aab5", line: "#2d3138", "line-strong": "#4b515c",
      accent: "#8ab0ff", "accent-soft": "#1d2a45", "accent-line": "#3a5689", plane: "#121417",
      series: ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263"],
    },
  };
  const colors = () => {
    const isDark = dark();
    const base = DEFAULTS[isDark ? "dark" : "light"];
    const style = getComputedStyle(root);
    const own = (name, or) => {
      const value = style.getPropertyValue(`--${name}`).trim();
      return /^(#|rgb|hsl)/.test(value) ? value : or;
    };
    const out = { dark: isDark, font: getComputedStyle(document.body || root).fontFamily };
    for (const [name, value] of Object.entries(base)) {
      out[name] = Array.isArray(value) ? value.map((c, i) => own(`series-${i + 1}`, c)) : own(name, value);
    }
    return out;
  };
  const told = [];
  let waiting = 0;
  const changed = () => {
    cancelAnimationFrame(waiting);
    waiting = requestAnimationFrame(() => told.forEach((f) => f(colors())));
  };
  media.addEventListener("change", changed);
  new MutationObserver(changed).observe(root, { attributes: true, attributeFilter: ["data-theme", "data-accent"] });
  globalThis.pageTheme = Object.freeze({ colors, onChange: (f) => told.push(f) });
})();
