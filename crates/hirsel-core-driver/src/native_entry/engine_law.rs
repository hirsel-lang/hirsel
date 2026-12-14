//! A link needs the contained runtime archive exactly when one of its
//! reached foreign leaves is a contained module. Native foreign code alone,
//! however much of it, links against the base archive.
use super::{Engine, foreign};
use hirsel_core_ids::{ContentHash, DefPath, ForeignThread};
use hirsel_core_ir::release_recipe::{ContainedImports, ForeignCode, ForeignLeaf, ObjectRef};

fn leaf(name: &str, code: ForeignCode) -> ForeignLeaf {
    ForeignLeaf {
        module: DefPath::from_full(&format!("fixture@1/{name}/m")).unwrap(),
        symbols: format!("{name}$"),
        code,
        functions: vec![],
    }
}

fn engine(leaves: &[ForeignLeaf]) -> Engine {
    let (_, _, modules) = foreign::Function::collect(leaves, None);
    foreign::engine(&modules)
}

#[test]
fn only_a_reached_contained_module_selects_the_contained_archive() {
    let native = |name| {
        leaf(
            name,
            ForeignCode::Native {
                thread: ForeignThread::Own,
                targets: vec![],
            },
        )
    };
    let wasm = leaf(
        "wasm",
        ForeignCode::Wasm {
            module: ObjectRef {
                hash: ContentHash([7; 32]),
                len: 8,
            },
            imports: ContainedImports::default(),
        },
    );
    assert_eq!(engine(&[]), Engine::Base);
    assert_eq!(engine(&[native("a"), native("b")]), Engine::Base);
    assert_eq!(engine(&[native("a"), wasm.clone()]), Engine::Contained);
    assert_eq!(engine(&[wasm]), Engine::Contained);
}
