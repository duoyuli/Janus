//! Markdown as the HTML Telegram takes (`parse_mode: HTML`): bold, italic, struck out, code, links and
//! quotes are shown; the rest keeps its words, a heading bold, a list with its marks, a table a row a line.
//! Every tag opened is closed in order, and what is not one is written out (`escaped`), HTML in the text too.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

/// `text` with what HTML would read as its own written out.
pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `markdown` as Telegram's HTML.
pub fn html(markdown: &str) -> String {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut w = Writer::default();
    for e in Parser::new_ext(markdown, options) {
        w.take(e);
    }
    w.out.trim().to_string()
}

#[derive(Default)]
struct Writer {
    out: String,
    /// The number the next item of each list open begins with; none for one without numbers.
    lists: Vec<Option<u64>>,
    /// How many tags of each kind are open that Telegram takes no second of inside.
    bold: usize,
    quotes: usize,
    /// Whether each link open is one that is shown as such.
    links: Vec<bool>,
    /// The cells of the table row so far.
    cells: usize,
}

impl Writer {
    /// A new paragraph begins: an empty line before it, but for the first in an item or a quote.
    fn apart(&mut self) {
        if self.out.is_empty() || self.out.ends_with("<blockquote>") || self.out.ends_with(' ') {
            return;
        }
        let end = if self.lists.is_empty() { "\n\n" } else { "\n" };
        while !self.out.ends_with(end) {
            self.out.push('\n');
        }
    }

