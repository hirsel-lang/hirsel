use std::sync::OnceLock;
use tantivy::collector::TopDocs;
use tantivy::directory::RamDirectory;
use tantivy::query::TermQuery;
use tantivy::schema::{IndexRecordOption, Schema, TextFieldIndexing, TextOptions};
use tantivy::{doc, Index, ReloadPolicy, Searcher, Term};

static TEXT: OnceLock<(Searcher, Vec<TermQuery>)> = OnceLock::new();

#[no_mangle]
pub extern "C" fn build_text(rows: usize) {
    let mut schema = Schema::builder();
    let options = TextFieldIndexing::default().set_index_option(IndexRecordOption::WithFreqs);
    let body = schema.add_text_field("body", TextOptions::default().set_indexing_options(options));
    let mut writer = Index::builder()
        .schema(schema.build())
        .single_segment_index_writer(RamDirectory::create(), 50_000_000)
        .unwrap();
    for key in 0..rows {
        let tf = 1 + key / 4 % 16;
        let text = format!("topic{} ", key % 4).repeat(tf) + &"other ".repeat(16 - tf);
        writer.add_document(doc!(body => text)).unwrap();
    }
    let index = writer.finalize().unwrap();
    let reader = index
        .reader_builder()
        .reload_policy(ReloadPolicy::Manual)
        .try_into()
        .unwrap();
    let terms = (0..4)
        .map(|topic| {
            TermQuery::new(
                Term::from_field_text(body, &format!("topic{topic}")),
                IndexRecordOption::WithFreqs,
            )
        })
        .collect();
    assert!(TEXT.set((reader.searcher(), terms)).is_ok());
}

/// The caller provides space for exactly 100 document IDs.
#[no_mangle]
pub unsafe extern "C" fn lexical(topic: usize, ids: *mut u32) {
    let (searcher, queries) = TEXT.get().unwrap();
    let top = searcher
        .search(&queries[topic], &TopDocs::with_limit(100).order_by_score())
        .unwrap();
    assert_eq!(top.len(), 100);
    for ((_, addr), out) in top
        .into_iter()
        .zip(std::slice::from_raw_parts_mut(ids, 100))
    {
        assert_eq!(addr.segment_ord, 0);
        *out = addr.doc_id;
    }
}
