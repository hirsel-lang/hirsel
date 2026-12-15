//! A shared receive's readable members in FIFO order.
//!
//! Each member owns one node for as long as it is registered, so queueing,
//! unlinking a chosen member and taking the front touch a constant number of
//! nodes and never allocate. Only registration may grow the node table.

#[cfg(test)]
use std::cell::Cell;

const NIL: u32 = u32::MAX;

struct Node {
    prev: u32,
    /// The next queued node, or the next free node once released.
    next: u32,
    socket: u64,
    user: u64,
    linked: bool,
}

pub(super) struct ReadyList {
    nodes: Vec<Node>,
    registered: usize,
    free: u32,
    head: u32,
    tail: u32,
    len: usize,
    #[cfg(test)]
    node_visits: Cell<usize>,
}

impl Default for ReadyList {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            registered: 0,
            free: NIL,
            head: NIL,
            tail: NIL,
            len: 0,
            #[cfg(test)]
            node_visits: Cell::new(0),
        }
    }
}

impl ReadyList {
    #[inline]
    fn node(&self, id: u32) -> &Node {
        #[cfg(test)]
        self.node_visits.set(self.node_visits.get() + 1);
        &self.nodes[id as usize]
    }

    #[inline]
    fn node_mut(&mut self, id: u32) -> &mut Node {
        #[cfg(test)]
        self.node_visits.set(self.node_visits.get() + 1);
        &mut self.nodes[id as usize]
    }

    #[cfg(test)]
    fn take_node_visits(&self) -> usize {
        self.node_visits.replace(0)
    }

    /// A node for the member `socket`, named `user`, not yet queued.
    pub(super) fn register(&mut self, socket: u64, user: u64) -> u32 {
        let node = Node {
            prev: NIL,
            next: NIL,
            socket,
            user,
            linked: false,
        };
        let id = if self.free == NIL {
            let id = u32::try_from(self.nodes.len()).expect("shared receive members exhausted");
            assert_ne!(id, NIL, "shared receive members exhausted");
            self.nodes.push(node);
            id
        } else {
            let id = self.free;
            let slot = self.node_mut(id);
            let next_free = slot.next;
            *slot = node;
            self.free = next_free;
            id
        };
        self.registered += 1;
        id
    }

    /// Unlink `id` if queued and release it for a later registration.
    pub(super) fn release(&mut self, id: u32) {
        self.unlink(id);
        self.registered -= 1;
        if self.registered == 0 && self.nodes.capacity() > 64 {
            self.nodes.clear();
            self.nodes.shrink_to_fit();
            self.free = NIL;
            return;
        }
        let free = self.free;
        self.node_mut(id).next = free;
        self.free = id;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn socket(&self, id: u32) -> u64 {
        self.node(id).socket
    }

    pub(super) fn push_back(&mut self, id: u32) {
        let tail = self.tail;
        let node = self.node_mut(id);
        debug_assert!(!node.linked);
        node.linked = true;
        node.prev = tail;
        node.next = NIL;
        match tail {
            NIL => self.head = id,
            tail => self.node_mut(tail).next = id,
        }
        self.tail = id;
        self.len += 1;
    }

    pub(super) fn push_front(&mut self, id: u32) {
        let head = self.head;
        let node = self.node_mut(id);
        debug_assert!(!node.linked);
        node.linked = true;
        node.prev = NIL;
        node.next = head;
        match head {
            NIL => self.tail = id,
            head => self.node_mut(head).prev = id,
        }
        self.head = id;
        self.len += 1;
    }

    pub(super) fn pop_front(&mut self) -> Option<u32> {
        let id = self.head;
        if id == NIL {
            return None;
        }
        self.unlink(id);
        Some(id)
    }

    /// Take `id` out of the queue wherever it stands. Others keep their order.
    pub(super) fn unlink(&mut self, id: u32) {
        let node = self.node_mut(id);
        if !node.linked {
            return;
        }
        node.linked = false;
        let (prev, next) = (node.prev, node.next);
        match prev {
            NIL => self.head = next,
            prev => self.node_mut(prev).next = next,
        }
        match next {
            NIL => self.tail = prev,
            next => self.node_mut(next).prev = prev,
        }
        self.len -= 1;
    }

    /// Write the names of queued members, front first, into `out`. Returns how
    /// many are queued, which exceeds `out.len()` when `out` was too short.
    pub(super) fn names(&self, out: &mut [u64]) -> usize {
        let mut id = self.head;
        for slot in out.iter_mut() {
            if id == NIL {
                break;
            }
            let node = self.node(id);
            *slot = node.user;
            id = node.next;
        }
        self.len
    }
}

#[cfg(test)]
mod tests {
    use super::ReadyList;

