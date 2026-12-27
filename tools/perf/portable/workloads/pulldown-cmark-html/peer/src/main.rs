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
    let mut events = 0u64;
    let mut content = 0u64;
    let mut html_all = String::new();
    if mode == "parse" {
        for doc in (0..rounds).flat_map(|_| &docs) {
            for event in Parser::new_ext(doc, options()) {
                events += 1;
                content += match event { Event::Text(s) | Event::Code(s) | Event::Html(s) | Event::InlineHtml(s) => s.len() as u64, _ => 0 };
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
    println!("{{\"docs\":{},\"units\":{},\"parse_ns\":{},\"html_ns\":{},\"events\":{},\"content\":{},\"digest\":\"{}\"}}", docs.len(), rounds * docs.len(), if mode == "parse" { ns } else { 0 }, if mode == "html" { ns } else { 0 }, events, content, hash);
}
