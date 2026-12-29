use std::{fs, io::Write};

struct SplitMix(u64);
impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn binary(&mut self, n: usize) -> Vec<u8> {
        (0..n)
            .map(|_| match self.next() as u8 {
                10 => 11,
                45 => 46,
                x => x,
            })
            .collect()
    }
    fn line(&mut self, n: usize) -> String {
        (0..n)
            .map(|_| (65 + (self.next() % 26) as u8) as char)
            .collect()
    }
}

fn base64(data: &[u8]) -> Vec<u8> {
    let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = vec![];
    for (i, s) in data.chunks(3).enumerate() {
        if i > 0 && i % 19 == 0 {
            out.extend(b"\r\n")
        }
        let v = u32::from_be_bytes([0, s[0], *s.get(1).unwrap_or(&0), *s.get(2).unwrap_or(&0)]);
        for k in 0..4 {
            out.push(if k > s.len() {
                b'='
            } else {
                table[((v >> (18 - 6 * k)) & 63) as usize]
            });
        }
    }
    out
}

fn write_set(name: &str, records: Vec<Vec<u8>>) {
    let mut pack = fs::File::create(format!("{name}.bin")).unwrap();
    for (i, buf) in records.iter().enumerate() {
        fs::write(format!("{name}-{i:04}.mime"), buf).unwrap();
        pack.write_all(&(buf.len() as u32).to_le_bytes()).unwrap();
        pack.write_all(buf).unwrap();
    }
}

fn tree(r: &mut SplitMix, level: usize) -> Vec<u8> {
    let sub = if level == 6 { "alternative" } else { "mixed" };
    let mut out =
        format!("Content-Type: multipart/{sub}; boundary=level{level}\r\n\r\n--level{level}\r\n")
            .into_bytes();
    if level == 6 {
        write!(out,"Content-Type: text/plain\r\n\r\n{}\r\n--level6\r\nContent-Type: text/html\r\n\r\n<b>{}</b>",r.line(68),r.line(44)).unwrap();
    } else {
        out.extend(tree(r, level + 1));
        write!(out,"\r\n--level{level}\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"level{level}.bin\"\r\n\r\n").unwrap();
        out.extend(r.binary(if level == 5 { 32768 } else { 256 }));
    }
    write!(out, "\r\n--level{level}--").unwrap();
    out
}

pub fn generate() {
    let r = &mut SplitMix(0x4d494d45);
    let mut forms = vec![];
    for i in 0..48 {
        let mut data = b"Content-Type: multipart/form-data; boundary=form42\r\n\r\n".to_vec();
        let size = 800 + (r.next() % 2850) as usize;
        write!(data,"--form42\r\nContent-Disposition: form-data; name=\"user\"\r\n\r\nuser{i}\r\n--form42\r\nContent-Disposition: form-data;\r\n\tname=\"file\"; filename=\"f{i}.dat\"\r\nContent-Type: application/octet-stream\r\n\r\n").unwrap();
        data.extend(r.binary(size));
        data.extend(b"\r\n--form42--\r\n");
        forms.push(data);
    }
    write_set("form", forms);
    for mode in ["lines", "binary", "near"] {
        let mut records = vec![];
        for i in 0..16 {
            let mut data=format!("Content-Type: multipart/mixed; boundary=run42\r\n\r\npreamble {i}\r\n--run42\r\nContent-Type: application/octet-stream\r\nX-Trace: first\r\n second\r\n\r\n").into_bytes();
            match mode {
                "lines" => {
                    for _ in 0..3900 {
                        data.extend(r.line(76).bytes());
                        data.extend(b"\r\n");
                    }
                }
                "binary" => data.extend(r.binary(304200 + i)),
                _ => {
                    data.resize(254 + i % 5, b'x');
                    data.extend(
                        b"\r\n--run42X\r\nbody--run42\r\n--run42--x\r\n--run42 \tmore\r\n--run4",
                    );
                }
            }
            data.extend(b"\r\n--run42--\r\nepilogue");
            records.push(data);
        }
        write_set(mode, records);
    }
    write_set("tree", (0..16).map(|_| tree(r, 1)).collect());
    let mut whole = vec![];
    let mut qp = vec![];
    let mut words = vec![];
    for i in 0..16 {
        let mut text = vec![];
        for j in 0..1400 {
            write!(
                text,
                "{}=20{}=C3=A9{}",
                r.line(41),
                r.line(25),
                if j % 3 == 0 { "=\r\n" } else { "\r\n" }
            )
            .unwrap();
        }
        text.extend(b"end=21");
        let mut data=format!("Content-Type: multipart/mixed; boundary=msg42\r\nSubject: =?UTF-8?Q?Caf=C3=A9_{i}_?=\r\n =?UTF-8?B?4pyT?=\r\n\r\n--msg42\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n").into_bytes();
        data.extend(&text);
        write!(data,"\r\n--msg42\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"note{i}.dat\"\r\nContent-Transfer-Encoding: base64\r\n\r\n").unwrap();
        data.extend(base64(&r.binary(184320 + i)));
        data.extend(b"\r\n--msg42--\r\n");
        whole.push(data);
        qp.push(text);
        let mut pack = vec![];
        for j in 0..256 {
            let word = if j % 2 == 0 {
                format!("=?UTF-8?Q?{}_=C3=A9_{}?=", r.line(j % 23 + 1), r.line(12))
            } else {
                format!(
                    "=?UTF-8?B?{}?=",
                    String::from_utf8(base64(format!("{} ✓", r.line(j % 30 + 1)).as_bytes()))
                        .unwrap()
                )
            };
            pack.extend((word.len() as u32).to_le_bytes());
            pack.extend(word.bytes());
        }
        words.push(pack);
    }
    write_set("whole", whole);
    write_set("qp", qp);
    write_set("words", words);
}