    fn line(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn bold(&mut self, on: bool) {
        if on {
            self.bold += 1;
        }
        if self.bold == 1 {
            self.out.push_str(if on { "<b>" } else { "</b>" });
        }
        if !on {
            self.bold = self.bold.saturating_sub(1);
        }
    }

    fn take(&mut self, e: Event) {
        match e {
            Event::Start(tag) => self.open(tag),
            Event::End(tag) => self.close(tag),
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => self.out.push_str(&escaped(&t)),
            Event::Code(t) => self.out.push_str(&format!("<code>{}</code>", escaped(&t))),
            Event::SoftBreak | Event::HardBreak => self.out.push('\n'),
            Event::Rule => {
                self.apart();
                self.out.push_str("———");
            }
            Event::TaskListMarker(done) => self.out.push_str(if done { "☑ " } else { "☐ " }),
            // Turned on by no option here.
            Event::FootnoteReference(_) | Event::InlineMath(_) | Event::DisplayMath(_) => {}
        }
    }

    fn open(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph | Tag::HtmlBlock | Tag::Table(_) => self.apart(),
            Tag::Heading { .. } => {
                self.apart();
                self.bold(true);
            }
            Tag::BlockQuote(_) => {
                self.apart();
                self.quotes += 1;
                if self.quotes == 1 {
                    self.out.push_str("<blockquote>");
                }
            }
            Tag::CodeBlock(kind) => {
                self.apart();
                let language = match &kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or_default(),
                    CodeBlockKind::Indented => "",
                };
                match language {
                    "" => self.out.push_str("<pre>"),
                    l => self.out.push_str(&format!("<pre><code class=\"language-{}\">", escaped(l))),
                }
                self.links.push(!language.is_empty());
            }
            Tag::List(from) => {
                // One right under its item begins on the next line; one of its own stands apart.
                if self.lists.is_empty() {
                    self.apart()
                } else {
                    self.line()
                }
                self.lists.push(from);
            }
            Tag::Item => {
                self.line();
                self.out.push_str(&"  ".repeat(self.lists.len().saturating_sub(1)));
                match self.lists.last_mut() {
                    Some(Some(n)) => {
                        self.out.push_str(&format!("{n}. "));
                        *n += 1;
                    }
                    _ => self.out.push_str("• "),
                }
            }
            Tag::TableHead | Tag::TableRow => {
                self.line();
                self.cells = 0;
            }
            Tag::TableCell => {
                if self.cells > 0 {
                    self.out.push_str(" | ");
                }
                self.cells += 1;
            }
            Tag::Emphasis => self.out.push_str("<i>"),
            Tag::Strong => self.bold(true),
            Tag::Strikethrough => self.out.push_str("<s>"),
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                // A path on this computer opens nowhere else; in another link it would be a second one.
                let shown =
                    ["http://", "https://"].iter().any(|s| dest_url.starts_with(s)) && !self.links.contains(&true);
                if shown {
                    self.out.push_str(&format!("<a href=\"{}\">", escaped(&dest_url)));
                }
                self.links.push(shown);
            }
            _ => {}
        }
    }

    fn close(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Heading(_) | TagEnd::Strong => self.bold(false),
            TagEnd::BlockQuote(_) => {
                if self.quotes == 1 {
                    self.out.truncate(self.out.trim_end().len());
                    self.out.push_str("</blockquote>");
                }
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::CodeBlock => {
                self.out.truncate(self.out.trim_end_matches('\n').len());
                self.out.push_str(if self.links.pop() == Some(true) { "</code></pre>" } else { "</pre>" });
            }
            TagEnd::List(_) => {
                self.lists.pop();
            }
            TagEnd::Emphasis => self.out.push_str("</i>"),
            TagEnd::Strikethrough => self.out.push_str("</s>"),
            TagEnd::Link | TagEnd::Image => {
                let close = if self.links.pop() == Some(true) { "</a>" } else { "" };
                self.out.push_str(close);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_becomes_what_telegram_shows() {
        for (md, want) in [
            ("普通一句。\n\n另一段。", "普通一句。\n\n另一段。"),
            ("**重**和*斜*、~~删~~、`a<b`", "<b>重</b>和<i>斜</i>、<s>删</s>、<code>a&lt;b</code>"),
            ("# 标题 **重**\n正文", "<b>标题 重</b>\n\n正文"),
            ("- 一\n- 二\n  - 里\n\n之后", "• 一\n• 二\n  • 里\n\n之后"),
            ("3. 三\n4. 四", "3. 三\n4. 四"),
            ("- [ ] 没做\n- [x] 做了", "• ☐ 没做\n• ☑ 做了"),
            (
                "```rust\nlet a = \"<\";\n```",
                "<pre><code class=\"language-rust\">let a = &quot;&lt;&quot;;</code></pre>",
            ),
            ("```\na\n```", "<pre>a</pre>"),
            ("> 引\n>> 里\n\n外", "<blockquote>引\n\n里</blockquote>\n\n外"),
            ("[看](https://a.test/?x=1&y=2)", "<a href=\"https://a.test/?x=1&amp;y=2\">看</a>"),
            ("[文件](/Users/me/a.md)和[脚本](javascript:alert)", "文件和脚本"),
            ("| 名 | 数 |\n|---|---|\n| 甲 | 1 |", "名 | 数\n甲 | 1"),
            ("<b onclick=x>粗</b>", "&lt;b onclick=x&gt;粗&lt;/b&gt;"),
            ("1 < 2 && 3 > 2", "1 &lt; 2 &amp;&amp; 3 &gt; 2"),
        ] {
            assert_eq!(html(md), want, "{md}");
        }
    }

    /// Whatever it is given, each tag is closed in the order it was opened.
    #[test]
    fn tags_always_nest() {
        for md in [
            "**重 *斜** 乱*",
            "> - **a\n> - b**",
            "[a **b](https://x.test) c**",
            "- ```\n  x",
            "# [a](https://x.test) `b",
            "~~a\n\nb~~",
            "**a `b** c`",
            "[![图](https://x.test/i.png)](https://x.test)",
            "|a|\n|-|\n|**b|",
        ] {
            let out = html(md);
            let mut open: Vec<&str> = vec![];
            for tag in out.split('<').skip(1).map(|t| t.split('>').next().unwrap()) {
                match tag.strip_prefix('/') {
                    Some(name) => assert_eq!(open.pop(), Some(name), "{md} → {out}"),
                    None => open.push(tag.split(' ').next().unwrap()),
                }
            }
            assert!(open.is_empty(), "{md} → {out}");
        }
    }
}
