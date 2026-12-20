pub use hirsel_core_ids::launch::GRANT_NAMES;

fn kind(name: &str) -> Option<u8> {
    GRANT_NAMES
        .iter()
        .position(|kind| *kind == name)
        .map(|i| i as u8)
}

pub fn kind_of_type(ty: &str) -> Option<u8> {
    match ty {
        "core@1/core/Secret[core@1/core/List[u8]]" => kind("Secret"),
        "core@1/core/Secret" => None,
        "core@1/places/Hub" => kind("Hub"),
        "core@1/places/ChildCall" => kind("ChildCall"),
        "core@1/places/Places" => kind("Places"),
        "core@1/places/Seed" => kind("Seed"),
        _ => ty.strip_prefix("core@1/core/").and_then(kind),
    }
}
