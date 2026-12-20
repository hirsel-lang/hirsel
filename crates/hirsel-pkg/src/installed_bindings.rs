//! The closed bindings of a toolchain or helper package, as the build script's toolchain
//! table spells them. Each binds std, a sibling toolchain package by its own name, or a
//! published package at a pinned root. A driver's one `Open` dependency is its client, which
//! each selecting application binds when it resolves: it is no archive input and no table
//! row, and the package's content carries its alias.

use hirsel_config_schema::pkg_v1::Dependency;

/// One closed binding: its alias, the bound package's name and major, and the pinned root of
/// a published package.
pub type Closed = (String, String, u32, Option<String>);

/// The closed bindings of `dependencies`, or why an installed package may not declare them.
pub fn closed(
    dependencies: Vec<(String, Dependency)>,
    installed: &[String],
) -> Result<Vec<Closed>, String> {
    let mut open = None;
    let mut out = Vec::new();
    for (alias, binding) in dependencies {
        out.push(match binding {
            Dependency::Toolchain {
                package,
                major,
                authority,
            } if authority.is_empty() && package == alias => (alias, package, major, None),
            Dependency::Path {
                package,
                major,
                path,
                ..
            } if package == alias && path == format!("../{alias}") && installed.contains(&alias) => {
                (alias, package, major, None)
            }
            Dependency::Published {
                package,
                major,
                root,
                ..
            } => (alias, package, major, Some(root)),
            Dependency::Open => match open.replace(alias.clone()) {
                None => continue,
                Some(earlier) => {
                    return Err(format!(
                        "dependencies.{alias}: a driver has one Open client, and `{earlier}` is it"
                    ));
                }
            },
            _ => {
                return Err(format!(
                    "dependencies.{alias}: an installed package binds std, a sibling toolchain package or a pinned published package"
                ));
            }
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn std() -> (String, Dependency) {
        let std = Dependency::Toolchain {
            package: "std".into(),
            major: 1,
            authority: vec![],
        };
        ("std".into(), std)
    }

    /// Bug: an installed driver's Open client panics the toolchain table, or enters it
    /// as a closed binding that every application would share.
    #[test]
    fn an_installed_drivers_open_client_is_no_closed_binding() {
        let driver = vec![("client".into(), Dependency::Open), std()];
        assert_eq!(
            closed(driver, &[]).unwrap(),
            [("std".into(), "std".into(), 1, None)]
        );
        let twice = vec![
            ("client".into(), Dependency::Open),
            std(),
            ("other".into(), Dependency::Open),
        ];
        let refused = closed(twice, &[]).unwrap_err();
        assert!(refused.contains("one Open client"), "{refused}");
    }
}
