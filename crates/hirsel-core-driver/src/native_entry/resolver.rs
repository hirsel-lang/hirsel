//! The resolver ceiling a build or a recipe grants its image.
use hirsel_core_ids::launch::GrantKind;
use hirsel_core_ir::release_recipe::Recipe;
use hirsel_core_net::GrantRule;
use hirsel_launch::resolver::Ceiling;

pub(crate) fn from_grants<'a>(
    rules: &[GrantRule],
    credentials: impl Iterator<Item = &'a hirsel_core_net::CredGrant>,
) -> Ceiling {
    let mut ceiling = Ceiling::default();
    for rule in rules {
        if let GrantRule::Resolve(rule) = rule {
            ceiling.resolve(rule.pattern_text());
        }
    }
    for grant in credentials {
        ceiling.credential(&grant.source().text());
    }
    ceiling
}

pub fn from_recipe(recipe: &Recipe) -> Ceiling {
    let mut ceiling = Ceiling::default();
    for grant in &recipe.launch.grants {
        match grant.kind {
            GrantKind::Net => {
                for text in &grant.values {
                    if let Ok(GrantRule::Resolve(rule)) = GrantRule::parse(text) {
                        ceiling.resolve(rule.pattern_text());
                    }
                }
            }
            GrantKind::Cred => {
                if let [source, _] = grant.values.as_slice() {
                    ceiling.credential(source);
                }
            }
            _ => {}
        }
    }
    ceiling
}
