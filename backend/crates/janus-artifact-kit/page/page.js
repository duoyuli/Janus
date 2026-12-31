// What a page made with `page.css` does by itself: `<nav class="toc">` is filled from the headings and
// follows the reading, a table of class `sort` is sorted by the heading clicked, and the arrow keys move
// through `<main class="deck">`. A page without one of these is left as it is.
addEventListener("DOMContentLoaded", () => {
  const toc = document.querySelector(".toc");
  const heads = [...document.querySelectorAll("main h2, article h2")];
  if (toc && heads.length) {
    const list = document.createElement("ol");
    const links = heads.map((h, i) => {
      h.id ||= `part-${i + 1}`;
      const a = document.createElement("a");
      a.href = `#${h.id}`;
      a.textContent = h.textContent;
      const item = document.createElement("li");
      item.append(a);
      list.append(item);
      return a;
    });
    const fold = document.createElement("details");
    const summary = document.createElement("summary");
    summary.textContent = toc.getAttribute("aria-label") || (document.documentElement.lang.startsWith("zh") ? "目录" : "Contents");
    fold.append(summary, list);
    toc.replaceChildren(fold);
    // Beside the text the list is always open.
    const beside = matchMedia("(min-width: 1100px)");
    const place = () => (fold.open = beside.matches);
    beside.addEventListener("change", place);
    place();
    const follow = () => {
      const end = innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
      const at = end ? heads.length - 1 : heads.findLastIndex((h) => h.getBoundingClientRect().top < innerHeight * 0.3);
      links.forEach((a, i) => (i === Math.max(at, 0) ? a.setAttribute("aria-current", "true") : a.removeAttribute("aria-current")));
    };
    addEventListener("scroll", follow, { passive: true });
    follow();
  }

  // A cell that is a number and no more, with its sign, its currency and its unit: `-¥1,234.5`, `12%`, `730 万元`. A
  // date, a time or a version is none.
  const NUMBER = /^([+−–-]?)[¥￥$€£]?([+−–-]?)(\d*(?:[,，]\d{2,4}|\s\d{3})*(?:\.\d+)?(?:e[+-]?\d+)?)[^\d\s]{0,12}$/i;
  const number = (text) => {
    const [, before, after, digits] = NUMBER.exec(text.trim().replace(/([¥￥$€£+−–-])\s+|\s+(?=[^\d\s]*$)/g, "$1")) ?? [];
    const n = parseFloat(digits?.replace(/[,，\s]/g, ""));
    if (Number.isNaN(n)) return null;
    return /[−–-]/.test(before + after) ? -n : n;
  };
  // Numbers by their size, after what is none; the rest as text, with the numbers in it by their size (`3月5日`).
  const compare = (x, y) => {
    const [m, n] = [number(x), number(y)];
    if (m !== null && n !== null) return m - n;
    if (m !== null || n !== null) return m === null ? -1 : 1;
    return x.localeCompare(y, document.documentElement.lang || undefined, { numeric: true });
  };
  for (const table of document.querySelectorAll("table.sort")) {
    const heads = [...table.querySelectorAll("thead th")];
    const sort = (th, i) => {
      const down = th.getAttribute("aria-sort") !== "descending";
      heads.forEach((h) => h.removeAttribute("aria-sort"));
      th.setAttribute("aria-sort", down ? "descending" : "ascending");
      const body = table.tBodies[0];
      const key = (row) => row.cells[i]?.dataset.value ?? row.cells[i]?.textContent.trim() ?? "";
      const rows = [...body.rows].sort((a, b) => {
        const order = compare(key(a), key(b));
        return down ? -order : order;
      });
      body.append(...rows);
    };
    heads.forEach((th, i) => {
      th.tabIndex = 0;
      th.addEventListener("click", () => sort(th, i));
      th.addEventListener("keydown", (e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), sort(th, i)));
    });
  }

  const slides = [...document.querySelectorAll(".deck > section")];
  if (slides.length) {
    addEventListener("keydown", (e) => {
      if (e.target.closest?.("input, textarea, select, button, [contenteditable]") || e.metaKey || e.ctrlKey || e.altKey) return;
      const step = { ArrowRight: 1, ArrowDown: 1, PageDown: 1, " ": e.shiftKey ? -1 : 1, ArrowLeft: -1, ArrowUp: -1, PageUp: -1 }[e.key];
      const at = slides.findLastIndex((s) => s.getBoundingClientRect().top < innerHeight / 2);
      const to = e.key === "Home" ? 0 : e.key === "End" ? slides.length - 1 : step && Math.min(Math.max(at + step, 0), slides.length - 1);
      if (to === undefined) return;
      e.preventDefault();
      slides[to].scrollIntoView();
    });
  }
});
