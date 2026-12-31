// Every `<pre><code class="language-…">` of the page is colored once the page is read; one added later
// needs `hljs.highlightElement(el)`.
addEventListener("DOMContentLoaded", () => globalThis.hljs.highlightAll());
