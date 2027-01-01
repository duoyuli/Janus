//! The page both apps draw a reply's Mermaid diagrams with, in a web view nobody sees: the library pages use too, and
//! `draw(source, theme)`, which puts one diagram at its top left and says how large it is. It is whole in itself and
//! reaches nothing, as what it draws is an agent's words.

/// The page, with the library in it.
// @project-doc docs/operations/20261206-security_network.md#diagrams
pub fn page() -> String {
    let library = crate::libs::find("mermaid.js").map(|l| String::from_utf8_lossy(&l.bytes()).into_owned());
    include_str!("../page/diagram.html").replacen("{{library}}", &library.unwrap_or_default(), 1)
}

#[cfg(test)]
mod tests {
    /// Nothing in it asks for anything, and nothing it holds ends its own script early.
    #[test]
    fn the_page_is_whole_and_reaches_nothing() {
        let page = super::page();
        assert!(page.contains("globalThis.pageTheme") && page.contains("async function draw(source, theme)"));
        assert!(page.contains("content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'\""));
        assert_eq!(page.matches("</script>").count(), 2);
        assert!(!page.contains("{{library}}") && !page.contains("<script src") && !page.contains("<link"));
    }
}
