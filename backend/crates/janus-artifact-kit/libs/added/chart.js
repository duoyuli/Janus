// Charts in the page's own colors and type: `new Chart(canvas, config)` as Chart.js has it, with
// quiet axes, the page's series colors for each dataset that names none, and all of it drawn again
// when the page turns light or dark. In a box of class `chart` it fills the box's height.
(() => {
  const { Chart, pageTheme } = globalThis;
  const ours = new WeakMap(); // dataset → which of its colors are set here
  const wash = (color, part) => {
    const hex = /^#([\da-f]{6})$/i.exec(color);
    return hex ? `#${hex[1]}${Math.round(part * 255).toString(16).padStart(2, "0")}` : color;
  };
  let now;
  const defaults = (c) => {
    now = c;
    const d = Chart.defaults;
    d.color = c.muted;
    d.borderColor = c.line;
    d.font.family = c.font;
    d.font.size = 12;
    Object.assign(d.elements.bar, { borderRadius: 4, borderSkipped: "start" });
    Object.assign(d.elements.line, { borderWidth: 2, borderJoinStyle: "round", borderCapStyle: "round" });
    Object.assign(d.elements.point, { radius: 0, hoverRadius: 5, hitRadius: 12, hoverBorderWidth: 2, hoverBorderColor: c.surface });
    Object.assign(d.elements.arc, { borderWidth: 2, borderColor: c.surface });
    d.datasets.bar.maxBarThickness = 28;
    Object.assign(d.datasets.scatter.elements ??= {}, { point: { radius: 4 } });
    Object.assign(d.scale.border, { display: false });
    // A chart keeps a copy of what its axes have by default, so their colors are asked for as they are drawn.
    const [line, muted] = [() => now.line, () => now.muted];
    Object.assign(d.scale.ticks, { padding: 8, color: muted });
    Object.assign(d.scale.title, { color: muted });
    Object.assign(d.scale.grid, { color: line, drawTicks: false });
    Object.assign(d.scales.radialLinear.angleLines, { color: line });
    Object.assign(d.scales.radialLinear.pointLabels, { color: muted });
    Object.assign(d.scales.radialLinear.ticks, { backdropColor: () => now.surface });
    Object.assign(d.scales.category.grid ??= {}, { display: false });
    Object.assign(d.plugins.legend, { align: "start" });
    Object.assign(d.plugins.legend.labels, { usePointStyle: true, pointStyle: "rectRounded", boxWidth: 8, boxHeight: 8, padding: 16, color: c.muted });
    Object.assign(d.plugins.title, { align: "start", color: c.text });
    Object.assign(d.plugins.tooltip, {
      backgroundColor: c.surface, titleColor: c.text, bodyColor: c.text, footerColor: c.muted, borderColor: c["line-strong"],
      borderWidth: 1, cornerRadius: 8, padding: 10, boxPadding: 4, usePointStyle: true,
    });
    d.interaction.mode = "index";
    d.interaction.intersect = false;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) d.animation = false;
  };
  if (Chart.defaults.plugins.colors) Chart.defaults.plugins.colors.enabled = false;
  const paint = (chart) => {
    const round = ["pie", "doughnut", "polarArea"];
    chart.data.datasets.forEach((set, i) => {
      const type = set.type || chart.config.type;
      if (!ours.has(set)) ours.set(set, { fill: set.backgroundColor === undefined, stroke: set.borderColor === undefined });
      const mine = ours.get(set);
      const color = now.series[i % now.series.length];
      const line = ["line", "radar", "scatter", "bubble"].includes(type);
      if (mine.fill) {
        const each = () => (chart.data.labels || set.data).map((_, at) => now.series[at % now.series.length]);
        set.backgroundColor = round.includes(type) ? each() : line && type !== "scatter" ? wash(color, 0.12) : color;
      }
      if (mine.stroke) set.borderColor = round.includes(type) ? now.surface : color;
      if (line && set.pointBackgroundColor === undefined && mine.stroke) mine.point = true;
      if (mine.point) set.pointBackgroundColor = color;
    });
  };
  Chart.register({
    id: "page",
    beforeInit(chart) {
      if (chart.canvas.parentElement?.classList.contains("chart")) chart.config.options.maintainAspectRatio = false;
      // A slide is read from further away.
      if (chart.canvas.closest(".deck") && innerWidth >= 900) chart.config.options.font ??= { size: 16 };
    },
    beforeUpdate: paint,
  });
  defaults(pageTheme.colors());
  // The page's own style may come after this script.
  addEventListener("DOMContentLoaded", () => redraw(pageTheme.colors()));
  const redraw = (c) => {
    defaults(c);
    for (const chart of Object.values(Chart.instances)) chart.update("none");
  };
  pageTheme.onChange(redraw);
})();
