use std::collections::{BTreeMap, VecDeque};

use super::{CausalEdge, FramePos};
use crate::{Entry, put_varint};

pub(super) fn find_blob_cycle(deps: &BTreeMap<[u8; 32], Vec<[u8; 32]>>) -> Option<Vec<[u8; 32]>> {
    // 0 = unvisited, 1 = on stack, 2 = done
    let mut state: BTreeMap<[u8; 32], u8> = BTreeMap::new();
    let mut stack: Vec<[u8; 32]> = Vec::new();
    fn dfs(
        node: [u8; 32],
        deps: &BTreeMap<[u8; 32], Vec<[u8; 32]>>,
        state: &mut BTreeMap<[u8; 32], u8>,
        stack: &mut Vec<[u8; 32]>,
    ) -> Option<Vec<[u8; 32]>> {
        state.insert(node, 1);
        stack.push(node);
        if let Some(children) = deps.get(&node) {
            for &next in children {
                match state.get(&next).copied().unwrap_or(0) {
                    1 => {
                        let start = stack.iter().position(|&d| d == next).unwrap_or(0);
                        let mut cycle = stack[start..].to_vec();
                        cycle.push(next);
                        return Some(cycle);
                    }
                    0 => {
                        if let Some(cycle) = dfs(next, deps, state, stack) {
                            return Some(cycle);
                        }
                    }
                    _ => {}
                }
            }
        }
        stack.pop();
        state.insert(node, 2);
        None
    }
    for &node in deps.keys() {
        if state.get(&node).copied().unwrap_or(0) == 0
            && let Some(cycle) = dfs(node, deps, &mut state, &mut stack)
        {
            return Some(cycle);
        }
    }
    None
}

pub(super) fn extract_shortest_cycle(
    nodes: &[FramePos],
    adj: &[Vec<(usize, &'static str)>],
    indegree: &[usize],
) -> Vec<CausalEdge> {
    let in_cycle: Vec<bool> = indegree.iter().map(|&d| d > 0).collect();
    let mut best: Option<Vec<CausalEdge>> = None;
    for start in 0..nodes.len() {
        if !in_cycle[start] {
            continue;
        }
        let mut parent: Vec<Option<(usize, &'static str)>> = vec![None; nodes.len()];
        let mut queue = VecDeque::new();
        for &(v, kind) in &adj[start] {
            if in_cycle[v] && parent[v].is_none() {
                parent[v] = Some((start, kind));
                queue.push_back(v);
            }
        }
        while let Some(u) = queue.pop_front() {
            if u == start {
                let mut edges = Vec::new();
                let mut cur = start;
                loop {
                    let Some((prev, kind)) = parent[cur] else {
                        break;
                    };
                    edges.push(CausalEdge {
                        from: nodes[prev],
                        to: nodes[cur],
                        kind,
                    });
                    cur = prev;
                    if cur == start {
                        break;
                    }
                }
                edges.reverse();
                if best.as_ref().is_none_or(|b| edges.len() < b.len()) {
                    if edges.len() <= 2 {
                        return edges;
                    }
                    best = Some(edges);
                }
                break;
            }
            for &(v, kind) in &adj[u] {
                if in_cycle[v] && parent[v].is_none() {
                    parent[v] = Some((u, kind));
                    queue.push_back(v);
                }
            }
        }
    }
    best.unwrap_or_default()
}

pub(super) fn literal_spawn_descriptor(args: &crate::Args) -> Option<&[u8]> {
    let crate::Args::Literal(bytes) = args else {
        return None;
    };
    let mut c = crate::Cursor::new(bytes);
    c.bytes().ok()
}

pub(super) fn unit_spawn_args(entry: &Entry) -> Vec<u8> {
    let b = entry.body();
    let mut args = Vec::new();
    put_varint(&mut args, b.descriptor.len() as u64);
    args.extend_from_slice(b.descriptor);
    args.extend_from_slice(&b.n.to_le_bytes());
    args.extend(b.value.canonical());
    args
}
