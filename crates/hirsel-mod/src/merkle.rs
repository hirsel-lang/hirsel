use crate::geometry::DIGEST;
use hirsel_core_ids::ContentHash;

fn empty_root() -> ContentHash {
    ContentHash::of_parts("hirsel.mod.v2.empty", [] as [&[u8]; 0])
}

fn node(left: ContentHash, right: ContentHash) -> ContentHash {
    ContentHash::of_parts("hirsel.mod.v2.node", [&left.0[..], &right.0[..]])
}

pub(crate) fn merkle_root(table: &[u8]) -> ContentHash {
    debug_assert_eq!(table.len() % DIGEST, 0);
    let count = table.len() / DIGEST;
    if count == 0 {
        return empty_root();
    }
    let mut level: Vec<ContentHash> = table
        .chunks_exact(DIGEST)
        .map(|chunk| ContentHash(chunk.try_into().unwrap()))
        .collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            if pair.len() == 2 {
                next.push(node(pair[0], pair[1]));
            } else {
                next.push(pair[0]);
            }
        }
        level = next;
    }
    level[0]
}
