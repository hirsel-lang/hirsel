use super::*;
use hirsel_core_ids::dir_rights::{DirRights, valid_link_target};

const VIEW: u64 = 1 << 63;

#[derive(Clone, Copy)]
pub(super) struct View {
    object: u64,
    rights: DirRights,
    read_only: bool,
}

impl World {
    pub(super) fn designate(&mut self, object: u64, read_only: bool, rights: DirRights) -> u64 {
        let index = self.dir_views.len() as u64;
        if index >= DIR_READ_ONLY {
            std::panic::resume_unwind(Box::new(RunStop("HostHandles")));
        }
        self.dir_views.push(View {
            object,
            rights,
            read_only,
        });
        VIEW | index | if read_only { DIR_READ_ONLY } else { 0 }
    }

    fn view(&self, word: u64) -> Option<View> {
        let ro = word & DIR_READ_ONLY != 0;
        let key = word & !DIR_READ_ONLY;
        if key & VIEW == 0 {
            return Some(View {
                object: key,
                rights: DirRights::default(),
                read_only: ro,
            });
        }
        let mut view = *self.dir_views.get((key & !VIEW) as usize)?;
        if view.read_only && !ro {
            return None;
        }
        if ro {
            view.rights = view.rights.read_only();
            view.read_only = true;
        }
        Some(view)
    }

    pub(super) fn live_dir_object(&self, word: u64) -> Option<u64> {
        self.view(word).map(|view| view.object)
    }

    pub(super) fn dir_object(&self, word: u64) -> u64 {
        self.live_dir_object(word)
            .expect("checked directory designation")
    }

    pub(super) fn descend(&mut self, word: u64, object: u64) -> u64 {
        if word & VIEW == 0 {
            return object | (word & DIR_READ_ONLY);
        }
        let parent = self.view(word).expect("live directory designation");
        self.designate(object, parent.read_only, parent.rights)
    }
}

