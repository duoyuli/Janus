// The formulas written in the page's text between \( \), \[ \] and $$ $$ are set once the page is read. A
// single $ is money as often as math, and stays as it is. One that cannot be read stays, in red.
addEventListener("DOMContentLoaded", () =>
  globalThis.renderMathInElement(document.body, {
    delimiters: [
      { left: "$$", right: "$$", display: true },
      { left: "\\[", right: "\\]", display: true },
      { left: "\\(", right: "\\)", display: false },
    ],
    throwOnError: false,
  }),
);
