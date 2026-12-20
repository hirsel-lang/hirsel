const TOOLCHAIN: &str = "@toolchain/";

fn relative(path: &str) -> bool {
    path.split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\0'))
}

pub fn split(name: &str) -> Option<(bool, &str, &str)> {
    let (toolchain, name) = name
        .strip_prefix(TOOLCHAIN)
        .map_or((false, name), |name| (true, name));
    let (package, tail) = name.split_once('@')?;
    let (version, path) = tail.split_once('/')?;
    if !relative(package)
        || version.is_empty()
        || !version.bytes().all(|b| b.is_ascii_digit())
        || !relative(path)
    {
        return None;
    }
    let identity = &name[..package.len() + 1 + version.len()];
    Some((toolchain, identity, path))
}