impl Machine<'_> {
    pub(super) fn directory_entry(&mut self, t: &Task, op: HostOp, a: &[u64]) -> X<Vec<u64>> {
        self.check_cancel(t)?;
        let denied = || vec![0, DENIED, 0, 0];
        let success = |value| vec![value, 0, 0, 0];
        if op == HostOp::ClassifyExecutable {
            if let Some((cell, h)) = self.port_handle(a[0]) {
                let VirtualCell::Port { handles, .. } = &self.host.world.cells[cell] else {
                    unreachable!()
                };
                if !handles.get(&h).is_some_and(|file| {
                    file.kind == 1 && file.state == PortState::Live && file.classify
                }) {
                    return Ok(denied());
                }
                let row = hirsel_core_ids::dir_port::LiveDirOp::ClassifyExecutable;
                return self.port_call(t, cell, [row.word(), h], Vec::new(), None, true);
            }
            let Some(file) = a[0]
                .checked_sub(FILE_BASE)
                .and_then(|i| self.host.world.files.get(i as usize))
                .and_then(Option::as_ref)
            else {
                return Ok(denied());
            };
            if !file.classify {
                return Ok(denied());
            }
            self.host.world.dir_deliveries += 1;
            return Ok(success(u64::from(file.file.lock().unwrap().executable)));
        }
        let Some(view) = self.host.world.view(a[0]) else {
            return Ok(denied());
        };
        if op == HostOp::DirRestrict {
            if let Some((cell, h)) = self.port_handle(view.object) {
                let VirtualCell::Port {
                    handles, sealed, ..
                } = &self.host.world.cells[cell]
                else {
                    unreachable!()
                };
                if *sealed
                    || self.host.world.withdrawn.contains(&cell)
                    || !handles
                        .get(&h)
                        .is_some_and(|handle| handle.kind == 0 && handle.state == PortState::Live)
                {
                    return Ok(denied());
                }
            }
            let Some(rights) =
                DirRights::from_bits(a[1] as u8).and_then(|r| view.rights.restrict(r))
            else {
                return Ok(denied());
            };
            return Ok(success(self.host.world.designate(
                view.object,
                view.read_only,
                rights,
            )));
        }
        let name = self.carrier_bytes(a[1]);
        if name.is_empty()
            || name.len() > hirsel_core_ids::dir_port::ENTRY_NAME_MAX
            || matches!(name, b"." | b"..")
            || name.contains(&b'/')
            || name.contains(&0)
        {
            return Ok(denied());
        }
        let allowed = match op {
            HostOp::OpenRegular => true,
            HostOp::ReadLink => view.rights.read_link_data(),
            HostOp::CreateExecutable => view.rights.create_executable(),
            HostOp::CreateLink => {
                view.rights.create_link() && valid_link_target(self.carrier_bytes(a[2]))
            }
            _ => unreachable!(),
        };
        if !allowed {
            return Ok(denied());
        }
        if let Some((cell, handle)) = self.port_handle(view.object) {
            return self.live_dir_call(t, op, cell, handle, a);
        }
        let key = (view.object, name.to_vec());
        self.host.world.dir_deliveries += 1;
        let present = self.host.world.nodes.get(&key);
        let create = matches!(op, HostOp::CreateExecutable | HostOp::CreateLink);
        if create && present.is_some() {
            return Ok(vec![0, EXISTS, 0, 0]);
        }
        if !create && present.is_none() {
            return Ok(vec![0, NOT_FOUND, 0, 0]);
        }
        if op == HostOp::CreateLink {
            let target = self.carrier_bytes(a[2]).to_vec();
            self.host.world.nodes.insert(key, Node::Link(target));
            return Ok(success(0));
        }
        if op == HostOp::ReadLink {
            let Some(Node::Link(target)) = present else {
                return Ok(vec![0, OTHER, 22, 0]);
            };
            let data = self.load(a[2], 8);
            let len = self.load(a[2] + 8, 8);
            let cap = self.load(a[2] + 16, 8);
            let count = target.len() as u64;
            if count > cap.saturating_sub(len) {
                return Ok(vec![0, NO_SPACE, 0, 0]);
            }
            let target = target.clone();
            self.put(data + len, &target);
            self.store(a[2] + 8, 8, len + count);
            return Ok(success(count));
        }
        let file = if create {
            let file = self.host.world.new_file(key);
            file.lock().unwrap().executable = true;
            file
        } else if let Some(Node::File(file)) = present {
            Arc::clone(file)
        } else {
            return Ok(denied());
        };
        let w = &mut self.host.world;
        w.files.push(Some(OpenFile {
            file,
            at: 0,
            lock: None,
            mode: if create { 3 } else { 0 },
            read_only_dir: !create,
            classify: !create && view.rights.classify_executable(),
            write_only: create,
        }));
        Ok(success(FILE_BASE + w.files.len() as u64 - 1))
    }
}

/// Evaluate a synthetic world with directory parameters in grant order.
/// The provider supplies object keys separately from the grant path. Only an
/// explicit shared key aliases two roots, even for equal path text.
pub fn run_directories(
    m: &Module,
    f: FuncId,
    roots: &[(u32, &str)],
    extra: &[u64],
    limit: u64,
) -> Result<(Report, u64), &'static str> {
    use hirsel_core_ids::launch::{dir_view_slot_parts, read_only_dir_path};
    let mut args = Vec::new();
    let mut views = Vec::new();
    for &(key, slot) in roots {
        let (read_only, rights) = match dir_view_slot_parts(slot)? {
            Some((_, ro, rights)) => (ro, rights),
            None => (read_only_dir_path(slot).is_some(), DirRights::default()),
        };
        let object = (1u64 << 48) | u64::from(key);
        args.push(VIEW | views.len() as u64 | if read_only { DIR_READ_ONLY } else { 0 });
        views.push(View {
            object,
            read_only,
            rights,
        });
    }
    args.extend_from_slice(extra);
    let mut deliveries = 0;
    let report = run_world(
        m,
        f,
        &args,
        limit,
        WorldInput {
            dir_views: views,
            dir_deliveries: Some(&mut deliveries),
            ..WorldInput::default()
        },
    )
    .0;
    Ok((report, deliveries))
}

