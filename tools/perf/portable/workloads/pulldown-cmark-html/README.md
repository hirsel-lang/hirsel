# pulldown-cmark-html portable workload

This workload measures GitHub-Flavored Markdown parsing with `markdown.each_event`
and HTML rendering with `markdown.html` against `pulldown-cmark 0.13.0`, pinned at
`f17d98ae9e7ef9c3be601fcb1c9fbd536d3cb873`. Both engines enable tables, footnotes,
strikethrough, and task lists. Fixture files are the 48 frozen adversarial parity
documents from `hirsel-markdown` commit `efe5e16d810253cf5243b01cb4b58923009bae9e`.

The package archive is built from that commit. Its SHA-256 is
`c6bd2a1f016e13cdd314457b91e731d0d620c742f72cc3d433aeea5b22d9f55f`.
The fixture list is `fixtures/docs.lst`. Each document has the upstream SHA-256
listed in `fixtures.sha256`, which was generated from the checked-in bytes.

The `parse` row times the event walk and reports a digest of the preloaded event
inputs. The `html` row times GFM HTML rendering and reports a digest of the
rendered byte stream. Both rows report `docs`, `units`, `parse_ns`, `html_ns`,
`events`, `content`, and `digest` so the schema checks compare the engines before
ratios. The last argument repeats the timed work, and `units` counts documents
times rounds. The digest covers one round.
