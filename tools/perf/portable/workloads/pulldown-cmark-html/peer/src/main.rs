use pulldown_cmark::{html, Event, Options, Parser};
use sha2::{Digest, Sha256};
use std::fs;
use std::time::Instant;

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}
fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "parse".into());
    let rounds: usize = std::env::args().nth(2).map_or(1, |n| n.parse().unwrap());
    let names = fs::read_to_string("docs.lst").unwrap();
    let docs: Vec<String> = names.lines().map(|n| fs::read_to_string(format!("docs/{n}")).unwrap()).collect();
    let mut packed = Vec::new();
    for doc in &docs { packed.extend_from_slice(doc.as_bytes()); packed.push(0); }
    let started = Instant::now();
    let mut raw_events = 0u64;
    let mut events = 0u64;
    let mut content = 0u64;
    let mut html_all = String::new();
    if mode == "parse" {
        for doc in (0..rounds).flat_map(|_| &docs) {
            // Coalesce adjacent decoded text and the pieces of an HTML
            // block exactly as in the markdown parity trace.
            let mut in_text = false;
            for event in Parser::new_ext(doc, options()) {
                raw_events += 1;
                match event {
                    Event::Text(s) | Event::Html(s) => {
                        if !s.is_empty() {
                            events += u64::from(!in_text);
                            content += s.len() as u64;
                            in_text = true;
                        }
                        continue;
                    }
                    Event::Code(s) | Event::InlineHtml(s) | Event::FootnoteReference(s) => {
                        content += s.len() as u64;
                    }
                    _ => {}
                }
                in_text = false;
                events += 1;
            }
        }
    } else {
        for _ in 0..rounds {
            html_all.clear();
            for doc in &docs { html::push_html(&mut html_all, Parser::new_ext(doc, options())); }
        }
    }
    let ns = started.elapsed().as_nanos() as u64;
    let hash = if mode == "parse" { digest(&packed) } else { digest(html_all.as_bytes()) };
    println!("{{\"docs\":{},\"units\":{},\"parse_ns\":{},\"html_ns\":{},\"raw_events\":{},\"events\":{},\"content\":{},\"digest\":\"{}\"}}", docs.len(), rounds * docs.len(), if mode == "parse" { ns } else { 0 }, if mode == "html" { ns } else { 0 }, raw_events, events, content, hash);
}
