use super::*;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

fn read_bytes(bytes: impl Into<Vec<u8>>) -> Reading {
    reading(bytes.into(), Instant::now() + WAIT)
}

fn text_of(bytes: impl Into<Vec<u8>>) -> String {
    match read_bytes(bytes) {
        Reading::Text { text, cut: false } => text,
        other => panic!("{other:?}"),
    }
}

/// What could be read of a file that is not whole.
fn some_of(bytes: impl Into<Vec<u8>>) -> String {
    match read_bytes(bytes) {
        Reading::Text { text, cut: true } => text,
        other => panic!("{other:?}"),
    }
}

fn zipped(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, text) in parts {
        zip.start_file(*name, SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated))
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn word(body: &str) -> Vec<u8> {
    zipped(&[("word/document.xml", &format!("<w:document><w:body>{body}</w:body></w:document>"))])
}

/// A PDF of one page whose font is named and not in the file, as the invoices of Chinese systems are.
fn pdf(encoding: &str, order: &str, said: &[u8]) -> Vec<u8> {
    let hex: String = said.iter().map(|b| format!("{b:02x}")).collect();
    let draw = format!("BT /F1 12 Tf 72 700 Td <{hex}> Tj 0 -20 Td <{hex}> Tj ET");
    pdf_drawing(
        &draw,
        &format!(
            "<</Type/Font/Subtype/Type0/BaseFont/STSong-Light-{encoding}/Encoding/{encoding}/DescendantFonts[6 0 R]>>"
        ),
        order,
    )
}

fn pdf_drawing(draw: &str, font: &str, order: &str) -> Vec<u8> {
    let parts = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>".into(),
        format!("<</Length {}>>stream\n{draw}\nendstream", draw.len()),
        font.into(),
        format!("<</Type/Font/Subtype/CIDFontType0/BaseFont/STSong-Light/CIDSystemInfo<</Registry(Adobe)/Ordering({order})/Supplement 2>>/DW 1000/FontDescriptor 7 0 R>>"),
        "<</Type/FontDescriptor/FontName/STSong-Light/Flags 6/FontBBox[-25 -254 1000 880]/ItalicAngle 0/Ascent 752/Descent -271/CapHeight 737/StemV 58>>".into(),
    ];
    let (mut out, mut at) = ("%PDF-1.4\n".to_string(), vec![]);
    for (i, p) in parts.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj{p}endobj\n", i + 1);
    }
    let table = out.len();
    out += "xref\n0 8\n0000000000 65535 f \n";
    at.iter().for_each(|o| out += &format!("{o:010} 00000 n \n"));
    out += &format!("trailer<</Size 8/Root 1 0 R>>\nstartxref\n{table}\n%%EOF");
    out.into_bytes()
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

#[test]
fn plain_text_is_read_in_the_encodings_in_use() {
    assert_eq!(text_of("一行\r\n二行\n"), "一行\n二行");
    assert_eq!(text_of(encoding_rs::GB18030.encode("甲方：上海").0.into_owned()), "甲方：上海");
    assert_eq!(text_of([b"\xfe\xff".to_vec(), utf16("大端")].concat()), "大端");
    assert_eq!(text_of("\u{feff}a,b"), "a,b");
    assert_eq!(text_of(""), "");
    for odd in [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], b"\xff\xd8\xff\xe0\0\x10JFIF", b"\xcf\xfa\xed\xfe\x07\0\0\x01"] {
        assert_eq!(read_bytes(odd), Reading::Nothing(Why::Unknown), "{odd:?}");
    }
}

