use std::collections::BTreeSet;
use std::error::Error;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write as _};
use std::path::Path;
use std::time::Instant;

use tantivy::collector::TopDocs;
use tantivy::directory::RamDirectory;
use tantivy::query::{Query, QueryParser};
use tantivy::schema::{
    Field, IndexRecordOption, Schema, TextFieldIndexing, TextOptions, Value, STORED,
};
use tantivy::store::Compressor;
use tantivy::{DocAddress, Index, IndexSettings, ReloadPolicy, Searcher, TantivyDocument};

type Fallible<T> = Result<T, Box<dyn Error>>;

const HITS: usize = 20;
const TERM_BYTES: usize = 39;
const MEMORY: usize = 50_000_000;

struct Fields {
    schema: Schema,
    path: Field,
    texts: [Field; 3],
}

fn fields() -> Fields {
    let mut builder = Schema::builder();
    let text = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer("default")
            .set_index_option(IndexRecordOption::WithFreqs),
    );
    let texts = ["title", "headings", "body"].map(|name| builder.add_text_field(name, text.clone()));
    let path = builder.add_text_field("path", STORED);
    Fields { schema: builder.build(), path, texts }
}

struct Ask {
    kind: String,
    text: String,
}

fn load_docs(path: &str) -> Fallible<Vec<[String; 4]>> {
    fs::read_to_string(path)?
        .lines()
        .map(|line| {
            let row: Vec<String> = line.split('\t').map(str::to_owned).collect();
            row.try_into().map_err(|_| "a document needs a path and three fields".into())
        })
        .collect()
}

fn load_asks(path: &str) -> Fallible<Vec<Ask>> {
    fs::read_to_string(path)?
        .lines()
        .map(|line| {
            let (kind, text) = line.split_once('\t').ok_or("a query needs a kind and a text")?;
            Ok(Ask { kind: kind.to_owned(), text: text.to_owned() })
        })
        .collect()
}

fn documents(fields: &Fields, docs: &[[String; 4]]) -> Vec<TantivyDocument> {
    docs.iter()
        .map(|row| {
            let mut doc = TantivyDocument::default();
            for (field, text) in fields.texts.iter().zip(&row[1..]) {
                doc.add_text(*field, text);
            }
            doc.add_text(fields.path, &row[0]);
            doc
        })
        .collect()
}

fn build(fields: &Fields, docs: Vec<TantivyDocument>) -> Fallible<(Index, Searcher)> {
    let settings = IndexSettings {
        docstore_compression: Compressor::None,
        docstore_compress_dedicated_thread: false,
        ..IndexSettings::default()
    };
    let mut writer = Index::builder()
        .schema(fields.schema.clone())
        .settings(settings)
        .single_segment_index_writer(RamDirectory::create(), MEMORY)?;
    for doc in docs {
        writer.add_document(doc)?;
    }
    let index = writer.finalize()?;
    let reader = index.reader_builder().reload_policy(ReloadPolicy::Manual).try_into()?;
    Ok((index, reader.searcher()))
}

fn parser(fields: &Fields, index: &Index) -> QueryParser {
    let mut parser = QueryParser::for_index(index, fields.texts.to_vec());
    parser.set_field_boost(fields.texts[0], 4.0);
    parser.set_field_boost(fields.texts[1], 2.0);
    parser
}

fn parse(parser: &QueryParser, ask: &Ask) -> Fallible<Box<dyn Query>> {
    let text = match ask.kind.as_str() {
        "all" => ask.text.replace(' ', " AND "),
        "any" => ask.text.replace(' ', " OR "),
        _ => ask.text.clone(),
    };
    Ok(parser.parse_query(&text)?)
}

fn best(searcher: &Searcher, query: &dyn Query, limit: usize) -> Fallible<Vec<(f32, DocAddress)>> {
    Ok(searcher.search(query, &TopDocs::with_limit(limit).order_by_score())?)
}

fn fold(sum: &mut u64, x: u64) {
    *sum = (*sum ^ x).wrapping_mul(1099511628211);
}

fn digest(hits: &[(f32, DocAddress)]) -> u64 {
    let mut sum = 14695981039346656037;
    for (score, at) in hits {
        fold(&mut sum, at.doc_id as u64);
        fold(&mut sum, score.to_bits() as u64);
    }
    sum
}

