//! A shared receive's readable members in FIFO order.
//!
//! Each member owns one node for as long as it is registered, so queueing,
//! unlinking a chosen member and taking the front touch a constant number of
//! nodes and never allocate. Only registration may grow the node table.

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
    free: u32,
    head: u32,
    tail: u32,
    len: usize,
}

impl Default for ReadyList {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            free: NIL,
            head: NIL,
            tail: NIL,
            len: 0,
        }
    }
}

impl ReadyList {
    /// A node for the member `socket`, named `user`, not yet queued.
    pub(super) fn register(&mut self, socket: u64, user: u64) -> u32 {
        let node = Node {
            prev: NIL,
            next: NIL,
            socket,
            user,
            linked: false,
        };
        if self.free == NIL {
            let id = u32::try_from(self.nodes.len()).expect("shared receive members exhausted");
            assert_ne!(id, NIL, "shared receive members exhausted");
            self.nodes.push(node);
            id
        } else {
            let id = self.free;
            self.free = self.nodes[id as usize].next;
            self.nodes[id as usize] = node;
            id
        }
    }

    /// Unlink `id` if queued and release it for a later registration.
    pub(super) fn release(&mut self, id: u32) {
        self.unlink(id);
        let node = &mut self.nodes[id as usize];
        node.next = self.free;
        self.free = id;
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn socket(&self, id: u32) -> u64 {
        self.nodes[id as usize].socket
    }

    pub(super) fn push_back(&mut self, id: u32) {
        debug_assert!(!self.nodes[id as usize].linked);
        let tail = self.tail;
        let node = &mut self.nodes[id as usize];
        node.linked = true;
        node.prev = tail;
        node.next = NIL;
        match tail {
            NIL => self.head = id,
            tail => self.nodes[tail as usize].next = id,
        }
        self.tail = id;
        self.len += 1;
    }

    pub(super) fn push_front(&mut self, id: u32) {
        debug_assert!(!self.nodes[id as usize].linked);
        let head = self.head;
        let node = &mut self.nodes[id as usize];
        node.linked = true;
        node.prev = NIL;
        node.next = head;
        match head {
            NIL => self.tail = id,
            head => self.nodes[head as usize].prev = id,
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
        let node = &mut self.nodes[id as usize];
        if !node.linked {
            return;
        }
        node.linked = false;
        let (prev, next) = (node.prev, node.next);
        match prev {
            NIL => self.head = next,
            prev => self.nodes[prev as usize].next = next,
        }
        match next {
            NIL => self.tail = prev,
            next => self.nodes[next as usize].prev = prev,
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
            let node = &self.nodes[id as usize];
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
}
