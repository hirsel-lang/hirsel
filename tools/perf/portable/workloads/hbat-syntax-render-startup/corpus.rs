use std::fs;

pub const EXT: [&str; 7] = ["rs", "c", "json", "toml", "sql", "py", "sh"];
pub const LANGUAGE: [&str; 7] = ["rust", "c", "json", "toml", "sql", "python", "shell"];
pub const COLD: usize = 64;
pub const LAUNCHES: usize = 501;
pub const LINES: usize = 240_000;
pub const BYTES: usize = 12 * 1024 * 1024;

pub fn path(i: usize) -> String {
    let ext = EXT[i % EXT.len()];
    if i < COLD {
        format!("inputs/cold{i:02}.{ext}")
    } else {
        format!("inputs/warm.{}", EXT[i - COLD])
    }
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }

    fn line(&mut self, lang: usize, row: usize, count: usize, warm: bool) -> String {
        let v = self.next();
        let id = ["α", "δ", "é", "ø"][(v & 3) as usize];
        let n = (v >> 8) % 10000;
        let s = [r#"a\nb"#, r#"c\"d"#, r#"e\\f"#, r#"g\th"#][((v >> 3) & 3) as usize];
        let tag = if warm {
            format!(" {v:016x}")
        } else {
            String::new()
        };
        match lang {
            0 if warm && v & 4 == 0 => format!("let {id} = {n}; /* a /* β */ z */ // {s}"),
            0 => format!(r#"let {id} = ("{s}",0x{n:x}); //{tag}"#),
            1 if warm && v & 4 == 0 => format!(r#"if ({id} < {n}) return "{s}"; /* λ */"#),
            1 => format!(r#"return f({id},{n},"{s}"); //{tag}"#),
            2 => {
                let left = if row == 0 { "[" } else { " " };
                let right = if row + 1 == count { "]" } else { "," };
                let b = if v & 4 == 0 { "true" } else { "false" };
                format!(r#"{left}[{b},"{id}{s}{tag}",{n},null]{right}"#)
            }
            3 => format!(r#"class.k{row}=["{id}{s}", {n}] #{tag}"#),
            4 => format!(r#"SELECT '{s}', {n} AS {id}; --{tag}"#),
            5 => format!(r#"if {id} < {n}: f("{s}") #{tag}"#),
            6 => format!(
                r#"for k in "{id}{s}" {n};do :;done{suffix}"#,
                suffix = if warm {
                    format!(" #{tag}")
                } else {
                    String::new()
                }
            ),
            _ => unreachable!(),
        }
    }
}

pub fn generate() {
    fs::create_dir_all("inputs").unwrap();
    let mut rng = SplitMix64(0x48424154);
    for i in 0..COLD + EXT.len() {
        let warm = i >= COLD;
        let lang = if warm { i - COLD } else { i % EXT.len() };
        let begin = lang * LINES / EXT.len();
        let count = if warm {
            (lang + 1) * LINES / EXT.len() - begin
        } else {
            120
        };
        let mut text = String::new();
        for row in 0..count {
            let at = begin + row;
            let bytes = if warm {
                (at + 1) * BYTES / LINES - at * BYTES / LINES
            } else {
                (row + 1) * 4096 / 120 - row * 4096 / 120
            };
            let line = rng.line(lang, row, count, warm);
            assert!(line.len() < bytes, "line too long for {bytes}: {line}");
            text.push_str(&line);
            text.extend(std::iter::repeat_n(' ', bytes - 1 - line.len()));
            text.push('\n');
        }
        fs::write(path(i), text).unwrap();
    }
    for i in 0..8 {
        let mut data = format!("let x = {};\n// ", rng.next()).into_bytes();
        if i >= 4 {
            data.push(0);
        }
        data.push([0x80, 0xc0, 0xf5, 0xff][i % 4]);
        data.push(b'\n');
        fs::write(format!("inputs/bad{i}.rs"), data).unwrap();
    }
}
