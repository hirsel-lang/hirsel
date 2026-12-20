use super::*;
use std::io::{Read, Write};

#[doc(hidden)]
pub fn inspect_packed_place(args: &[std::ffi::OsString], preview: bool, admitted: bool) -> i32 {
    let flag = if admitted {
        "--describe-admitted"
    } else if preview {
        "--preview"
    } else {
        "--describe"
    };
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
        admitted,
    ) {
        Ok(status) => status,
        Err(why) => {
            eprintln!("hirsel pack host {flag}: {why}");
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
    admitted: bool,
) -> Result<i32, Error> {
    let (image, digest, executable) = if admitted {
        let (mode, hex) = module
            .to_str()
            .and_then(|s| s.split_once(':'))
            .ok_or("missing assembly binding")?;
        let digest = hirsel_code_admission::parse_root(hex)?;
        match mode {
            "dedicated" => (Vec::new(), digest, true),
            "packed" => {
                let mut bytes = Vec::new();
                let cap = crate::packed_writer::process_memory_limit()
                    .unwrap_or(hirsel_guard::DEFAULT_LIMIT);
                io::stdin()
                    .take(cap.saturating_add(1))
                    .read_to_end(&mut bytes)?;
                if bytes.len() as u64 > cap {
                    return Err(io::Error::from_raw_os_error(libc::EFBIG).into());
                }
                (bytes, digest, false)
            }
            _ => return Err("unknown assembly kind".into()),
        }
    } else {
        let image = std::fs::read(module)?;
        let (_, digest) = hirsel_mod::named(&std::fs::File::open(module)?)
            .map_err(|refused| format!("module: {refused:?}"))?;
        (image, digest, false)
    };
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
    let result = super::admitted::serving(code, root, decoded_bytes, !executable, |serving| {
        if executable {
            return serving.describe_executable(digest, n_place);
        }
        serving.describe(&image, digest, n_place, input.as_deref())
    })?;
    hirsel_guard::output::stderr().write_all(&result.stderr)?;
    let mut stdout = hirsel_guard::output::stdout();
    stdout.write_all(&result.stdout)?;
    stdout.flush()?;
    Ok(i32::from(result.status))
}
