use clap::{value_parser, Arg, ArgAction, ArgMatches, Command};

pub const VERSION_TEXT: &str = "htool 1.4.2\n";

pub fn build_command() -> Command {
    let search = Command::new("search")
        .about("Search files for patterns")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("ignore_case")
                .long("ignore-case")
                .short('i')
                .action(ArgAction::SetTrue)
                .help("Case-insensitive search"),
        )
        .arg(
            Arg::new("fixed_strings")
                .long("fixed-strings")
                .short('F')
                .action(ArgAction::SetTrue)
                .help("Treat pattern as literal text"),
        )
        .arg(
            Arg::new("line_number")
                .long("line-number")
                .short('n')
                .action(ArgAction::SetTrue)
                .help("Print line numbers"),
        )
        .arg(
            Arg::new("max_count")
                .long("max-count")
                .short('m')
                .value_name("COUNT")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .default_value("100")
                .help("Stop after count"),
        )
        .arg(
            Arg::new("glob")
                .long("glob")
                .short('g')
                .value_name("GLOB")
                .action(ArgAction::Append)
                .help("Include or exclude paths"),
        )
        .arg(
            Arg::new("pattern")
                .value_name("PATTERN")
                .required(true)
                .help("Pattern to search for"),
        )
        .arg(
            Arg::new("paths")
                .value_name("PATHS")
                .num_args(0..)
                .help("Paths to search"),
        );

    let query = Command::new("query")
        .about("Evaluate structured queries")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("raw_output")
                .long("raw-output")
                .short('r')
                .action(ArgAction::SetTrue)
                .help("Write raw strings"),
        )
        .arg(
            Arg::new("compact_output")
                .long("compact-output")
                .short('C')
                .action(ArgAction::SetTrue)
                .help("Emit compact single-line JSON"),
        )
        .arg(
            Arg::new("arg")
                .long("arg")
                .short('a')
                .value_name("KV")
                .action(ArgAction::Append)
                .help("Bind query variable"),
        )
        .arg(
            Arg::new("depth")
                .long("depth")
                .short('d')
                .value_name("N")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .env("HTOOL_DEPTH")
                .default_value("32")
                .help("Maximum recursion depth"),
        )
        .arg(
            Arg::new("expr")
                .value_name("EXPR")
                .required(true)
                .help("Query expression"),
        )
        .arg(
            Arg::new("files")
                .value_name("FILES")
                .num_args(0..)
                .help("Input files"),
        );

    let fmt = Command::new("fmt")
        .about("Format source and data files")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("check")
                .long("check")
                .action(ArgAction::SetTrue)
                .help("Check formatting without writing"),
        )
        .arg(
            Arg::new("width")
                .long("width")
                .short('w')
                .value_name("COLS")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .default_value("100")
                .help("Target line width"),
        )
        .arg(
            Arg::new("indent")
                .long("indent")
                .value_name("SPACES")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .default_value("2")
                .help("Indentation width"),
        )
        .arg(
            Arg::new("files")
                .value_name("FILES")
                .num_args(0..)
                .help("Files to format"),
        );

    let lint = Command::new("lint")
        .about("Check files against lint rules")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("fix")
                .long("fix")
                .action(ArgAction::SetTrue)
                .help("Apply safe automatic fixes"),
        )
        .arg(
            Arg::new("deny")
                .long("deny")
                .short('D')
                .value_name("RULE")
                .action(ArgAction::Append)
                .help("Deny lint rule"),
        )
        .arg(
            Arg::new("allow")
                .long("allow")
                .short('A')
                .value_name("RULE")
                .action(ArgAction::Append)
                .help("Allow lint rule"),
        )
        .arg(
            Arg::new("level")
                .long("level")
                .value_name("LEVEL")
                .value_parser(["warn", "error", "all"])
                .default_value("warn")
                .help("Minimum diagnostic level"),
        )
        .arg(
            Arg::new("paths")
                .value_name("PATHS")
                .num_args(0..)
                .help("Paths to lint"),
        );

    let pack = Command::new("pack")
        .about("Build release archives")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .value_name("FILE")
                .env("HTOOL_OUTPUT")
                .help("Output archive path"),
        )
        .arg(
            Arg::new("compress")
                .long("compress")
                .short('z')
                .value_name("ALG")
                .value_parser(["none", "gzip", "zstd"])
                .default_value("zstd")
                .help("Compression algorithm"),
        )
        .arg(
            Arg::new("strip")
                .long("strip")
                .action(ArgAction::SetTrue)
                .help("Strip debug symbols"),
        )
        .arg(
            Arg::new("exclude")
                .long("exclude")
                .short('x')
                .value_name("PAT")
                .action(ArgAction::Append)
                .help("Exclude glob pattern"),
        )
        .arg(
            Arg::new("input")
                .value_name("INPUT")
                .required(true)
                .help("Input directory or file"),
        );

    let index_build = Command::new("build")
        .about("Build an index from sources")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("incremental")
                .long("incremental")
                .action(ArgAction::SetTrue)
                .help("Update existing index incrementally"),
        )
        .arg(
            Arg::new("shard_size")
                .long("shard-size")
                .value_name("BYTES")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .default_value("65536")
                .help("Target shard size in bytes"),
        )
        .arg(
            Arg::new("tokenizer")
                .long("tokenizer")
                .value_name("KIND")
                .value_parser(["ascii", "unicode", "code"])
                .default_value("unicode")
                .help("Tokenizer profile"),
        )
        .arg(
            Arg::new("sources")
                .value_name("SOURCES")
                .num_args(0..)
                .help("Source paths"),
        );

    let index_verify = Command::new("verify")
        .about("Verify index integrity")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("deep")
                .long("deep")
                .action(ArgAction::SetTrue)
                .help("Verify every block checksum"),
        )
        .arg(
            Arg::new("repair")
                .long("repair")
                .action(ArgAction::SetTrue)
                .help("Repair corrupt segments"),
        );

    let index = Command::new("index")
        .about("Manage local lookup indexes")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("index_dir")
                .long("index-dir")
                .short('I')
                .value_name("DIR")
                .env("HTOOL_INDEX_DIR")
                .default_value(".index")
                .global(true)
                .help("Index directory"),
        )
        .subcommand(index_build)
        .subcommand(index_verify);

    let cache_prune = Command::new("prune")
        .about("Prune stale cache entries")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("max_age")
                .long("max-age")
                .value_name("SECS")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .default_value("86400")
                .help("Maximum entry age in seconds"),
        )
        .arg(
            Arg::new("dry_run")
                .long("dry-run")
                .short('n')
                .action(ArgAction::SetTrue)
                .help("Report entries without deleting"),
        );

    let cache_inspect = Command::new("inspect")
        .about("Inspect a cache entry")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("show_meta")
                .long("show-meta")
                .action(ArgAction::SetTrue)
                .help("Print entry metadata"),
        )
        .arg(
            Arg::new("hash")
                .long("hash")
                .value_name("ALG")
                .value_parser(["sha256", "blake3"])
                .default_value("sha256")
                .help("Digest algorithm"),
        )
        .arg(
            Arg::new("key")
                .value_name("KEY")
                .required(true)
                .help("Cache entry key"),
        );

    let cache = Command::new("cache")
        .about("Manage local cache entries")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("cache_dir")
                .long("cache-dir")
                .value_name("DIR")
                .env("HTOOL_CACHE_DIR")
                .default_value(".cache")
                .global(true)
                .help("Cache directory"),
        )
        .subcommand(cache_prune)
        .subcommand(cache_inspect);

    let status = Command::new("status")
        .about("Print workspace summary")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("short")
                .long("short")
                .action(ArgAction::SetTrue)
                .help("Print concise single-line summary"),
        );

    Command::new("htool")
        .version("1.4.2")
        .about("Native workspace utility suite")
        .disable_help_subcommand(true)
        .arg(
            Arg::new("verbose")
                .long("verbose")
                .short('v')
                .action(ArgAction::Count)
                .global(true)
                .help("Increase output verbosity"),
        )
        .arg(
            Arg::new("quiet")
                .long("quiet")
                .short('q')
                .action(ArgAction::SetTrue)
                .global(true)
                .help("Suppress diagnostic output"),
        )
        .arg(
            Arg::new("color")
                .long("color")
                .value_name("MODE")
                .value_parser(["auto", "always", "never"])
                .env("HTOOL_COLOR")
                .default_value("auto")
                .global(true)
                .help("Control terminal color output"),
        )
        .arg(
            Arg::new("format")
                .long("format")
                .short('f')
                .value_name("FMT")
                .value_parser(["json", "text", "compact"])
                .env("HTOOL_FORMAT")
                .default_value("json")
                .global(true)
                .help("Select output format"),
        )
        .arg(
            Arg::new("config")
                .long("config")
                .short('c')
                .value_name("PATH")
                .env("HTOOL_CONFIG")
                .global(true)
                .help("Configuration file path"),
        )
        .arg(
            Arg::new("jobs")
                .long("jobs")
                .short('j')
                .value_name("N")
                .value_parser(value_parser!(i64))
                .allow_negative_numbers(true)
                .env("HTOOL_JOBS")
                .default_value("4")
                .global(true)
                .help("Maximum worker count"),
        )
        .arg(
            Arg::new("tag")
                .long("tag")
                .short('t')
                .value_name("TAG")
                .action(ArgAction::Append)
                .global(true)
                .help("Filter or annotate by tag"),
        )
        .arg(
            Arg::new("strict")
                .long("strict")
                .short('s')
                .action(ArgAction::SetTrue)
                .global(true)
                .help("Enable strict checking"),
        )
        .subcommand(search)
        .subcommand(query)
        .subcommand(fmt)
        .subcommand(lint)
        .subcommand(pack)
        .subcommand(index)
        .subcommand(cache)
        .subcommand(status)
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    let bytes = s.as_bytes();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            _ => continue,
        };
        if i > start {
            out.push_str(&s[start..i]);
        }
        out.push_str(esc);
        start = i + 1;
    }
    if start < bytes.len() {
        out.push_str(&s[start..]);
    }
    out.push('"');
}

