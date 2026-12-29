use super::*;

pub fn generate() {
    let mut seed = 0x54524143u64;
    let mut next = || {
        seed = seed.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = seed;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    };
    let mut headers = Vec::new();
    for i in 0..65536 {
        let trace = format!("{:016x}{:016x}", next(), next());
        let span = format!("{:016x}", next());
        let flags = next() & 1;
        let mut state = format!("acme={:x},7@sys={:x},edge=west", next(), next());
        let mut parent = format!("00-{trace}-{span}-{flags:02x}");
        let mut tag = "common";
        match i % 16 {
            0 => parent.replace_range(..2, "ff"),
            1 => parent.replace_range(3..35, &"0".repeat(32)),
            2 => parent.replace_range(36..52, &"0".repeat(16)),
            3 => parent.replace_range(3..4, "g"),
            4 => {
                parent.remove(3);
                tag = "short";
            }
            5 => {
                state.push_str(",acme=again");
                tag = "duplicate";
            }
            6 => parent.push_str("-extension"),
            7 => parent = format!("cc-{}-extra", &parent[3..]),
            8 => state.push_str(",BAD=key"),
            _ => {}
        }
        writeln!(headers, "{tag}|{parent}|{state}").unwrap();
    }
    fs::write("headers", headers).unwrap();
    let mut spans = Vec::new();
    let mut frames = Vec::new();
    for id in 1..=EVENTS {
        let word = next();
        spans.extend_from_slice(&word.to_le_bytes());
        writeln!(
            frames,
            "{{\"span_id\":\"{id:016x}\",\"data\":\"{word:016x}\"}}"
        )
        .unwrap();
    }
    assert_eq!(frames.len(), FRAME * EVENTS);
    fs::write("spans", spans).unwrap();
    fs::write("frames", frames).unwrap();
}

#[derive(Default)]
struct Headers {
    parent: String,
    state: String,
}
impl Extractor for Headers {
    fn get(&self, key: &str) -> Option<&str> {
        match key {
            "traceparent" => Some(&self.parent),
            "tracestate" => Some(&self.state),
            _ => None,
        }
    }
    fn keys(&self) -> Vec<&str> {
        vec!["traceparent", "tracestate"]
    }
}
impl Injector for Headers {
    fn set(&mut self, key: &str, value: String) {
        match key {
            "traceparent" => self.parent = value,
            "tracestate" => self.state = value,
            _ => panic!("unexpected field"),
        }
    }
}

pub fn headers(w: &Window, all: bool) -> (u128, Vec<u8>) {
    let text = fs::read_to_string("headers").unwrap();
    let batch: Vec<_> = text
        .lines()
        .filter_map(|line| {
            let (tag, fields) = line.split_once('|').unwrap();
            let (parent, state) = fields.split_once('|').unwrap();
            (all || tag == "common").then(|| {
                (
                    tag,
                    Headers {
                        parent: parent.into(),
                        state: state.into(),
                    },
                )
            })
        })
        .collect();
    let propagator = TraceContextPropagator::new();
    let empty = Context::new();
    let mut answers = Vec::with_capacity(batch.len());
    let (ns, ()) = w.run(|| {
        for (_, fields) in &batch {
            let context = propagator.extract_with_context(&empty, fields);
            let mut encoded = Headers::default();
            propagator.inject_context(&context, &mut encoded);
            let span = context.span();
            let sc = span.span_context();
            answers.push((sc.trace_id(), sc.span_id(), sc.trace_flags(), encoded));
        }
    });
    let mut out = Vec::new();
    for ((tag, input), (trace, span, flags, encoded)) in batch.iter().zip(answers) {
        if *tag == "short" {
            assert!(!encoded.parent.is_empty(), "revisit short ID exception");
        }
        if encoded.parent.is_empty() || *tag == "short" {
            out.extend_from_slice(b"!\n");
            continue;
        }
        if *tag == "duplicate" {
            assert_eq!(
                encoded.state, input.state,
                "revisit duplicate key exception"
            );
        }
        out.extend_from_slice(&trace.to_bytes());
        out.extend_from_slice(&span.to_bytes());
        out.push(flags.to_u8());
        out.extend_from_slice(encoded.parent.as_bytes());
        out.push(b' ');
        out.extend_from_slice(if encoded.state.is_empty() || *tag == "duplicate" {
            b"!"
        } else {
            encoded.state.as_bytes()
        });
        out.push(b'\n');
    }
    (ns, out)
}
