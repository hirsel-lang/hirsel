pub const SEQ: u64 = 0;
pub const CLIENT: u64 = 1;
pub const SOCKET: u64 = 2;
pub const SHARED: u64 = 3;
pub const CAPABILITY: u64 = 4;
pub const FUNCTION: u64 = 5;
pub const SECRET: u64 = 6;
pub const ELEMENT: u64 = 8;
/// Guard row: `[tag_offset, CASE | OTHER? | (width << 8) | (covered << 16), low, count]`.
pub const CASE: u64 = 16;
pub const OTHER: u64 = 32;
pub const PADDING: u64 = 64;
pub const MEDIA: u64 = 128;
/// Non-flag tag avoiding `ELEMENT | CASE | OTHER | PADDING`.
pub const POSTED_PUBLISHER: u64 = 129;
pub const POSTED_READER: u64 = 130;
/// A resource crosses as one holder. A nonzero last word requires guest cleanup.
pub const RESOURCE: u64 = 131;

pub fn live(rows: &[[u64; 4]], tag: &dyn Fn(u64, u64) -> u64) -> Vec<[u64; 4]> {
    let mut out = Vec::with_capacity(rows.len());
    visit_live(rows, 0, tag, &mut |row| out.push(row), &mut |_| {});
    out
}

pub fn held_guards(rows: &[[u64; 4]], tag: &dyn Fn(u64, u64) -> u64) -> Vec<[u64; 4]> {
    let mut out = Vec::new();
    visit_live(rows, 0, tag, &mut |_| {}, &mut |guard| out.push(guard));
    out
}

pub fn inside(row: &[u64; 4], word: u64) -> bool {
    word.wrapping_sub(row[2]) & width_mask(row) < row[3]
}

pub fn width_mask(row: &[u64; 4]) -> u64 {
    let width = (row[1] >> 8) & 0xff;
    if width >= 8 {
        u64::MAX
    } else {
        (1 << (8 * width)) - 1
    }
}

pub fn guarded(rows: &[[u64; 4]]) -> bool {
    rows.iter().any(|r| r[1] & (CASE | ELEMENT) == CASE)
}

pub fn padding(
    rows: &[[u64; 4]],
    element: bool,
    tag: &dyn Fn(u64, u64) -> u64,
    mut clear: impl FnMut(u64, u64),
) {
    let flag = if element { ELEMENT } else { 0 };
    visit_live(
        rows,
        flag,
        tag,
        &mut |[at, kind, len, _]| {
            if kind == (PADDING | flag) {
                clear(at, len);
            }
        },
        &mut |_| {},
    );
}

pub fn elements(rows: &[[u64; 4]]) -> &[[u64; 4]] {
    let n = rows.iter().take_while(|r| r[1] & ELEMENT != 0).count();
    &rows[..n]
}

pub fn sequences(rows: &[[u64; 4]]) -> impl Iterator<Item = (&[u64; 4], &[[u64; 4]])> + Clone {
    rows.iter()
        .enumerate()
        .filter(|(_, row)| row[1] == SEQ)
        .map(|(i, row)| (row, elements(&rows[i + 1..])))
}

fn visit_live(
    rows: &[[u64; 4]],
    flag: u64,
    tag: &dyn Fn(u64, u64) -> u64,
    visit: &mut impl FnMut([u64; 4]),
    held: &mut impl FnMut([u64; 4]),
) {
    let mut i = 0;
    while i < rows.len() {
        let r = rows[i];
        i += 1;
        if r[1] & CASE == 0 || r[1] & ELEMENT != flag {
            visit(r);
            continue;
        }
        let covered = (r[1] >> 16) as usize;
        let width = (r[1] >> 8) & 0xff;
        if inside(&r, tag(r[0], width)) != (r[1] & OTHER != 0) {
            held(r);
            visit_live(&rows[i..i + covered], flag, tag, visit, held);
        }
        i += covered;
    }
}
