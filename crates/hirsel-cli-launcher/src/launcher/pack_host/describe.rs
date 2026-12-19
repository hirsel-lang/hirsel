use super::*;
use std::io::{Read, Write};

#[doc(hidden)]
pub fn inspect_admitted_place(args: &[std::ffi::OsString]) -> i32 {
    let result = (|| -> Result<_, Error> {
        use std::os::fd::AsFd;
        let [root, digest, bytes, extra @ ..] = args else {
            return Err("expected an admitted Describe view and its assembly binding".into());
        };
        let hash =
            |hex: &std::ffi::OsStr| hirsel_code_admission::parse_root(hex.to_str().unwrap_or(""));
        let (root, digest) = (hash(root)?, hash(digest)?);
        use hirsel_core_driver::native::recipe_build::{StreamReader, evaluate_packed_describe};
        let max_frame = bytes.to_str().unwrap_or("").parse::<u64>()?;
        let mut socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
        let limit = crate::packed_writer::process_memory_limit().unwrap_or(u64::MAX);
        let preview = match extra {
            [] => None,
            [len] => {
                let len = len.to_str().unwrap_or("").parse::<u64>()?;
                if len > limit {
                    return Err(io::Error::from_raw_os_error(libc::EFBIG).into());
                }
                let mut input = Vec::new();
                (&mut socket).take(len).read_to_end(&mut input)?;
                if input.len() as u64 != len {
                    return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
                }
                Some(input)
            }
            _ => return Err("invalid inspection arguments".into()),
        };
        let mut reader = StreamReader::new(socket, max_frame.min(limit));
        if let Some(output) = crate::describe::trace_output() {
            reader.trace_to(output);
        }
        let header = reader.header()?;
        Ok(evaluate_packed_describe(
            &header,
            root,
            digest,
            preview,
            &mut reader,
        )?)
    })();
    print_result(
        result,
        "--describe-admitted",
        if args.len() == 4 {
            "Preview"
        } else {
            "Describe"
        },
    )
}

#[doc(hidden)]
pub fn inspect_packed_place(args: &[std::ffi::OsString], preview: bool) -> i32 {
    let flag = if preview { "--preview" } else { "--describe" };
    let [code, root, recipe_len, decoded_bytes, module, n_place] = args else {
        eprintln!(
            "hirsel pack host {flag} requires <code> <root> <recipe_len> <decoded_bytes> <module> <n_place>"
        );
        return 2;
    };
    let code = PathBuf::from(code);
    let Some(root_str) = root.to_str() else {
        eprintln!("hirsel pack host {flag}: invalid root");
        return 2;
    };
    let Ok(hash) = hirsel_code_admission::parse_root(root_str) else {
        eprintln!("hirsel pack host {flag}: invalid root hash");
        return 2;
    };
    let Ok(len) = recipe_len.to_str().unwrap_or("").parse::<u64>() else {
        eprintln!("hirsel pack host {flag}: invalid recipe length");
        return 2;
    };
    let Some(decoded_bytes) = decoded_bytes
        .to_str()
        .unwrap_or("")
        .parse::<u64>()
        .ok()
        .filter(|&n| n > 0)
    else {
        eprintln!("hirsel pack host {flag}: invalid decoded length");
        return 2;
    };
    let root = ObjectRef { hash, len };
    let Ok(n_place) = n_place.to_str().unwrap_or("").parse::<u64>() else {
        eprintln!("hirsel pack host {flag}: invalid n_place");
        return 2;
    };
    match inspect_packed_inner(
        &code,
        root,
        decoded_bytes,
        &PathBuf::from(module),
        n_place,
        preview,
    ) {
        Ok(status) => status,
        Err(why) => {
            eprintln!("hirsel pack host {flag}: {why}");
            70
        }
    }
}

fn print_result(
    result: Result<hirsel_core_driver::test_eval::Evaluated, Error>,
    flag: &str,
    answer: &str,
) -> i32 {
    match result {
        Ok(result) => {
            let _ = hirsel_guard::output::stderr().write_all(&result.stderr);
            if !matches!(result.status, 0 | 2) || result.stdout.is_empty() {
                eprintln!(
                    "hirsel pack host {flag}: Serve exited with status {} before emitting {answer}",
                    result.status,
                );
                return if matches!(result.status, 0 | 2) {
                    70
                } else {
                    result.status
                };
            }
            if let Err(error) = hirsel_guard::output::stdout()
                .write_all(&result.stdout)
                .and_then(|()| hirsel_guard::output::stdout().flush())
            {
                eprintln!("hirsel pack host {flag}: {error}");
                return 70;
            }
            result.status
        }
        Err(error) => {
            eprintln!("hirsel pack host {flag}: {error}");
            70
        }
    }
}

fn inspect_packed_inner(
    code: &std::path::Path,
    root: ObjectRef,
    decoded_bytes: u64,
    module: &std::path::Path,
    n_place: u64,
    preview: bool,
) -> Result<i32, Error> {
    let image = std::fs::read(module)?;
    let (_, digest) = hirsel_mod::named(&std::fs::File::open(module)?)
        .map_err(|refused| format!("module: {refused:?}"))?;
    let input = if preview {
        let mut input = Vec::new();
        io::stdin()
            .lock()
            .take(n_place.saturating_add(1))
            .read_to_end(&mut input)?;
        if input.len() as u64 > n_place {
            return Err(io::Error::from_raw_os_error(libc::EFBIG).into());
        }
        Some(input)
    } else {
        None
    };
    let result = super::admitted::packed_serving(code, root, decoded_bytes, |serving| {
        serving.describe(&image, digest, n_place, input.as_deref())
    })?;
    hirsel_guard::output::stderr().write_all(&result.stderr)?;
    let mut stdout = hirsel_guard::output::stdout();
    stdout.write_all(&result.stdout)?;
    stdout.flush()?;
    Ok(i32::from(result.status))
}
