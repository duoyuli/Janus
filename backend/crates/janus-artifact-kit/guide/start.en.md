# Writing an artifact

Decide first what the person can do once they have read the page: know a conclusion, pick an option, or fill something in. Then start from the nearest template: it is quicker than an empty page, and phones and dark mode are already taken care of.

## Start from a template

Give `read_artifact` a template's name as guide and you get a whole page of HTML that could be published as it is. Keep its structure, put in the real content, drop the parts you have no use for, and last delete the "Sample content" comment.

- `report`: a report, a document, a summary. The conclusion first, with key numbers, a chart, a table, a flowchart and a table of contents.
- `slides`: one screen a slide, for presenting. The arrow keys move through it.
- `dashboard`: a set of figures and charts, to see how things stand at a glance.
- `comparison`: a table of options with a recommendation, and a choice for the person to hand back.
- `diagram`: a flowchart, a sequence and an architecture diagram with notes beside them.
- `form`: something for the person to fill in, kept when they close it halfway.

## The libraries that come with it

Write `<script src="_lib/chart.js"></script>` or `<link rel="stylesheet" href="_lib/page.css">`; they load without a network. A page in a subfolder writes `../_lib/`. Load only what you use. Give an example's name as guide for a page that shows how:

| File | What it is for | Example |
| --- | --- | --- |
| `page.css` | The page's type, colors and parts, light and dark, wide and narrow. Every page uses it | every template |
| `page.js` | Fills the contents, sorts a table by its headings, moves through slides | `report`, `dashboard`, `slides` |
| `chart.js` | Line, bar, pie and other charts, in the page's own colors and type | `chart` |
| `mermaid.js` | Flowcharts, sequences, states, Gantt charts and data models, written as text | `mermaid` |
| `marked.js` | Shows Markdown as a page; the easy way for long text | `marked` |
| `katex.js`, `katex.css` | Mathematical formulas; load both | `katex` |
| `highlight.js` | Colors code and diffs | `highlight` |
| `lucide.js` | Icons: `<i data-lucide="check"></i>` | `lucide` |
| `react.js`, `react-dom.js`, `jsx.js` | A page with much to interact with. JSX and TypeScript as they are, nothing to compile | `react` |
| `tailwind.js` | For a page designed from nothing; not needed with `page.css` | `tailwind` |

A library that is not here can load from a CDN, but its part of the page is empty without a network. When `chart.js` or SVG can draw it, do not add another library for it.

## Layout

`page.css` has these. Use them first, and your own `<style>` for what they do not cover:

- The page: `.page` is one column of text, `.page.wide` is for charts and wide tables; `.with-toc` with `<nav class="toc"></nav>` puts the contents beside it.
- The opening: `h1` says the conclusion itself, `.lead` gives the reasons and the recommendation in two or three sentences, `.about` has the dates and the source.
- Key numbers: `.facts`, three to five, each with what it is compared to; `.up` for better, `.down` for worse.
- Charts: in a `<figure>`, whose `<figcaption>` says what the chart shows, not "Revenue trend"; the canvas goes in a `.chart`.
- Tables: `.num` for a column of numbers, a wide table in a `.scroll`, `.sort` to sort by its headings, `.hold` to keep the first column in sight, `.picked` for the recommended column.
- And: `.note` (with `.good`, `.warn` or `.bad`), `.tag`, `.steps`, `.grid`, `.panel`, `.choice`.

Take colors from the variables: `var(--accent)`, `var(--text)`, `var(--muted)`, `var(--line)`, `var(--surface)`. A color written out is unreadable in the other mode. For another main color write `<html data-accent="teal">`: teal, violet, ochre or ink; blue when left out.

What to write:

- Only what supports the conclusion. Each section answers one question, and its heading is the answer.
- Numbers with their unit, period and source, the same in the chart, the table and the text; say so when one is not verified.
- Four or five colors in a chart at most, and words or values besides color to tell things apart.
- No decoration: no gradient backgrounds, no page full of cards, no emoji for icons, and no button that does nothing.
- It has to read at 400 pixels wide: no fixed widths, and `.grid` for what sits side by side.

## Hearing back from the person

A page is for showing. The one thing it can do is hand what the person says back to you; it cannot call a model or a tool, or read files:

- Comments: they can write one anywhere on the page, with nothing for you to do. Give the main sections and charts an `id`, so you find the spot when a comment comes.
- Forms: `<form data-janus="form name">`. Give each field a `name` in plain words: it is the key in what you receive.
- A result that is not a form: `janus.submit(data, "name")`, for example an order they set.
- What they have done so far: `janus.save(value)` and `await janus.load()`. The page has no localStorage or cookies.

Forms and what `janus.submit` hands in are kept with the comments. The person sends each one right away or several together, and they come to you as one message. Each comment and form has a number: when done, answer each by its number with `replies` of `publish_artifact`, `resolved` on what you did, and they see it under that one on the page. With nothing to change in the page, give `replies` alone.

## After publishing

The answer to a publish lists what the checks found: a file that is not there, a tag that is not closed, a template's sample content left in. Put it right and publish again with artifact and base_version, with edits when only a few passages change.