fn report(fields: &Fields, rows: &[[String; 4]], asks: &[Ask]) -> Fallible<String> {
    let (index, searcher) = build(fields, documents(fields, rows))?;
    let parser = parser(fields, &index);
    let mut out = String::new();
    for ask in asks {
        let query = parse(&parser, ask)?;
        let all = best(&searcher, &*query, rows.len())?;
        writeln!(out, "{}\t{}\t{}\t{}", ask.kind, ask.text, all.len(), digest(&all))?;
        for (score, at) in best(&searcher, &*query, HITS)? {
            let doc: TantivyDocument = searcher.doc(at)?;
            let path = doc.get_first(fields.path).and_then(|v| v.as_str()).ok_or("no path")?;
            writeln!(out, "\t{}\t{}\t{}", at.doc_id, score.to_bits(), path)?;
        }
    }
    let mut words = BTreeSet::new();
    for field in fields.texts {
        let inverted = searcher.segment_reader(0).inverted_index(field)?;
        let mut terms = inverted.terms().stream()?;
        while terms.advance() {
            words.insert(String::from_utf8(terms.key().to_vec())?);
        }
    }
    for word in words {
        if word.len() > TERM_BYTES {
            return Err("a word is longer than the analyzer keeps".into());
        }
        let query = parser.parse_query(&word)?;
        let all = best(&searcher, &*query, rows.len())?;
        let top = best(&searcher, &*query, HITS)?;
        writeln!(out, "{}\t{}\t{}\t{}", word, all.len(), digest(&all), digest(&top))?;
    }
    Ok(out)
}

fn perf_toggle(sample: Option<&Path>, command: &str) -> Fallible<()> {
    let Some(dir) = sample else { return Ok(()) };
    File::options().write(true).open(dir.join("perf.ctl"))?.write_all(command.as_bytes())?;
    let mut ack = [0u8; 5];
    File::open(dir.join("perf.ack"))?.read_exact(&mut ack)?;
    if &ack != b"ack\n\0" {
        return Err("perf did not acknowledge".into());
    }
    Ok(())
}

fn timed(args: &[String], building: bool) -> Fallible<()> {
    let fields = fields();
    let rows = load_docs(&args[1])?;
    let mut asks = load_asks(&args[2])?;
    asks.retain(|ask| ask.kind != "mixed");
    let passes: usize = args[3].parse()?;
    let sample = args.get(4).map(Path::new).filter(|dir| dir.join("perf.ctl").exists());
    let docs = documents(&fields, &rows);
    let (index, mut searcher) = build(&fields, docs.clone())?;
    let parser = parser(&fields, &index);
    let queries = asks.iter().map(|ask| parse(&parser, ask)).collect::<Fallible<Vec<_>>>()?;
    let mut ns = 0;
    let mut sum = 0u64;
    if building {
        let mut last = None;
        for _ in 0..passes {
            let docs = docs.clone();
            perf_toggle(sample, "enable\n")?;
            let start = Instant::now();
            let next = build(&fields, docs)?;
            ns += start.elapsed().as_nanos() as u64;
            perf_toggle(sample, "disable\n")?;
            last = Some(next);
        }
        if let Some((_, next)) = last {
            searcher = next;
        }
        for query in &queries {
            fold(&mut sum, digest(&best(&searcher, &**query, HITS)?));
        }
    } else {
        for query in &queries {
            fold(&mut sum, digest(&best(&searcher, &**query, HITS)?));
        }
        sum = 0;
        perf_toggle(sample, "enable\n")?;
        let start = Instant::now();
        for _ in 0..passes {
            for query in &queries {
                fold(&mut sum, digest(&best(&searcher, &**query, HITS)?));
            }
        }
        ns = start.elapsed().as_nanos() as u64;
        perf_toggle(sample, "disable\n")?;
    }
    let units = passes * if building { rows.len() } else { asks.len() };
    println!(
        "{{\"docs\":{},\"queries\":{},\"units\":{},\"kernel_ns\":{},\"digest\":\"{}\"}}",
        rows.len(),
        asks.len(),
        units,
        ns,
        sum
    );
    Ok(())
}

fn main() -> Fallible<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check") if args.len() == 4 => {
            let text = report(&fields(), &load_docs(&args[1])?, &load_asks(&args[2])?)?;
            Ok(fs::write(&args[3], text)?)
        }
        Some("build") if args.len() >= 4 => timed(&args, true),
        Some("query") if args.len() >= 4 => timed(&args, false),
        _ => Err("check, build or query".into()),
    }
}