impl Machine<'_> {
    fn live_dir_call(
        &mut self,
        t: &Task,
        op: HostOp,
        cell: usize,
        h: u64,
        a: &[u64],
    ) -> X<Vec<u64>> {
        use hirsel_core_ids::dir_port::LiveDirOp;
        let row = op
            .provider_code()
            .and_then(LiveDirOp::from_host)
            .expect("live directory entry");
        let VirtualCell::Port { handles, .. } = &self.host.world.cells[cell] else {
            unreachable!()
        };
        let live = handles
            .get(&h)
            .is_some_and(|handle| handle.kind == 0 && handle.state == PortState::Live);
        let name = self.carrier_bytes(a[1]).to_vec();
        let mut words = [0; 9];
        words[0] = row.word();
        words[1] = h;
        words[2] = name.len() as u64;
        let mut fields = vec![vec![], name];
        let mut out = None;
        match row {
            LiveDirOp::ReadLink => {
                words[3] = self
                    .load(a[2] + 16, 8)
                    .saturating_sub(self.load(a[2] + 8, 8));
                out = Some(a[2]);
            }
            LiveDirOp::CreateLink => {
                let target = self.carrier_bytes(a[2]).to_vec();
                words[3] = target.len() as u64;
                fields.push(target);
            }
            LiveDirOp::OpenRegular | LiveDirOp::CreateExecutable => (),
            LiveDirOp::ClassifyExecutable => unreachable!("classification takes a file"),
        }
        let answer = self.port_call(t, cell, words, fields, out, live)?;
        if answer[1] == 0
            && matches!(row, LiveDirOp::OpenRegular | LiveDirOp::CreateExecutable)
            && let Some((_, file)) = self.port_handle(answer[0])
        {
            let classify = row == LiveDirOp::OpenRegular
                && self
                    .host
                    .world
                    .view(a[0])
                    .unwrap()
                    .rights
                    .classify_executable();
            let (_, handles, ..) = self.host.world.cells[cell].port();
            let handle = handles.get_mut(&file).unwrap();
            handle.read_only_file = row == LiveDirOp::OpenRegular;
            handle.file_mode = if handle.read_only_file { 0 } else { 3 };
            handle.write_only_file = row == LiveDirOp::CreateExecutable;
            handle.classify = classify;
        }
        Ok(answer)
    }
}

impl Machine<'_> {
    pub(super) fn list_entries(&mut self, op: HostOp, a: &[u64]) -> X<Vec<u64>> {
        Ok(match op {
            HostOp::Entries => {
                let dir = if a[1] == 0 {
                    a[0]
                } else {
                    match self.host.world.find_dir(a[0], self.carrier_bytes(a[1])) {
                        Ok(dir) => dir,
                        Err(e) => return Ok(vec![0, e.0, e.1, 0]),
                    }
                };
                let records = self
                    .host
                    .world
                    .children(dir)
                    .map(|((_, name), node)| {
                        let kind = match node {
                            Node::File(_) => 0,
                            Node::Dir(_) => 1,
                            Node::Link(_) => 2,
                        };
                        let mut record = vec![kind];
                        record.extend_from_slice(&(name.len() as u16).to_le_bytes());
                        record.extend_from_slice(name);
                        record
                    })
                    .collect();
                let h = LISTING_HANDLE | self.host.world.listings.len() as u64;
                self.host.world.listings.push(Some(records));
                vec![h, 0, 0, 0]
            }
            HostOp::NextEntries => {
                let (_, data, len, cap) = self.carrier(a[1]);
                let spare = cap.saturating_sub(len);
                if spare < hirsel_core_ids::dir_port::ENTRY_RECORD_MAX as u64 {
                    return Err(Stop::Cause("Bounds"));
                }
                let Some(records) =
                    self.host.world.listings[(a[0] & !LISTING_HANDLE) as usize].as_mut()
                else {
                    return Ok(vec![0, CLOSED, 0, 0]);
                };
                let mut bytes = Vec::new();
                let mut count = 0;
                while records
                    .front()
                    .is_some_and(|r| bytes.len() as u64 + r.len() as u64 <= spare)
                {
                    bytes.extend(records.pop_front().unwrap());
                    count += 1;
                }
                if count != 0 {
                    self.put(data + len, &bytes);
                    self.store(a[1] + 8, 8, len + bytes.len() as u64);
                }
                vec![count, 0, 0, 0]
            }
            _ => unreachable!(),
        })
    }
}