    /// A FIFO of distinct names with removal anywhere is the oracle.
    #[test]
    fn the_ready_list_agrees_with_a_plain_queue_under_every_operation() {
        let mut list = ReadyList::default();
        let mut model: Vec<u32> = Vec::new();
        let mut registered: Vec<u32> = Vec::new();
        let mut seed = 0x9e37_79b9_u32;
        for step in 0..20_000u32 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let pick = |n: usize| (seed >> 8) as usize % n.max(1);
            match seed % 7 {
                0 if registered.len() < 64 => {
                    let id = list.register(u64::from(step), u64::from(step) * 3);
                    assert!(
                        !registered.contains(&id),
                        "a live node was handed out twice"
                    );
                    registered.push(id);
                }
                1 if !registered.is_empty() => {
                    let id = registered.swap_remove(pick(registered.len()));
                    list.release(id);
                    model.retain(|&queued| queued != id);
                }
                2 | 3 if !registered.is_empty() => {
                    let id = registered[pick(registered.len())];
                    if !model.contains(&id) {
                        list.push_back(id);
                        model.push(id);
                    }
                }
                4 if !registered.is_empty() => {
                    let id = registered[pick(registered.len())];
                    if !model.contains(&id) {
                        list.push_front(id);
                        model.insert(0, id);
                    }
                }
                5 => {
                    let front = (!model.is_empty()).then(|| model.remove(0));
                    assert_eq!(list.pop_front(), front);
                }
                _ if !registered.is_empty() => {
                    let id = registered[pick(registered.len())];
                    list.unlink(id);
                    model.retain(|&queued| queued != id);
                }
                _ => {}
            }
            assert_eq!(list.len(), model.len());
            let mut names = vec![0; model.len() + 1];
            assert_eq!(list.names(&mut names), model.len());
            for (name, &id) in names.iter().zip(&model) {
                assert_eq!(*name, list.socket(id) * 3);
            }
        }
    }

    #[test]
    fn ready_list_unlink_and_queue_operations_stay_constant_time() {
        const M: usize = 1024;
        let mut list = ReadyList::default();
        let mut ids = Vec::with_capacity(M);
        for i in 0..M {
            let id = list.register(i as u64, (i as u64) + 1);
            ids.push(id);
            let _ = list.take_node_visits();
            list.push_back(id);
            let visits = list.take_node_visits();
            assert!(
                visits <= 2,
                "push_back at len={} visited {visits} nodes",
                list.len()
            );
        }

        // Unlinking the tail touches only the target node and its predecessor.
        let tail = ids[M - 1];
        let _ = list.take_node_visits();
        list.unlink(tail);
        let tail_visits = list.take_node_visits();
        assert!(
            tail_visits <= 2,
            "unlink(tail) at M={M} visited {tail_visits} nodes"
        );

        // Unlinking an already-unlinked node touches only the target node.
        list.unlink(tail);
        assert_eq!(list.take_node_visits(), 1);

        // Re-pushing the tail stays O(1).
        list.push_back(tail);
        assert!(list.take_node_visits() <= 2);

        // Unlinking the middle touches only the target node and its two neighbors.
        let middle = ids[M / 2];
        let _ = list.take_node_visits();
        list.unlink(middle);
        let middle_visits = list.take_node_visits();
        assert!(
            middle_visits <= 3,
            "unlink(middle) at M={M} visited {middle_visits} nodes"
        );

        // Unlinking the head touches only the target node and its successor.
        let head = ids[0];
        let _ = list.take_node_visits();
        list.unlink(head);
        let head_visits = list.take_node_visits();
        assert!(
            head_visits <= 2,
            "unlink(head) at M={M} visited {head_visits} nodes"
        );

        // push_front and pop_front stay O(1).
        list.push_front(head);
        assert!(list.take_node_visits() <= 2);
        assert_eq!(list.pop_front(), Some(head));
        assert!(list.take_node_visits() <= 2);

        // Releasing a queued node near the tail stays O(1).
        let near_tail = ids[M - 2];
        let _ = list.take_node_visits();
        list.release(near_tail);
        let release_visits = list.take_node_visits();
        assert!(
            release_visits <= 4,
            "release(near_tail) at M={M} visited {release_visits} nodes"
        );

        // Order of the remaining M - 3 entries is preserved.
        let expected: Vec<u64> = (0..M)
            .filter(|&i| i != 0 && i != M / 2 && i != M - 2)
            .map(|i| (i as u64) + 1)
            .collect();
        let mut actual = vec![0u64; expected.len()];
        assert_eq!(list.names(&mut actual), expected.len());
        assert_eq!(actual, expected);
    }

    #[test]
    fn ready_list_reclaims_node_storage_after_draining_256_members() {
        const COUNT: usize = 257;
        let mut list = ReadyList::default();
        for round in 0..2u64 {
            let mut ids = Vec::with_capacity(COUNT);
            for i in 0..COUNT {
                let id = list.register((round << 16) | i as u64, i as u64 + 1);
                list.push_back(id);
                ids.push(id);
            }
            assert!(list.nodes.capacity() >= COUNT);
            for id in ids {
                list.release(id);
            }
            assert!(list.is_empty());
            assert_eq!(list.nodes.capacity(), 0);
        }
    }
}
