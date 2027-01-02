//! PDF: the glyphs of each page in the order they are drawn, as the characters they stand for, with the
//! lines and spaces that where they are on the page says there are.

use crate::Why;
use crate::out::Out;
use hayro_cmap::BfString;
use hayro_interpret::font::{Glyph, GlyphRun};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache,
    InterpreterSettings, SoftMask, interpret_page,
};
use hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use kurbo::{Affine, BezPath, Point, Rect};
use unicode_normalization::UnicodeNormalization;

/// What a glyph with no character to it is read as.
const UNREAD: char = '\u{fffd}';

pub fn text(bytes: Vec<u8>, out: &mut Out) -> Result<(), Why> {
    let pdf = Pdf::new(bytes).map_err(|e| match e {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => Why::Locked,
        _ => Why::Broken,
    })?;
    let cache = InterpreterCache::new();
    let pages = pdf.pages();
    let (mut read, mut unread, mut all) = (0usize, 0usize, true);
    for (i, page) in pages.iter().enumerate() {
        if out.full() {
            all = false;
            break;
        }
        let at = Rect::new(0., 0., 1., 1.);
        let mut context = Context::new(Affine::IDENTITY, at, &cache, pdf.xref(), InterpreterSettings::default());
        let mut glyphs = Glyphs::default();
        interpret_page(page, &mut context, &mut glyphs);
        let text = glyphs.text.trim();
        let missing = text.chars().filter(|c| *c == UNREAD).count();
        unread += missing;
        read += text.chars().filter(|c| !c.is_whitespace()).count() - missing;
        out.over(&format!("{}/{}", i + 1, pages.len()));
        out.push(text);
    }
    match read > unread {
        true => Ok(()),
        // Nothing, or mostly glyphs nobody can tell: as good as a picture, once every page was looked at.
        false if all => Err(Why::Pictures),
        false => Err(Why::Slow),
    }
}

#[derive(Default)]
struct Glyphs {
    text: String,
    /// Where the last one ended, and its size.
    last: Option<(Point, f64)>,
}

impl Glyphs {
    fn push(&mut self, c: char) {
        match c {
            // Fonts map a character to the radical that looks like it, and letters to one glyph.
            '\u{2e80}'..='\u{2fdf}' | '\u{fb00}'..='\u{fb06}' => self.text.extend([c].into_iter().nfkc()),
            c if c.is_control() => self.text.push(' '),
            c => self.text.push(c),
        }
    }
}

impl Device<'_> for Glyphs {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, _: &DrawMode) {
        for g in run.glyphs() {
            if self.text.len() > crate::MAX_TEXT {
                return;
            }
            // A glyph is a thousand units high.
            let on_page = props.transform * g.transform();
            let start = on_page * Point::ZERO;
            let size = (on_page * Point::new(0., 1000.) - start).hypot();
            let width = match &**g {
                Glyph::Outline(o) => o.advance_width(),
                Glyph::Type3(o) => o.advance_width(),
            };
            if let Some((end, before)) = self.last {
                let gap = start.x - end.x;
                if (start.y - end.y).abs() > 0.5 * size.min(before) {
                    self.text.push('\n');
                } else if gap > 0.25 * size || gap < -size {
                    self.text.push(' ');
                }
            }
            match g.as_unicode() {
                Some(BfString::Char(c)) => self.push(c),
                Some(BfString::String(s)) => s.chars().for_each(|c| self.push(c)),
                None => self.push(UNREAD),
            }
            self.last = Some((on_page * Point::new(f64::from(width.unwrap_or(0.)), 0.), size));
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
