use hirsel_pkg::package_content::{Content, Id};
use hirsel_pkg_registry::package_resolve::Resolution;

fn content<'a>(resolution: &'a Resolution, id: &Id) -> Option<&'a Content> {
    if let Some(member) = resolution.workspace.members.get(id) {
        return Some(&member.content);
    }
    Some(
        &resolution
            .libraries
            .get(resolution.published.get(id)?)?
            .content,
    )
}

pub(crate) fn note(resolution: &Resolution, id: &Id) -> Option<String> {
    let assets = &content(resolution, id)?.assets;
    if assets.is_empty() {
        return None;
    }
    let bytes: usize = assets.values().map(|b| b.len()).sum();
    let paths = assets
        .keys()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let count = assets.len();
    let noun = if count == 1 { "asset" } else { "assets" };
    Some(format!("ships {count} {noun}, {bytes} bytes: {paths}"))
}
