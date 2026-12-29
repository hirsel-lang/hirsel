use std::fs;
use std::io::Write;

struct SplitMix(u64);
impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn choose(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn text(&mut self, base: usize, variation: usize) -> String {
        (0..base + self.choose(variation))
            .map(|_| b"abcdefghijklmnopqrstuvwxyz0123456789"[self.choose(36)] as char)
            .collect()
    }
}

fn head(r: &mut SplitMix, response: bool, large: bool) -> String {
    let mut wire = if response {
        let status = [
            "200 OK",
            "201 Created",
            "204 No Content",
            "304 Not Modified",
            "404 Not Found",
            "503 Service Unavailable",
        ][r.choose(6)];
        format!("HTTP/1.1 {}\r\n", status)
    } else {
        let method = ["GET", "POST", "GET", "HEAD", "OPTIONS", "PUT"][r.choose(6)];
        format!(
            "{} /v1/{}/{} HTTP/1.1\r\n",
            method,
            r.text(3, 10),
            r.next() % 10000000
        )
    };
    let mut fields = if response {
        vec![
            "Server: edge".to_owned(),
            "Content-Type: application/json".into(),
            format!("X-Request-Id: {:016x}", r.next()),
            "Content-Length: 0".into(),
        ]
    } else {
        vec![
            format!("Host: {}.test", r.text(3, 9)),
            "Content-Length: 0".into(),
            "Accept: */*".into(),
            format!("X-Id: {:x}", r.next()),
        ]
    };
    if large {
        fields.push(format!(
            "Cache-Control: private, max-age={}, must-revalidate, no-transform",
            r.next() % 86400
        ));
        fields.push("Connection: keep-alive".into());
        if response {
            fields.push(format!(
                "Set-Cookie: id={}; HttpOnly; Secure; SameSite=Lax",
                r.text(180, 640)
            ));
            fields.push(format!(
                "Content-Security-Policy: default-src 'self'; script-src 'nonce-{}'",
                r.text(40, 100)
            ));
            fields.push("Vary: Accept-Encoding, Origin".into());
            fields.push("Strict-Transport-Security: max-age=31536000; includeSubDomains".into());
        } else {
            fields.push(format!(
                "Cookie: lang=en; session={}; prefs={}",
                r.text(180, 640),
                r.text(32, 96)
            ));
            fields.push(format!("User-Agent: Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{}.0.0.0 Safari/537.36 {}", 110+r.choose(35), r.text(8, 48)));
            fields.push("Accept-Language: en-US,en;q=0.9".into());
            fields.push("Accept-Encoding: gzip, deflate, br".into());
        }
        let count = 16 + r.choose(33);
        let names = [
            "X-Trace",
            "X-Forwarded-For",
            "X-Cache",
            "Via",
            "X-Request-ID",
            "X-Correlation-ID",
            "X-Edge-Region",
            "X-Upstream",
            "X-Envoy-Internal",
            "X-Forwarded-Proto",
            "X-Route",
            "X-Proxy-Hop",
            "X-Cache-Key",
        ];
        while fields.len() < count {
            fields.push(format!(
                "{}: {}",
                names[r.choose(names.len())],
                r.text(2, 45)
            ));
        }
    }
    for i in (1..fields.len()).rev() {
        fields.swap(i, r.choose(i + 1));
    }
    for field in fields {
        wire.push_str(&field);
        wire.push_str("\r\n");
    }
    wire.push_str("\r\n");
    wire
}

fn malformed(r: &mut SplitMix, i: usize, response: bool) -> String {
    let mut wire = head(r, response, false);
    wire.truncate(wire.len() - 2);
    match i % 8 {
        0 => wire.push_str("Bad@Name: a\r\n"),
        1 => wire.push_str(" continued\r\n"),
        2 => wire.push_str("X: bad\rmore\r\n"),
        3 => wire = wire.replacen("HTTP/1.1", "HTTP/1.3", 1),
        4 => wire.push_str(&"X: value\r\n".repeat(61)),
        5 => wire.push_str("X: a\x7fb\r\n"),
        6 => wire.push_str("Space : value\r\n"),
        _ => wire.push_str(": empty name\r\n"),
    }
    wire.push_str("\r\n");
    wire
}

fn record(out: &mut Vec<u8>, response: bool, wire: &[u8]) {
    out.push(response as u8);
    out.extend_from_slice(&(wire.len() as u32).to_le_bytes());
    out.write_all(wire).unwrap();
}

pub fn generate() {
    fs::create_dir_all("heads").unwrap();
    let mut r = SplitMix(0x48545031);
    let mut feed = Vec::new();
    let mut id = 0;
    for (group, row) in [
        "request4",
        "request-browser",
        "response4",
        "response-browser",
        "pipeline",
        "malformed",
    ]
    .iter()
    .enumerate()
    {
        let mut data = Vec::new();
        let mut stream = String::new();
        for i in 0..if group < 4 { 768 } else { 512 } {
            let response = matches!(group, 2 | 3) || (group == 5 && i % 16 >= 8);
            let wire = match group {
                5 => malformed(&mut r, i, response),
                _ => head(
                    &mut r,
                    response,
                    matches!(group, 1 | 3) || (group == 4 && i % 3 == 0),
                ),
            };
            fs::write(format!("heads/{:04}", id), &wire).unwrap();
            id += 1;
            if group < 4 && i % 4 == 0 {
                record(&mut feed, response, wire.as_bytes());
            }
            stream += &wire;
            if group != 4 || i % 8 == 7 {
                record(&mut data, response, stream.as_bytes());
                stream.clear();
            }
        }
        fs::write(format!("{}.bin", row), data).unwrap();
    }
    fs::write("feed.bin", feed).unwrap();
    assert_eq!(id, 4096);
}
