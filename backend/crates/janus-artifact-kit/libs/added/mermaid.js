// Mermaid in the page's own colors: each `<pre class="mermaid">` is drawn once the page is read and its
// fonts are in, and again when the page turns light or dark. A diagram wider
// than its box shrinks as far as its text stays readable; past that a flowchart drawn sideways turns
// downwards, and any other scrolls. One that cannot be read says so in its place.
(() => {
  const { mermaid, pageTheme } = globalThis;
  const set = mermaid.initialize.bind(mermaid);
  const SMALLEST = 0.72; // of its own size, with its text still readable
  let asked = {};
  const variables = (c) => ({
    darkMode: c.dark, background: c.surface, fontFamily: c.font, fontSize: "14px",
    primaryColor: c["accent-soft"], primaryTextColor: c.text, primaryBorderColor: c["accent-line"],
    secondaryColor: c.plane, secondaryTextColor: c.text, secondaryBorderColor: c["line-strong"],
    tertiaryColor: c.plane, tertiaryTextColor: c.text, tertiaryBorderColor: c.line,
    lineColor: c.muted, textColor: c.text, mainBkg: c["accent-soft"], nodeBorder: c["accent-line"],
    clusterBkg: c.plane, clusterBorder: c["line-strong"], titleColor: c.text, edgeLabelBackground: c.surface,
    actorBkg: c["accent-soft"], actorBorder: c["accent-line"], actorTextColor: c.text, actorLineColor: c["line-strong"],
    signalColor: c.muted, signalTextColor: c.text, labelBoxBkgColor: c.plane, labelBoxBorderColor: c["line-strong"],
    labelTextColor: c.text, loopTextColor: c.text, noteBkgColor: c.plane, noteTextColor: c.text, noteBorderColor: c["line-strong"],
    activationBkgColor: c.plane, activationBorderColor: c["line-strong"],
    sectionBkgColor: c.plane, altSectionBkgColor: c.surface, sectionBkgColor2: c.plane, gridColor: c.line, todayLineColor: c.accent,
    taskBkgColor: c["accent-soft"], taskBorderColor: c["accent-line"], taskTextColor: c.text, taskTextDarkColor: c.text,
    taskTextOutsideColor: c.text, taskTextLightColor: c.text, activeTaskBkgColor: c["accent-line"], activeTaskBorderColor: c.accent,
    doneTaskBkgColor: c.line, doneTaskBorderColor: c["line-strong"],
    ...Object.fromEntries(c.series.map((s, i) => [`pie${i + 1}`, s])), pieStrokeColor: c.surface, pieOuterStrokeWidth: "0px",
    pieTitleTextColor: c.text, pieSectionTextColor: "#ffffff", pieLegendTextColor: c.text, pieOpacity: "1",
  });
  const initialize = (wide = 720) => {
    const theme = asked.theme && asked.theme !== "default" ? {} : { theme: "base", themeVariables: { ...variables(pageTheme.colors()), ...asked.themeVariables } };
    set({ ...asked, startOnLoad: false, flowchart: { curve: "basis", padding: 14, ...asked.flowchart },
      gantt: { useWidth: Math.max(wide, 560), barHeight: 26, barGap: 6, fontSize: 13, sectionFontSize: 13, topPadding: 40, ...asked.gantt }, ...theme });
  };
  // What a page asks for itself comes on top; when to draw stays here.
  mermaid.initialize = (config) => {
    asked = config || {};
    initialize();
  };
  let count = 0;
  let last = Promise.resolve();
  // What is written in it, with the line breaks in its labels, which the page reads as elements.
  const written = (el) => {
    const copy = el.cloneNode(true);
    for (const br of copy.querySelectorAll("br")) br.replaceWith("<br/>");
    return copy.textContent;
  };
  const draw = async (el) => {
    el.dataset.source ??= written(el);
    el.dataset.processed = "true";
    try {
      const room = el.clientWidth - 42;
      initialize(room);
      const put = async (text) => {
        const { svg, bindFunctions } = await mermaid.render(`diagram-${++count}`, text);
        el.innerHTML = svg;
        const drawn = el.querySelector("svg");
        return { drawn, bindFunctions, wide: drawn.viewBox.baseVal?.width };
      };
      const source = el.dataset.source;
      const downwards = source.replace(/^(\s*(?:flowchart|graph)\s+)(?:LR|RL)\b/m, "$1TD");
      let made = await put(el.clientWidth < 600 ? downwards : source);
      if (made.wide * SMALLEST > room && downwards !== source) made = await put(downwards);
      const { drawn, bindFunctions, wide } = made;
      if (wide) Object.assign(drawn.style, { width: `${wide}px`, maxWidth: `max(100%, ${Math.round(wide * SMALLEST)}px)`, height: "auto" });
      bindFunctions?.(el);
    } catch (e) {
      document.getElementById(`ddiagram-${count}`)?.remove();
      el.textContent = `${el.dataset.source.trim()}\n\n${e.message}`;
      console.error(`Mermaid: ${e.message}`);
    }
  };
  const drawAll = () => {
    last = last.then(async () => {
      for (const el of document.querySelectorAll(".mermaid")) await draw(el);
    });
    return last;
  };
  mermaid.run = drawAll;
  initialize();
  const start = () => (document.fonts?.ready ?? Promise.resolve()).then(drawAll);
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", start);
  else start();
  pageTheme.onChange(drawAll);
})();
