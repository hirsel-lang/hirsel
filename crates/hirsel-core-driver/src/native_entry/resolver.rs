//! The resolver ceiling a build's grants give its image.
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