#[test]
fn word_is_read_a_line_a_paragraph_and_a_row_of_a_table() {
    let said = word(
        "<w:p><w:pPr><w:tabs><w:tab w:val=\"left\"/></w:tabs></w:pPr><w:r><w:t>甲 &amp; 乙</w:t><w:tab/><w:t>&#20013;</w:t></w:r></w:p>\
         <w:p><w:r><w:delText>删掉的</w:delText><w:instrText>PAGE</w:instrText><w:t xml:space=\"preserve\">a </w:t><w:br/><w:t>b</w:t></w:r></w:p>\
         <w:tbl><w:tr><w:tc><w:p><w:r><w:t>项</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>价</w:t></w:r></w:p></w:tc></w:tr></w:tbl>\
         <mc:AlternateContent><mc:Choice><w:p><w:r><w:t>框</w:t></w:r></w:p></mc:Choice><mc:Fallback><w:p><w:r><w:t>框</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent>",
    );
    assert_eq!(text_of(said), "甲 & 乙\t中\na \nb\n项\t价\t\n框");
    let noted = zipped(&[
        ("word/document.xml", "<d><w:p><w:r><w:t>正文</w:t></w:r></w:p></d>"),
        ("word/footnotes.xml", "<f><w:footnote><w:p/></w:footnote></f>"),
        ("word/comments.xml", "<c><w:comment><w:p><w:r><w:t>改一下</w:t></w:r></w:p></w:comment></c>"),
    ]);
    assert_eq!(text_of(noted), "正文\n--- comments ---\n改一下");
}

#[test]
fn slides_are_read_in_the_order_they_are_shown_with_their_notes() {
    let slide = |t: &str| format!("<p:sld><a:p><a:r><a:t>{t}</a:t></a:r></a:p></p:sld>");
    let (first, second, notes) = (slide("先放的"), slide("后放的"), slide("讲稿"));
    let said = zipped(&[
        (
            "ppt/presentation.xml",
            "<p:presentation><p:sldIdLst><p:sldId id=\"1\" r:id=\"b\"/><p:sldId id=\"2\" r:id=\"a\"/></p:sldIdLst></p:presentation>",
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            "<Relationships><Relationship Id=\"a\" Type=\"x/slide\" Target=\"slides/slide1.xml\"/><Relationship Id=\"b\" Type=\"x/slide\" Target=\"/ppt/slides/slide2.xml\"/></Relationships>",
        ),
        ("ppt/slides/slide1.xml", &second),
        ("ppt/slides/slide2.xml", &first),
        (
            "ppt/slides/_rels/slide2.xml.rels",
            "<Relationships><Relationship Id=\"n\" Type=\"x/notesSlide\" Target=\"../notesSlides/notesSlide1.xml\"/></Relationships>",
        ),
        ("ppt/notesSlides/notesSlide1.xml", &notes),
    ]);
    assert_eq!(text_of(said), "--- 1/2 ---\n先放的\n(notes)\n讲稿\n--- 2/2 ---\n后放的");
}

fn one_slide(body: &str) -> Vec<u8> {
    zipped(&[
        ("ppt/presentation.xml", "<p:presentation><p:sldId r:id=\"a\"/><p:sldId r:id=\"b\"/></p:presentation>"),
        (
            "ppt/_rels/presentation.xml.rels",
            "<Relationships><Relationship Id=\"a\" Type=\"x/slide\" Target=\"a.xml\"/><Relationship Id=\"b\" Type=\"x/slide\" Target=\"b.xml\"/></Relationships>",
        ),
        ("ppt/a.xml", &format!("<p:sld>{body}</p:sld>")),
        ("ppt/b.xml", "<p:sld><a:p><a:r><a:t>下一张</a:t></a:r></a:p></p:sld>"),
    ])
}

/// PowerPoint writes a break with how it looks inside: what is on both sides of it stays apart.
#[test]
fn a_break_inside_a_paragraph_of_a_slide_ends_the_line() {
    let said = "<a:p><a:r><a:t>2025 收入 100</a:t></a:r><a:br><a:rPr lang=\"zh-CN\"/></a:br><a:r><a:t>200 是目标</a:t></a:r></a:p>";
    assert_eq!(text_of(one_slide(said)), "--- 1/2 ---\n2025 收入 100\n200 是目标\n--- 2/2 ---\n下一张");
}

