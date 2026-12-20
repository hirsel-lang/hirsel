use crate::{Config, Limits, PathPart, pkg_v1, quote};
use PathPart::{Field, Key};
use hirsel_data::{Edit, decode};
use std::error::Error;

type Failure = Box<dyn Error>;

fn apply(source: &mut String, edit: Option<Edit>) {
    if let Some(edit) = edit {
        source.replace_range(
            edit.span.start as usize..edit.span.end as usize,
            &edit.replacement,
        );
    }
}

pub fn vector_static_package(
    package: &[u8],
    vector: &[u8],
    source_path: impl Fn(&str) -> String,
) -> Result<String, Failure> {
    let mut base = std::str::from_utf8(package)?.to_owned();
    let mut spec = std::str::from_utf8(vector)?.to_owned();
    let limits = Limits::default();
    let schemas = [pkg_v1::VectorTests::schema()];
    let checked = pkg_v1::VectorTests::read(spec.as_bytes(), limits)?;
    {
        let doc = decode(spec.as_bytes(), &schemas, limits)?;
        let sources = checked
            .tests
            .sources
            .iter()
            .map(|(source, module)| format!("({}, {})", quote(&source_path(source)), quote(module)))
            .collect::<Vec<_>>()
            .join(", ");
        let at = [Field("tests".into()), Field("sources".into())];
        apply(
            &mut spec,
            doc.replace(&at, &format!("[{sources}]"), limits)?,
        );
    }
    let doc = decode(spec.as_bytes(), &schemas, limits)?;
    let base_schema = [pkg_v1::Package::schema()];
    let tests = doc
        .literal(&[Field("tests".into())])
        .ok_or("missing vector tests")?;
    let original = decode(base.as_bytes(), &base_schema, limits)?;
    let field = Field("tests".into());
    if let Some(span) = original.literal_span(std::slice::from_ref(&field)) {
        base.replace_range(
            span.start as usize..span.end as usize,
            &format!("Some({tests})"),
        );
    } else {
        apply(
            &mut base,
            original.insert(&[], field, &format!("Some({tests})"), limits)?,
        );
    }
    for (alias, _) in checked.dependencies {
        let parent = [Field("dependencies".into())];
        let key = Key(alias);
        let path = [parent[0].clone(), key.clone()];
        let original = decode(base.as_bytes(), &base_schema, limits)?;
        if original.at(&path).is_some_and(|v| Some(v) != doc.at(&path)) {
            return Err("vector dependency conflicts with the package".into());
        }
        let literal = doc.literal(&path).ok_or("missing vector dependency")?;
        apply(&mut base, original.insert(&parent, key, literal, limits)?);
    }
    decode(base.as_bytes(), &base_schema, limits)?;
    Ok(base)
}