fn push_json_opt_str(out: &mut String, v: Option<&String>) {
    match v {
        Some(s) => push_json_str(out, s),
        None => out.push_str("null"),
    }
}

fn push_json_many(out: &mut String, m: &ArgMatches, id: &str) {
    out.push('[');
    if let Some(vals) = m.get_many::<String>(id) {
        for (i, v) in vals.enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(out, v);
        }
    }
    out.push(']');
}

fn push_bool(out: &mut String, v: bool) {
    out.push_str(if v { "true" } else { "false" });
}

fn push_common_flags(out: &mut String, root: &ArgMatches) {
    use std::fmt::Write;
    out.push_str("\"color\":");
    push_json_str(out, root.get_one::<String>("color").unwrap());
    out.push_str(",\"config\":");
    push_json_opt_str(out, root.get_one::<String>("config"));
    out.push_str(",\"format\":");
    push_json_str(out, root.get_one::<String>("format").unwrap());
    let _ = write!(out, ",\"jobs\":{}", root.get_one::<i64>("jobs").unwrap());
    out.push_str(",\"quiet\":");
    push_bool(out, root.get_flag("quiet"));
    out.push_str(",\"strict\":");
    push_bool(out, root.get_flag("strict"));
    out.push_str(",\"tags\":");
    push_json_many(out, root, "tag");
    let _ = write!(out, ",\"verbose\":{}", root.get_count("verbose"));
}