/// What is damaged in one place costs that place, and the rest says it is not all.
#[test]
fn what_is_whole_in_a_damaged_file_is_read() {
    let body = "<d><w:p><w:r><w:t>正文</w:t></w:r></w:p></d>";
    let noted = |comments| zipped(&[("word/document.xml", body), ("word/comments.xml", comments)]);
    assert_eq!(some_of(noted("<c><w:p></w:r>")), "正文");
    assert_eq!(some_of(word("<w:p><w:r><w:t>前面</w:t></w:r></w:p></w:x>")), "前面");
    let bad = one_slide("<a:p><a:r><a:t>半张</a:t></a:r></a:x>");
    assert_eq!(some_of(bad), "--- 1/2 ---\n半张\n--- 2/2 ---\n下一张");

    let cell = |at: &str, v: &str| format!("<row r=\"1\"><c r=\"{at}\"><v>{v}</v></c></row>");
    let bad = "<row r=\"1\"><c r=\"A1\"><v>7</v></c><c r=\"B1\"><v>8</c></row>";
    assert_eq!(
        some_of(sheets(&[&cell("A1", "1"), bad, &cell("A1", "3")])),
        "--- 报价 ---\n1\n--- 表2 ---\n7\n--- 表3 ---\n3"
    );
    let none = "<row r=\"1\"><c r=\"A1\"><v>8</c></row>";
    assert_eq!(read_bytes(workbook(none)), Reading::Nothing(Why::Broken), "a name alone is no text");
}

fn workbook(rows: &str) -> Vec<u8> {
    sheets(&[rows])
}

/// A workbook of sheets with `rows` each; the first is called 报价.
fn sheets(rows: &[&str]) -> Vec<u8> {
    let n = || 1..=rows.len();
    let name = |i: usize| if i == 1 { "报价".to_string() } else { format!("表{i}") };
    let named: String = n().map(|i| format!("<sheet name=\"{}\" sheetId=\"{i}\" r:id=\"s{i}\"/>", name(i))).collect();
    let files: String = n()
        .map(|i| format!("<Relationship Id=\"s{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>"))
        .collect();
    let of = |rows: &&str| {
        format!(
            "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{rows}</sheetData></worksheet>"
        )
    };
    let parts: Vec<(String, String)> =
        n().map(|i| format!("xl/worksheets/sheet{i}.xml")).zip(rows.iter().map(of)).collect();
    let (named, files) = (
        format!(
            "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>{named}</sheets></workbook>"
        ),
        format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{files}</Relationships>"
        ),
    );
    let mut all = vec![
        (
            "_rels/.rels",
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"b\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>",
        ),
        ("xl/workbook.xml", &named),
        ("xl/_rels/workbook.xml.rels", &files),
        (
            "xl/styles.xml",
            "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/></cellXfs></styleSheet>",
        ),
        (
            "xl/sharedStrings.xml",
            "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><si><t>品名</t></si></sst>",
        ),
    ];
    all.extend(parts.iter().map(|(name, text)| (name.as_str(), text.as_str())));
    zipped(&all)
}

#[test]
fn a_workbook_is_read_a_row_a_line_with_dates_as_dates() {
    let said = workbook(
        "<row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"C1\" t=\"inlineStr\"><is><t>日\n期</t></is></c></row>\
         <row r=\"3\"><c r=\"A3\"><v>12.5</v></c><c r=\"C3\" s=\"1\"><v>46387</v></c></row>",
    );
    assert_eq!(text_of(said), "--- 报价 ---\n品名\t\t日 期\n12.5\t\t2026-12-31");
    // Two cells at the opposite corners of the largest sheet there can be.
    let far = workbook(
        "<row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"1048576\"><c r=\"XFD1048576\"><v>2</v></c></row>",
    );
    assert_eq!(text_of(far).split_whitespace().collect::<Vec<_>>(), ["---", "报价", "---", "1", "2"]);
}

#[test]
fn an_open_document_workbook_is_read_too() {
    let said = zipped(&[
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
        (
            "content.xml",
            "<office:document-content><office:body><office:spreadsheet><table:table table:name=\"表\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>甲</text:p></table:table-cell><table:table-cell office:value-type=\"float\" office:value=\"3\"/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>",
        ),
        ("META-INF/manifest.xml", "<manifest:manifest/>"),
    ]);
    assert_eq!(text_of(said), "--- 表 ---\n甲\t3");
}

