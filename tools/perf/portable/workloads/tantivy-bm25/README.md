# `tantivy-bm25`

The in-memory full-text index of `hirsel.ai/search` against Tantivy 0.27.0 at
commit `67889269cae67063c372bc236b102d632a021568`. Both index the same pages in
three fields, title, headings and body, with boosts 4, 2 and 1, and answer the
same queries with the best 20 pages.

`package/search.hpkg` is `hirsel.ai/search` packed from commit
`fa75e7ab5548fe7138eefcdc0767b85136527db6`.

## Equal results

Setup runs `check` with both engines and compares the two files byte for byte,
so no row runs after a difference. A file holds, for every query:

- the best 20 pages in order, each with its stored path and the 32 bits of its
  `f32` score
- a digest of all pages that match, in order, with their score bits

The queries are 128 of one to three words, 16 that require every word, 16 that
accept any word, 32 that mix a required, an optional and an excluded word, and
each word of the corpus alone. A row then compares a digest of its timed answers.

## Equal work

- Both start from the same texts in memory and end with an index that answers
  queries. Tantivy's time includes `finalize` and opening the reader and searcher.
- Tantivy writes one segment to a `RamDirectory` with one thread, 50 MB of
  writer memory, frequencies without positions, and an uncompressed document
  store that holds only the path. Our side keeps the paths in a list, and fills
  it within the time.
- Tantivy's documents are cloned and its queries parsed before the time starts.
  Ours include reading the query's text.
- One thread each. The peer is built with `target-cpu=x86-64-v3` and
  `opt-level=3`, ours with `hirsel build`.

A row counts one unit per page built or query answered.

## Corpora

`fixtures/docs.tsv` holds every tenth Markdown page of the public
`hirsel-lang/hirsel-site` at `fb531ec9f387f4701c9ea9902756fe304daeddfa`, 21 of
210. A line is a path, title, headings and body between tabs. Setup draws the
queries from it, and makes 20,000 pages whose fields are runs of consecutive
words from the same field of the sample.

For the whole site, and 100,000 pages made from it, run the bundle with
`--prepare`, then this in its `work/runs/tantivy-bm25`:

```sh
git clone https://github.com/hirsel-lang/hirsel-site site
git -C site checkout fb531ec9f387f4701c9ea9902756fe304daeddfa
git -C site ls-files '*.md' > site.list
./ours prepare site site.list site.tsv
./ours queries site.tsv queries.tsv
./ours make site.tsv 100000 made.tsv
for corpus in site made; do
    ./ours check $corpus.tsv queries.tsv $corpus.ours
    ./tantivy check $corpus.tsv queries.tsv $corpus.tantivy
    cmp $corpus.ours $corpus.tantivy
done
```

| File | SHA-256 |
|---|---|
| `site.tsv` | `13ec77492b62c249ba14f12f4d724f2101c18c45a1f0b00c51d0eadf478ace27` |
| `queries.tsv` | `f606fce2d9fba7d68f92f916a5324e73c491b8970ae4bbf70be490e4c88b34ab` |
| `made.tsv` | `94355c452fda4f018d5ee30b1879ec7b162553cbecc3bc97bbc8470b1a7b27f6` |

`build` and `query` take the pages, the queries and a number of passes.
