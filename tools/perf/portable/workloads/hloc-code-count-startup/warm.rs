use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use tokei::{Config, Languages};

#[derive(Default, serde::Serialize)]
struct Counts {
    files: usize,
    code: usize,
    comments: usize,
    blanks: usize,
    lines: usize,
}

fn main() -> io::Result<()> {
    let path = std::env::args_os().nth(1).unwrap();
    let config = Config {
        no_ignore: Some(true),
        ..Config::default()
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .use_current_thread()
        .build_global()
        .unwrap();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while input.read(&mut [0])? != 0 {
        let mut languages = Languages::new();
        languages.get_statistics(std::slice::from_ref(&path), &[], &config);
        let mut rows = BTreeMap::new();
        let mut total = Counts::default();
        for (kind, lang) in &languages {
            assert!(!lang.inaccurate && lang.children.is_empty());
            let files = lang.reports.len();
            total.files += files;
            total.code += lang.code;
            total.comments += lang.comments;
            total.blanks += lang.blanks;
            total.lines += lang.lines();
            rows.insert(
                kind.name(),
                Counts {
                    files,
                    code: lang.code,
                    comments: lang.comments,
                    blanks: lang.blanks,
                    lines: lang.lines(),
                },
            );
        }
        rows.insert("Total", total);
        serde_json::to_writer(&mut output, &rows)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}