#[test]
fn what_office_wrote_before_2007_is_a_workbook_or_said_to_be_old() {
    let container = |name: &str, bytes: &[u8]| {
        let mut file = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
        file.create_stream(name).unwrap().write_all(bytes).unwrap();
        file.flush().unwrap();
        file.into_inner().into_inner()
    };
    let record = |kind: u16, body: &[u8]| [&kind.to_le_bytes()[..], &(body.len() as u16).to_le_bytes(), body].concat();
    let start = |what: u8| record(0x809, &[0, 6, what, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let sheet = |at: u32| record(0x85, &[&at.to_le_bytes()[..], &[0, 0, 2, 0], b"S1"].concat());
    let before = start(5).len() + sheet(0).len() + 4;
    let number = record(0x203, &[&[0, 0, 1, 0, 0, 0][..], &42f64.to_le_bytes()].concat());
    let book = [start(5), sheet(before as u32), record(0x0a, &[]), start(0x10), number, record(0x0a, &[])].concat();
    assert_eq!(text_of(container("Workbook", &book)), "--- S1 ---\n\t42");

    assert_eq!(read_bytes(container("WordDocument", b"x")), Reading::Nothing(Why::OldOffice));
    assert_eq!(read_bytes(container("EncryptedPackage", b"x")), Reading::Nothing(Why::Locked));
    assert_eq!(read_bytes(container("Thumbs", b"x")), Reading::Nothing(Why::Unknown));
}

#[test]
fn a_pdf_is_read_also_when_it_only_names_its_chinese_font() {
    let gbk = encoding_rs::GBK.encode("合同编号").0.into_owned();
    for (encoding, order, said, is) in [
        ("UniGB-UCS2-H", "GB1", utf16("合同编号"), "合同编号"),
        ("GBK-EUC-H", "GB1", gbk, "合同编号"),
        ("UniJIS-UCS2-H", "Japan1", utf16("東京都"), "東京都"),
    ] {
        assert_eq!(text_of(pdf(encoding, order, &said)), format!("--- 1/1 ---\n{is}\n{is}"), "{encoding}");
    }
    let latin = "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>";
    // Words set apart by where they stand, and the text a scanner puts unseen over its picture (3 Tr).
    let apart = "BT /F1 10 Tf 3 Tr 10 700 Td (Total) Tj 60 0 Td (42) Tj ET";
    assert_eq!(text_of(pdf_drawing(apart, latin, "GB1")), "--- 1/1 ---\nTotal 42");
    assert_eq!(read_bytes(pdf_drawing("0 0 10 10 re f", latin, "GB1")), Reading::Nothing(Why::Pictures));
}

#[test]
fn an_archive_only_lists_what_is_in_it() {
    let said = zipped(&[("资料/合同.txt", "机密"), ("../../evil", "x")]);
    let Reading::Listing { text, cut: false } = read_bytes(said) else { panic!() };
    assert_eq!(text, "资料/合同.txt\t6 B\n../../evil\t1 B");
}

#[test]
fn what_is_damaged_gives_no_text() {
    let whole = word("<w:p><w:r><w:t>甲</w:t></w:r></w:p>");
    assert_eq!(read_bytes(&whole[..whole.len() / 2]), Reading::Nothing(Why::Broken));
    assert_eq!(read_bytes(word("<w:p></w:r>")), Reading::Nothing(Why::Broken));
    assert_eq!(read_bytes(&b"%PDF-1.7\nnothing of one"[..]), Reading::Nothing(Why::Broken));
}

#[test]
fn text_past_the_limit_is_cut_and_says_so() {
    let Reading::Text { text, cut: true } = read_bytes("长".repeat(MAX_TEXT)) else { panic!() };
    assert!(text.len() <= MAX_TEXT && text.len() > MAX_TEXT - 3);
    // Out of time: what there is so far.
    let late = reading(workbook("<row r=\"1\"><c r=\"A1\"><v>1</v></c></row>"), Instant::now());
    assert_eq!(late, Reading::Nothing(Why::Slow));
    // A PDF nobody got to look into is not said to be a scan.
    let late = reading(pdf("UniGB-UCS2-H", "GB1", &utf16("合同编号")), Instant::now());
    assert_eq!(late, Reading::Nothing(Why::Slow));
}
