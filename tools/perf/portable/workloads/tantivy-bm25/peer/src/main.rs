use sha2::{Digest, Sha256};
use std::fs;
use std::time::Instant;
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, Query, TermQuery};
use tantivy::schema::{Field, IndexRecordOption, Schema, TextFieldIndexing, TextOptions};
use tantivy::tokenizer::{TextAnalyzer, WhitespaceTokenizer};
use tantivy::{doc, Index, IndexWriter, ReloadPolicy, Term};

const REPEATS: usize = 10;
const QUERY_REPEATS: usize = 1000;

struct QuerySpec { kind: String, text: String }

fn load(large: bool) -> (Vec<String>, Vec<String>, Vec<QuerySpec>) {
    let mut paths = Vec::new();
    let mut texts = Vec::new();
    for line in fs::read_to_string("docs.tsv").unwrap().lines() {
        let (path, text) = line.split_once('\t').unwrap();
        if large {
            for replica in 0..10u32 {
                paths.push(format!("{path}#{replica}"));
                texts.push(format!("{text} corpus copy replica"));
            }
        } else {
            paths.push(path.to_owned());
            texts.push(text.to_owned());
        }
    }
    let queries = fs::read_to_string("queries.tsv").unwrap().lines().map(|line| {
        let (kind, text) = line.split_once('\t').unwrap();
        QuerySpec { kind: kind.to_owned(), text: text.to_owned() }
    }).collect();
    (paths, texts, queries)
}

fn query(index: &Index, field: Field, q: &QuerySpec) -> Box<dyn Query> {
    let clauses = q.text.split_whitespace().map(|word| {
        let term = Term::from_field_text(field, word);
        let query: Box<dyn Query> = Box::new(TermQuery::new(term, IndexRecordOption::WithFreqs));
        let occur = if q.kind == "AND" { Occur::Must } else { Occur::Should };
        (occur, query)
    }).collect::<Vec<_>>();
    Box::new(BooleanQuery::new(clauses))
}

fn append_u32(h: &mut Sha256, n: u32) { h.update(n.to_le_bytes()); }
fn append_u64(h: &mut Sha256, n: u64) { h.update(n.to_le_bytes()); }
fn append_result(h: &mut Sha256, q: &QuerySpec, hits: &[(f32, u32)]) {
    h.update(q.kind.as_bytes()); h.update([0]); h.update(q.text.as_bytes()); h.update([0]);
    for (score, doc) in hits {
        append_u64(h, *doc as u64);
        append_u64(h, 0);
        append_u32(h, score.to_bits());
    }
    h.update([255]);
}

fn main() {
    let large = std::env::args().nth(1).as_deref() == Some("large");
    let mode = std::env::args().nth(2);
    let (paths, texts, queries) = load(large);
    let mut schema_builder = Schema::builder();
    let mut indexing = TextFieldIndexing::default();
    indexing = indexing.set_tokenizer("ws").set_index_option(IndexRecordOption::WithFreqs);
    let options = TextOptions::default().set_indexing_options(indexing);
    let body = schema_builder.add_text_field("body", options);
    let path_field = schema_builder.add_text_field("path", TextOptions::default().set_stored());
    let schema = schema_builder.build();
    let index = Index::create_in_ram(schema);
    index.tokenizers().register("ws", TextAnalyzer::builder(WhitespaceTokenizer::default()).build());
    let mut writer: IndexWriter = index.writer_with_num_threads(1, 50_000_000).unwrap();
    let began = Instant::now();
    for (path, text) in paths.iter().zip(texts.iter()) {
        writer.add_document(doc!(body => text.as_str(), path_field => path.as_str())).unwrap();
    }
    let build_ns = began.elapsed().as_nanos() as u64;
    writer.commit().unwrap();
    drop(writer);
    let reader = index.reader_builder().reload_policy(ReloadPolicy::Manual).try_into().unwrap();
    reader.reload().unwrap();
    let searcher = reader.searcher();
    let query_began = Instant::now();
    let mut sink = 0u64;
    let query_repeats = if mode.as_deref() == Some("query") { QUERY_REPEATS } else { REPEATS };
    for _ in 0..query_repeats {
        for q in &queries {
            let hits = searcher.search(&*query(&index, body, q), &TopDocs::with_limit(20).order_by_score()).unwrap();
            sink += hits.len() as u64;
        }
    }
    let query_ns = query_began.elapsed().as_nanos() as u64;
    let mut digest = Sha256::new();
    for path in &paths { digest.update(path.as_bytes()); digest.update([0]); }
    let mut qdigests = Vec::new();
    let mut first_debug = String::new();
    for (qi, q) in queries.iter().enumerate() {
        let hits = searcher.search(&*query(&index, body, q), &TopDocs::with_limit(texts.len()).order_by_score()).unwrap();
        let hits = hits.into_iter().map(|(score, addr)| (score, addr.doc_id)).collect::<Vec<_>>();
        if qi == 89 { first_debug = hits.iter().map(|(score, doc)| format!("{}:{:08x},", doc, score.to_bits())).collect(); }
        let mut one = Sha256::new();
        append_result(&mut one, q, &hits);
        qdigests.push(format!("{:x}", one.finalize()));
        append_result(&mut digest, q, &hits);
    }
    if !large {
        for word in ["providers", "too", "counted"] {
            let tq = TermQuery::new(Term::from_field_text(body, word), IndexRecordOption::WithFreqs);
            let hs = searcher.search(&tq, &TopDocs::with_limit(texts.len()).order_by_score()).unwrap();
            for (score, addr) in hs { if addr.doc_id == 79 { eprintln!("term {} score {:08x} {}", word, score.to_bits(), score); } }
        }
    }
    let digest = format!("{:x}", digest.finalize());
    println!("{{\"docs\":{},\"queries\":{},\"build_ns\":{},\"query_ns\":{},\"sink\":{},\"digest\":\"{}\",\"qdigests\":\"{}\",\"first\":\"{}\"}}", texts.len(), queries.len(), build_ns, query_ns, sink, digest, qdigests.join(","), first_debug);
}
