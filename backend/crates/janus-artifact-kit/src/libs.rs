//! The libraries and fonts a page loads from the folder `_lib/` beside it. `libs/build.mjs` makes them; which
//! ones there are, and why, is in the guide. A page keeps the address it was written with, so a name
//! here stays for good: a version that would break pages goes beside it under a new name.

use std::borrow::Cow;
use std::io::Read;

/// The folder a page finds them in, beside its `index.html`. A file of the page's own there comes first.
// @project-doc docs/domains/20261209-artifacts.md#page_kit
pub const DIR: &str = "_lib";

/// One of the files in `_lib/`.
pub struct Lib {
    /// Its path in `_lib/`, like `chart.js` or `fonts/Inter.woff2`.
    pub name: &'static str,
    stored: Stored,
}

enum Stored {
    Gzipped(&'static [u8]),
    Plain(&'static [u8]),
}

macro_rules! libs {
    (gzipped: $($gz:literal)*; page: $($page:literal)*; fonts: $($font:literal)*;) => {
        /// Every file in `_lib/`.
        pub const ALL: &[Lib] = &[
            $(Lib { name: $gz, stored: Stored::Gzipped(include_bytes!(concat!("../libs/", $gz, ".gz"))) },)*
            $(Lib { name: $page, stored: Stored::Plain(include_bytes!(concat!("../page/", $page))) },)*
            $(Lib {
                name: concat!("fonts/", $font, ".woff2"),
                stored: Stored::Plain(include_bytes!(concat!("../libs/fonts/", $font, ".woff2"))),
            },)*
            Lib { name: LICENSES, stored: Stored::Plain(include_bytes!("../libs/LICENSES.txt")) },
        ];
    };
}

libs! {
    gzipped: "chart.js" "mermaid.js" "marked.js" "katex.js" "katex.css" "react.js" "react-dom.js" "jsx.js" "lucide.js"
        "highlight.js" "tailwind.js";
    page: "page.css" "page.js";
    fonts: "Inter" "JetBrainsMono" "KaTeX_AMS-Regular" "KaTeX_Caligraphic-Bold" "KaTeX_Caligraphic-Regular"
        "KaTeX_Fraktur-Bold" "KaTeX_Fraktur-Regular" "KaTeX_Main-Bold" "KaTeX_Main-BoldItalic" "KaTeX_Main-Italic"
        "KaTeX_Main-Regular" "KaTeX_Math-BoldItalic" "KaTeX_Math-Italic" "KaTeX_SansSerif-Bold"
        "KaTeX_SansSerif-Italic" "KaTeX_SansSerif-Regular" "KaTeX_Script-Regular" "KaTeX_Size1-Regular"
        "KaTeX_Size2-Regular" "KaTeX_Size3-Regular" "KaTeX_Size4-Regular" "KaTeX_Typewriter-Regular";
}

/// The licenses of everything here: they go wherever the files go.
const LICENSES: &str = "LICENSES.txt";

impl Lib {
    /// The file as a page reads it.
    pub fn bytes(&self) -> Cow<'static, [u8]> {
        match self.stored {
            Stored::Plain(bytes) => bytes.into(),
            Stored::Gzipped(gz) => {
                let mut out = vec![];
                flate2::read::GzDecoder::new(gz).read_to_end(&mut out).expect("a library is stored whole");
                out.into()
            }
        }
    }

    /// The file compressed with gzip, when it is stored so: for a browser that takes it.
    pub fn gzipped(&self) -> Option<&'static [u8]> {
        match self.stored {
            Stored::Gzipped(gz) => Some(gz),
            Stored::Plain(_) => None,
        }
    }

    /// What a stylesheet here loads by itself: its fonts.
    fn loads(&self) -> Vec<&'static Lib> {
        if !self.name.ends_with(".css") {
            return vec![];
        }
        let css = String::from_utf8_lossy(&self.bytes()).into_owned();
        ALL.iter().filter(|l| css.contains(&format!("url({})", l.name))).collect()
    }
}

/// The file `name` in `_lib/`.
pub fn find(name: &str) -> Option<&'static Lib> {
    ALL.iter().find(|l| l.name == name)
}

