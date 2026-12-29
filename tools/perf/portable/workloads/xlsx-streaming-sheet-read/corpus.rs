use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";

struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let x = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
}

fn strings(random: &mut SplitMix64) -> String {
    let mut xml = format!("<sst xmlns='{MAIN}' count='200000' uniqueCount='100000'>");
    for i in 0..100_000 {
        write!(
            xml,
            "<si><t>品目 {i} &amp; café &lt;{:08x}&gt;</t></si>",
            random.next() as u32
        )
        .unwrap();
    }
    xml.push_str("</sst>");
    xml
}

fn rows(kind: &str, random: &mut SplitMix64) -> String {
    let (height, width): (u32, u8) = match kind {
        "Ledger" => (50_000, 16),
        "Catalog" => (12_500, 16),
        "Sparse" => (12_500, 16),
        _ => (2048, 8),
    };
    let mut xml = format!("<worksheet xmlns='{MAIN}'><sheetData>");
    for r in 1..=height {
        write!(xml, "<row r='{r}'>").unwrap();
        for c in 0..width {
            let letter = char::from(b'A' + c);
            match kind {
                "Ledger" => {
                    let x = random.next();
                    if c == 0 {
                        write!(xml, "<c r='A{r}' s='1'><v>{}</v></c>", 39000 + x % 9000).unwrap();
                    } else {
                        write!(xml, "<c r='{letter}{r}' t='n'><v>{}</v></c>", x % 100_000).unwrap();
                    }
                }
                "Catalog" => {
                    let i = (r - 1) * 16 + u32::from(c);
                    let index = if i < 100_000 {
                        i
                    } else {
                        (random.next() % 100_000) as u32
                    };
                    write!(xml, "<c r='{letter}{r}' t='s'><v>{index}</v></c>").unwrap();
                }
                "Sparse" => {
                    if matches!(c, 0 | 3 | 5 | 9 | 13 | 15) {
                        write!(xml,"<c r='{letter}{r}' t='inlineStr'><is><t>São &amp; 東京 {:08x}</t></is></c>",random.next() as u16).unwrap();
                    }
                }
                "Summary" if r % 8 == 1 && c == 1 => {
                    write!(xml, "<c r='B{r}' t='inlineStr'><is><t>週 {r}</t></is></c>").unwrap()
                }
                "Summary" if r % 8 <= 2 && r % 8 != 0 && (1..=3).contains(&c) => (),
                _ => {
                    let x = random.next() % 100_000;
                    write!(xml, "<c r='{letter}{r}'").unwrap();
                    match c {
                        1 => write!(xml, " t='b'><v>{}</v>", x % 2),
                        2 => write!(xml, " t='e'><f>1/0</f><v>#DIV/0!</v>"),
                        3 => write!(xml, " t='str'><f>\"été\"</f><v>été</v>"),
                        4 => write!(xml, ">"),
                        5 => write!(xml, " t='b'><f>{x}&gt;0</f><v>{}</v>", u8::from(x > 0)),
                        6 => write!(xml, " t='e'><v>#N/A</v>"),
                        _ => write!(xml, "><f>{x}+1</f><v>{}</v>", x + 1),
                    }
                    .unwrap();
                    xml.push_str("</c>");
                }
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData>");
    if kind == "Summary" {
        xml.push_str("<mergeCells count='256'>");
        for r in (1..=height).step_by(8) {
            write!(xml, "<mergeCell ref='B{r}:D{}'/>", r + 1).unwrap();
        }
        xml.push_str("</mergeCells>");
    }
    xml.push_str("</worksheet>");
    xml
}

fn damaged_sheet(n: usize) -> String {
    let cell = match n {
        8..=11 => format!(
            "<c r='{}1'><v>1</v></c>",
            ["XFE", "XFF", "ZZZ", "AAAA"][n - 8]
        ),
        12..=15 => format!("<c r='A{}'><v>2</v></c>", 1048577 + n - 12),
        16..=19 => format!("<c r='A1' t='str'><v>&unknown{n};</v></c>"),
        20..=23 => format!(
            "<c r='A1'>{}1{}</c>",
            "<nested>".repeat(128 + n),
            "</nested>".repeat(128 + n)
        ),
        _ => format!("<c r='A1'><v>{n}</v></c>"),
    };
    format!("<worksheet xmlns='{MAIN}'><sheetData><row r='1'>{cell}</row></sheetData></worksheet>")
}

// Keep a readable ZIP directory. Cut the last deflate stream and shorten only its compressed sizes.
fn shorten(buf: &mut Vec<u8>, remove: usize) {
    let word = |at: usize| u32::from_le_bytes(buf[at..at + 4].try_into().unwrap()) as usize;
    let end = buf.len() - 22;
    assert_eq!(word(end), 0x06054b50);
    let central = word(end + 16);
    let mut last = central;
    while last + 46 < end {
        assert_eq!(word(last), 0x02014b50);
        let next = last
            + 46
            + (28..34)
                .step_by(2)
                .map(|i| {
                    u16::from_le_bytes(buf[last + i..last + i + 2].try_into().unwrap()) as usize
                })
                .sum::<usize>();
        if next == end {
            break;
        }
        last = next;
    }
    let local = word(last + 42);
    assert_eq!(word(local), 0x04034b50);
    let size = word(last + 20);
    assert_eq!(size, word(local + 18));
    for at in [last + 20, local + 18] {
        buf[at..at + 4].copy_from_slice(&((size - remove) as u32).to_le_bytes());
    }
    buf[end + 16..end + 20].copy_from_slice(&((central - remove) as u32).to_le_bytes());
    buf.drain(central - remove..central);
}

fn archive(id: usize, bad: Option<usize>, rng: &mut SplitMix64) -> (Vec<u8>, usize) {
    let kinds: &[&str] = match (bad, id) {
        (Some(_), _) => &["Invalid"],
        (_, 0..=2) => &["Ledger"],
        (_, 3..=5) => &["Catalog"],
        (_, 6..=9) => &["Sparse"],
        _ => &["Transactions", "Summary"],
    };
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, data: &str| {
        let options = SimpleFileOptions::default()
            .last_modified_time(zip::DateTime::default())
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(6));
        zip.start_file(name, options).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    };
    let mut types=format!("<Types xmlns='http://schemas.openxmlformats.org/package/2006/content-types'><Default Extension='rels' ContentType='application/vnd.openxmlformats-package.relationships+xml'/><Default Extension='xml' ContentType='application/xml'/><Override PartName='/xl/workbook.xml' ContentType='{MIME}.sheet.main+xml'/>");
    let mut links = format!("<Relationships xmlns='{RELS}'>");
    let mut book = format!("<workbook xmlns='{MAIN}' xmlns:r='{REL}'><sheets>");
    for (i, kind) in kinds.iter().enumerate() {
        let tab = i + 1;
        let key = match bad {
            Some(n @ 0..=7) => n + 2,
            _ => tab,
        };
        write!(
            book,
            "<sheet name='{kind} {id} Δ' sheetId='{tab}' r:id='rId{key}'/>"
        )
        .unwrap();
        write!(links,"<Relationship Id='rId{tab}' Type='{REL}/worksheet' Target='worksheets/sheet{tab}.xml'/>").unwrap();
        write!(types,"<Override PartName='/xl/worksheets/sheet{tab}.xml' ContentType='{MIME}.worksheet+xml'/>").unwrap();
    }
    if kinds[0] == "Catalog" || kinds[0] == "Ledger" {
        let (part, data) = if kinds[0] == "Catalog" {
            ("sharedStrings", strings(rng))
        } else {
            ("styles",format!("<styleSheet xmlns='{MAIN}'><cellXfs count='2'><xf numFmtId='0'/><xf numFmtId='14' applyNumberFormat='1'/></cellXfs></styleSheet>"))
        };
        write!(
            links,
            "<Relationship Id='rId2' Type='{REL}/{part}' Target='{part}.xml'/>"
        )
        .unwrap();
        write!(
            types,
            "<Override PartName='/xl/{part}.xml' ContentType='{MIME}.{part}+xml'/>"
        )
        .unwrap();
        add(&format!("xl/{part}.xml"), &data);
    }
    add("[Content_Types].xml", &format!("{types}</Types>"));
    add("_rels/.rels",&format!("<Relationships xmlns='{RELS}'><Relationship Id='rId1' Type='{REL}/officeDocument' Target='xl/workbook.xml'/></Relationships>"));
    add("xl/workbook.xml", &format!("{book}</sheets></workbook>"));
    add(
        "xl/_rels/workbook.xml.rels",
        &format!("{links}</Relationships>"),
    );
    let mut expanded = 0;
    for (i, kind) in kinds.iter().enumerate() {
        let data = match bad {
            Some(n) => damaged_sheet(n),
            None => rows(kind, rng),
        };
        expanded += data.len();
        add(&format!("xl/worksheets/sheet{}.xml", i + 1), &data);
    }
    let mut bytes = zip.finish().unwrap().into_inner();
    if let Some(n @ 24..=31) = bad {
        shorten(&mut bytes, n - 8);
    }
    (bytes, expanded)
}

pub fn generate(root: &Path) {
    let mut rng = SplitMix64(0x584c5358);
    let (mut compressed, mut expanded) = (0, 0);
    for id in 0..16 {
        let (data, len) = archive(id, None, &mut rng);
        compressed += data.len();
        expanded += len;
        fs::write(root.join(format!("book-{id}.xlsx")), data).unwrap();
    }
    println!("16 valid archives, {compressed} bytes, {expanded} worksheet XML bytes");
    for n in 0..32 {
        let (data, _) = archive(n, Some(n), &mut rng);
        fs::write(root.join(format!("bad-{n}.xlsx")), data).unwrap();
    }
}
