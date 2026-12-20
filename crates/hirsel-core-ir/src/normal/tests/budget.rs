use super::*;

#[test]
fn decoded_bytes_bound_held_memory_not_hashing_work() {
    let bytes = |n, depth| encode(&wrapped_chain(n, depth), FuncId(0)).bytes;
    let extra = |depth| decode_bytes(&bytes(65, depth)) - decode_bytes(&bytes(1, depth));
    let (shallow, deep) = (extra(64), extra(256));
    assert!(
        deep < shallow + shallow / 4,
        "64 wrappers cost {shallow} at depth 64, {deep} at 256"
    );
}

#[test]
fn canonical_body_hashes_type_arguments_without_owning_their_rows() {
    for (count, depth) in [(8, 32), (32, 128)] {
        let module = wrapped_chain(count, depth);
        let row_budget = std::mem::size_of::<Shape>() + 4 * std::mem::size_of::<usize>();
        let expected: BTreeSet<_> = (depth..depth + count)
            .map(|row| {
                let closure = module.closure(TypeId(row as u32));
                assert_eq!(closure.rows.len(), depth + 1);
                assert!(std::mem::size_of_val(closure.rows.as_slice()) <= (depth + 1) * row_budget);
                closure.hash
            })
            .collect();
        crate::ir::OWNED_CLOSURE_ROWS.set(0);
        let body = encode(&module, FuncId(0));
        let owned = crate::ir::OWNED_CLOSURE_ROWS.replace(0);
        assert_eq!(owned, 0, "{count} arguments to depth {depth}");
        let decoded = decode(&body.bytes).unwrap();
        let actual: BTreeSet<_> = decoded
            .instances
            .iter()
            .enumerate()
            .filter(|(_, key)| !key.arguments.is_empty())
            .map(|(i, _)| decoded.identity(InstanceId(i as u32)).closures[0])
            .collect();
        assert_eq!(expected.len(), count);
        assert_eq!(actual, expected);
    }
}