pub fn format_dispatch(m: &ArgMatches) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(256);
    match m.subcommand() {
        None => {
            out.push_str("{\"cmd\":\"\",\"flags\":{");
            push_common_flags(&mut out, m);
            out.push_str("},\"pos\":[]}\n");
        }
        Some(("search", sub)) => {
            out.push_str("{\"cmd\":\"search\",\"flags\":{");
            push_common_flags(&mut out, m);
            out.push_str(",\"fixed_strings\":");
            push_bool(&mut out, sub.get_flag("fixed_strings"));
            out.push_str(",\"globs\":");
            push_json_many(&mut out, sub, "glob");
            out.push_str(",\"ignore_case\":");
            push_bool(&mut out, sub.get_flag("ignore_case"));
            out.push_str(",\"line_number\":");
            push_bool(&mut out, sub.get_flag("line_number"));
            let _ = write!(
                out,
                ",\"max_count\":{}",
                sub.get_one::<i64>("max_count").unwrap()
            );
            out.push_str("},\"pos\":[");
            push_json_str(&mut out, sub.get_one::<String>("pattern").unwrap());
            if let Some(paths) = sub.get_many::<String>("paths") {
                for p in paths {
                    out.push(',');
                    push_json_str(&mut out, p);
                }
            }
            out.push_str("]}\n");
        }
        Some(("query", sub)) => {
            out.push_str("{\"cmd\":\"query\",\"flags\":{");
            push_common_flags(&mut out, m);
            out.push_str(",\"args\":");
            push_json_many(&mut out, sub, "arg");
            out.push_str(",\"compact_output\":");
            push_bool(&mut out, sub.get_flag("compact_output"));
            let _ = write!(out, ",\"depth\":{}", sub.get_one::<i64>("depth").unwrap());
            out.push_str(",\"raw_output\":");
            push_bool(&mut out, sub.get_flag("raw_output"));
            out.push_str("},\"pos\":[");
            push_json_str(&mut out, sub.get_one::<String>("expr").unwrap());
            if let Some(files) = sub.get_many::<String>("files") {
                for f in files {
                    out.push(',');
                    push_json_str(&mut out, f);
                }
            }
            out.push_str("]}\n");
        }
        Some(("fmt", sub)) => {
            out.push_str("{\"cmd\":\"fmt\",\"flags\":{");
            push_common_flags(&mut out, m);
            out.push_str(",\"check\":");
            push_bool(&mut out, sub.get_flag("check"));
            let _ = write!(out, ",\"indent\":{}", sub.get_one::<i64>("indent").unwrap());
            let _ = write!(out, ",\"width\":{}", sub.get_one::<i64>("width").unwrap());
            out.push_str("},\"pos\":");
            push_json_many(&mut out, sub, "files");
            out.push_str("}\n");
        }
        Some(("lint", sub)) => {
            out.push_str("{\"cmd\":\"lint\",\"flags\":{");
            push_common_flags(&mut out, m);
            out.push_str(",\"allow\":");
            push_json_many(&mut out, sub, "allow");
            out.push_str(",\"deny\":");
            push_json_many(&mut out, sub, "deny");
            out.push_str(",\"fix\":");
            push_bool(&mut out, sub.get_flag("fix"));
            out.push_str(",\"level\":");
            push_json_str(&mut out, sub.get_one::<String>("level").unwrap());
            out.push_str("},\"pos\":");
            push_json_many(&mut out, sub, "paths");
            out.push_str("}\n");
        }
        Some(("pack", sub)) => {
            out.push_str("{\"cmd\":\"pack\",\"flags\":{");
            push_common_flags(&mut out, m);
            out.push_str(",\"compress\":");
            push_json_str(&mut out, sub.get_one::<String>("compress").unwrap());
            out.push_str(",\"exclude\":");
            push_json_many(&mut out, sub, "exclude");
            out.push_str(",\"output\":");
            push_json_opt_str(&mut out, sub.get_one::<String>("output"));
            out.push_str(",\"strip\":");
            push_bool(&mut out, sub.get_flag("strip"));
            out.push_str("},\"pos\":[");
            push_json_str(&mut out, sub.get_one::<String>("input").unwrap());
            out.push_str("]}\n");
        }
        Some(("index", sub)) => match sub.subcommand() {
            None => {
                out.push_str("{\"cmd\":\"index\",\"flags\":{");
                push_common_flags(&mut out, m);
                out.push_str(",\"index_dir\":");
                push_json_str(&mut out, sub.get_one::<String>("index_dir").unwrap());
                out.push_str("},\"pos\":[]}\n");
            }
            Some(("build", sub2)) => {
                out.push_str("{\"cmd\":\"index/build\",\"flags\":{");
                push_common_flags(&mut out, m);
                out.push_str(",\"incremental\":");
                push_bool(&mut out, sub2.get_flag("incremental"));
                out.push_str(",\"index_dir\":");
                push_json_str(&mut out, sub.get_one::<String>("index_dir").unwrap());
                let _ = write!(
                    out,
                    ",\"shard_size\":{}",
                    sub2.get_one::<i64>("shard_size").unwrap()
                );
                out.push_str(",\"tokenizer\":");
                push_json_str(&mut out, sub2.get_one::<String>("tokenizer").unwrap());
                out.push_str("},\"pos\":");
                push_json_many(&mut out, sub2, "sources");
                out.push_str("}\n");
            }
            Some(("verify", sub2)) => {
                out.push_str("{\"cmd\":\"index/verify\",\"flags\":{");
                push_common_flags(&mut out, m);
                out.push_str(",\"deep\":");
                push_bool(&mut out, sub2.get_flag("deep"));
                out.push_str(",\"index_dir\":");
                push_json_str(&mut out, sub.get_one::<String>("index_dir").unwrap());
                out.push_str(",\"repair\":");
                push_bool(&mut out, sub2.get_flag("repair"));
                out.push_str("},\"pos\":[]}\n");
            }
            _ => unreachable!(),
        },
        Some(("cache", sub)) => match sub.subcommand() {
            None => {
                out.push_str("{\"cmd\":\"cache\",\"flags\":{");
                push_common_flags(&mut out, m);
                out.push_str(",\"cache_dir\":");
                push_json_str(&mut out, sub.get_one::<String>("cache_dir").unwrap());
                out.push_str("},\"pos\":[]}\n");
            }
            Some(("prune", sub2)) => {
                out.push_str("{\"cmd\":\"cache/prune\",\"flags\":{");
                push_common_flags(&mut out, m);
                out.push_str(",\"cache_dir\":");
                push_json_str(&mut out, sub.get_one::<String>("cache_dir").unwrap());
                out.push_str(",\"dry_run\":");
                push_bool(&mut out, sub2.get_flag("dry_run"));
                let _ = write!(
                    out,
                    ",\"max_age\":{}",
                    sub2.get_one::<i64>("max_age").unwrap()
                );
                out.push_str("},\"pos\":[]}\n");
            }
            Some(("inspect", sub2)) => {
                out.push_str("{\"cmd\":\"cache/inspect\",\"flags\":{");
                push_common_flags(&mut out, m);
                out.push_str(",\"cache_dir\":");
                push_json_str(&mut out, sub.get_one::<String>("cache_dir").unwrap());
                out.push_str(",\"hash\":");
                push_json_str(&mut out, sub2.get_one::<String>("hash").unwrap());
                out.push_str(",\"show_meta\":");
                push_bool(&mut out, sub2.get_flag("show_meta"));
                out.push_str("},\"pos\":[");
                push_json_str(&mut out, sub2.get_one::<String>("key").unwrap());
                out.push_str("]}\n");
            }
            _ => unreachable!(),
        },
        Some(("status", sub)) => {
            out.push_str("{\"cmd\":\"status\",\"flags\":{");
            push_common_flags(&mut out, m);
            out.push_str(",\"short\":");
            push_bool(&mut out, sub.get_flag("short"));
            out.push_str("},\"pos\":[]}\n");
        }
        _ => unreachable!(),
    }
    out
}