/// The files of `_lib/` a page needs to open without Janus, from the text of its HTML, CSS and scripts: those it
/// names and the fonts those load, each once, and their licenses last. Copied to `_lib/` beside the page's `index.html`, they
/// are found; a script here has no `</script` or `<!--` in it, so it can also go inside the page.
pub fn used<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<&'static Lib> {
    let mut found: Vec<&'static Lib> = vec![];
    let mut add = |l: &'static Lib| {
        if !found.iter().any(|f| f.name == l.name) {
            found.push(l);
        }
    };
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/');
    for text in texts {
        for (at, dir) in text.match_indices("_lib/") {
            let rest = &text[at + dir.len()..];
            let name = &rest[..rest.find(|c| !part(c)).unwrap_or(rest.len())];
            if text[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) {
                continue;
            }
            if let Some(l) = find(name) {
                add(l);
                l.loads().into_iter().for_each(&mut add);
            }
        }
    }
    if !found.is_empty() {
        found.extend(find(LICENSES));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::process::Start;
    use std::path::Path;

    fn text(l: &Lib) -> String {
        String::from_utf8(l.bytes().into_owned()).unwrap()
    }

    /// Every file of the folders is in the list and reads back, and a script can go inside a page.
    #[test]
    fn every_library_is_listed_and_can_go_inside_a_page() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let names = |at: &str| {
            let files = std::fs::read_dir(dir.join(at)).unwrap();
            files.map(|f| f.unwrap().file_name().into_string().unwrap()).collect::<Vec<_>>()
        };
        for f in names("libs").iter().filter_map(|f| f.strip_suffix(".gz")) {
            assert!(find(f).is_some_and(|l| l.gzipped().is_some()), "{f}");
        }
        for f in names("libs/fonts") {
            assert!(find(&format!("fonts/{f}")).is_some_and(|l| l.bytes().starts_with(b"wOF2")), "{f}");
        }
        for l in ALL.iter().filter(|l| l.name.ends_with(".js")) {
            let js = text(l).to_ascii_lowercase();
            assert!(!js.is_empty() && !js.contains("</script") && !js.contains("<!--"), "{}", l.name);
            assert!(!js.contains("sourcemappingurl="), "{}", l.name);
        }
    }

    /// The built files have what `libs/added` holds now: `build.mjs` was run after the last change.
    #[test]
    fn the_libraries_are_built_with_what_is_added() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("libs/added");
        for f in std::fs::read_dir(dir).unwrap() {
            let f = f.unwrap();
            let name = f.file_name().into_string().unwrap();
            let into = if name == "theme.js" { "chart.js" } else { &name };
            let source = std::fs::read_to_string(f.path()).unwrap().replace("\r\n", "\n");
            let source = source.replace("<!--", "\\x3C!--");
            assert!(text(find(into).unwrap()).contains(source.trim()), "run libs/build.mjs again: {name} changed");
        }
    }

    /// Every package the build takes has its license in the file that goes with them.
    #[test]
    fn every_package_has_its_license() {
        let licenses = text(find(LICENSES).unwrap());
        let build = include_str!("../libs/build.mjs");
        let list = build.split("const PACKAGES = {").nth(1).unwrap().split("\n};").next().unwrap();
        let packages: Vec<_> = list.lines().filter_map(|l| l.split_once(": [")).collect();
        assert!(packages.len() > 10);
        for (name, rest) in packages {
            let name = name.trim().trim_matches('"');
            let version = rest.split('"').nth(1).unwrap();
            assert!(licenses.contains(&format!("--- {name} {version} (")), "{name} {version}");
        }
        assert!(licenses.contains("yetone"), "the guard on Marked is magpie's");
    }

    /// What a page uses is found in its HTML, CSS and scripts, nested pages included, with the fonts its
    /// stylesheets load; what only looks like it is not.
    #[test]
    fn what_a_page_uses_is_found_with_its_fonts() {
        let names = |texts: &[&str]| used(texts.iter().copied()).iter().map(|l| l.name).collect::<Vec<_>>();
        assert_eq!(
            names(&[
                "<script src=\"_lib/chart.js\"></script><script src='_lib/chart.js?v=1'>",
                "import '../_lib/marked.js'"
            ]),
            ["chart.js", "marked.js", LICENSES]
        );
        assert_eq!(
            names(&["<link href=_lib/page.css>"]),
            ["page.css", "fonts/Inter.woff2", "fonts/JetBrainsMono.woff2", LICENSES]
        );
        let katex = names(&["@import url(_lib/katex.css);"]);
        assert_eq!((katex.len(), katex[0]), (22, "katex.css"), "with its 20 fonts");
        assert!(names(&["my_lib/chart.js _lib/none.js _lib/ chart.js"]).is_empty());
    }

    /// Marked's guard against scripts, tested where it runs (`libs/marked.test.mjs`).
    #[test]
    fn markdown_cannot_carry_a_script() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("libs");
        let out =
            std::process::Command::new("node").args(["--test", "marked.test.mjs"]).current_dir(dir).start_output();
        let out = out.expect("Node.js on the path");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    }
}
