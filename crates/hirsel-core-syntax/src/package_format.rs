use crate::{Diagnostic, ParseMode, ResourceRefusal, Symbols, format_verified, parse_bytes};
use hirsel_core_ids::path_error;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormatAction {
    Check,
    Write,
}
#[derive(Clone, Debug)]
pub struct FormatRefusal {
    pub path: PathBuf,
    pub diagnostics: Vec<Diagnostic>,
    pub resource_refusal: Option<ResourceRefusal>,
}
#[derive(Clone, Debug, Default)]
pub struct FormatReport {
    pub files: Vec<PathBuf>,
    pub differing: Vec<PathBuf>,
    pub refused: Vec<FormatRefusal>,
}

/// Skips `.git` directories and directory symlinks; errors if a path is given two different modes.
pub fn source_inputs(paths: &[(PathBuf, ParseMode)]) -> io::Result<Vec<(PathBuf, ParseMode)>> {
    fn discover(
        root: &Path,
        mode: ParseMode,
        out: &mut Vec<(PathBuf, ParseMode)>,
    ) -> io::Result<()> {
        let named = || path_error::at(root);
        for entry in fs::read_dir(root).map_err(named())? {
            let entry = entry.map_err(named())?;
            let path = entry.path();
            let kind = entry.file_type().map_err(path_error::at(&path))?;
            if kind.is_dir() {
                if entry.file_name() != ".git" {
                    discover(&path, mode, out)?;
                }
            } else if path.extension().is_some_and(|e| e == "hirsel") && path.is_file() {
                out.push((path, mode));
            }
        }
        Ok(())
    }
    let mut inputs = vec![];
    for (path, mode) in paths {
        if path.metadata().map_err(path_error::at(path))?.is_dir() {
            discover(path, *mode, &mut inputs)?;
        } else {
            inputs.push((path.clone(), *mode));
        }
    }
    inputs.sort_by(|a, b| a.0.cmp(&b.0));
    for pair in inputs.windows(2) {
        if pair[0].0 == pair[1].0 && pair[0].1 != pair[1].1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "conflicting parse modes for one source",
            ));
        }
    }
    inputs.dedup_by(|a, b| a.0 == b.0);
    Ok(inputs)
}

/// Prepares all inputs before writing; refusals or verification errors write nothing, though write-time I/O errors may leave earlier files written.
pub fn format_sources(
    inputs: Vec<(PathBuf, ParseMode)>,
    action: FormatAction,
) -> io::Result<FormatReport> {
    let mut report = FormatReport::default();
    let mut prepared = vec![];
    let mut symbols = Symbols::default();
    for (path, mode) in inputs {
        let bytes = fs::read(&path).map_err(path_error::at(&path))?;
        let parsed = parse_bytes(&bytes, mode, &mut symbols);
        match format_verified(&parsed, mode, &mut symbols)
            .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?
        {
            Some(text) if text.as_bytes() != bytes => {
                report.differing.push(path.clone());
                prepared.push((path.clone(), text));
            }
            Some(_) => {}
            None => report.refused.push(FormatRefusal {
                path: path.clone(),
                diagnostics: parsed.diagnostics,
                resource_refusal: parsed.resource_refusal,
            }),
        }
        report.files.push(path);
    }
    if action == FormatAction::Write && report.refused.is_empty() {
        for (path, text) in prepared {
            fs::write(&path, text).map_err(path_error::at(&path))?;
        }
    }
    Ok(report)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn directory_symlinks_are_not_traversed_and_file_symlinks_are_sources() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("nested")).unwrap();
        let file = root.path().join("a.hirsel");
        fs::write(&file, b"fn a(){1}").unwrap();
        symlink(root.path(), root.path().join("nested/cycle")).unwrap();
        let link = root.path().join("b.hirsel");
        symlink(&file, &link).unwrap();
        let inputs = source_inputs(&[(root.path().to_owned(), ParseMode::Source)]).unwrap();
        let report = format_sources(inputs, FormatAction::Check).unwrap();
        assert_eq!(report.files, [file, link]);
    }
}
