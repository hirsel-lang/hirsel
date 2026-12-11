use super::*;

pub(super) fn apply_net_wakes(wakes: Vec<SimNetWake>) {
    for wake in wakes {
        if let (Some(unit), Some(tag)) = (wake.unit, wake.shared_tag)
            && !wake.edge.is_empty()
        {
            let key = with_active(|state| state.coordinator.unit_key_for(unit));
            if let Some(key) = key {
                push_unit_arrival_by_key(key, tag, wake.edge);
            }
        }
        if wake.token != 0 {
            hirsel_core_ready(wake.token);
        }
        if let Some(unit) = wake.unit {
            wake_sim_unit_key(unit);
        }
    }
}

pub(super) fn apply_udp_wakes(wakes: Vec<SimUdpWake>) {
    for wake in wakes {
        if wake.token != 0 {
            hirsel_core_ready(wake.token);
        }
        if let Some(unit) = wake.unit {
            wake_sim_unit_key(unit);
        }
    }
}

pub(super) fn hook_net_listen(
    addr: SimNetAddr,
    backlog: u16,
) -> Result<(SimObjectId, SimNetAddr), IoError> {
    let res = with_active(|state| {
        let id = state.coordinator.alloc_object_id();
        let owner = state
            .coordinator
            .current_unit
            .map_or(SimNetOwner::Detached, SimNetOwner::Unit);
        let bound = state.coordinator.world.net.listen(
            SimSocketId(id),
            owner,
            SocketAddr::from(addr),
            backlog,
        )?;
        Ok((id, SimNetAddr::from(bound)))
    });
    if let Ok((id, _)) = res {
        hook_on_crossing(CrossingPoint::after(
            CrossingKind::WorldProviderOp(WorldProviderKind::Net, id),
            Some(id),
        ));
    }
    res
}

pub(super) fn hook_net_connect(
    addr: SimNetAddr,
    public: bool,
) -> Result<(SimObjectId, SimNetAddr), IoError> {
    let res = with_active(|state| {
        let client_id = state.coordinator.alloc_object_id();
        let server_id = state.coordinator.alloc_object_id();
        let owner = state
            .coordinator
            .current_unit
            .map_or(SimNetOwner::Detached, SimNetOwner::Unit);
        let (remote, wakes) = state.coordinator.world.net.connect(
            SimSocketId(client_id),
            SimSocketId(server_id),
            owner,
            SocketAddr::from(addr),
            public,
        )?;
        Ok((client_id, SimNetAddr::from(remote), wakes))
    });
    match res {
        Ok((client_id, remote, wakes)) => {
            apply_net_wakes(wakes);
            hook_on_crossing(CrossingPoint::after(
                CrossingKind::WorldProviderOp(WorldProviderKind::Net, client_id),
                Some(client_id),
            ));
            Ok((client_id, remote))
        }
        Err(err) => Err(err),
    }
}

pub(super) fn hook_net_accept(
    id: SimObjectId,
    token: u64,
) -> Result<Option<(SimObjectId, SimNetAddr)>, IoError> {
    let res = with_active(|state| {
        let unit = state.coordinator.current_unit;
        let owner = unit.map_or(SimNetOwner::Detached, SimNetOwner::Unit);
        let accepted = state
            .coordinator
            .world
            .net
            .accept(SimSocketId(id), owner, token, unit)?;
        Ok(accepted.map(|(peer_id, addr)| (peer_id.0, SimNetAddr::from(addr))))
    });
    if let Ok(Some((peer_id, _))) = res {
        hook_on_crossing(CrossingPoint::after(
            CrossingKind::WorldProviderOp(WorldProviderKind::Net, peer_id),
            Some(peer_id),
        ));
    }
    res
}

pub(super) fn hook_net_recv_ready(id: SimObjectId, token: u64) -> Result<bool, IoError> {
    with_active(|state| {
        let unit = state.coordinator.current_unit;
        state
            .coordinator
            .world
            .net
            .recv_ready(SimSocketId(id), token, unit)
    })
}

pub(super) fn hook_net_recv(
    id: SimObjectId,
    buf: &mut [u8],
    token: u64,
) -> Result<Option<usize>, IoError> {
    let res = with_active(|state| {
        let unit = state.coordinator.current_unit;
        state
            .coordinator
            .world
            .net
            .recv(SimSocketId(id), buf, token, unit)
    });
    match res {
        Ok((taken, wakes)) => {
            apply_net_wakes(wakes);
            if taken.is_some() {
                hook_on_crossing(CrossingPoint::after(
                    CrossingKind::WorldProviderOp(WorldProviderKind::Net, id),
                    Some(id),
                ));
            }
            Ok(taken)
        }
        Err(err) => Err(err),
    }
}

pub(super) fn hook_net_send(
    id: SimObjectId,
    prefix: &[u8],
    tail: &[u8],
    token: u64,
) -> Result<Option<usize>, IoError> {
    let res = with_active(|state| {
        let now = state.coordinator.now_world_ns;
        let seq = state.coordinator.alloc_event_seq();
        let unit = state.coordinator.current_unit;
        let (sent_opt, wakes) = state.coordinator.world.net.send(
            SimSocketId(id),
            prefix,
            tail,
            now,
            seq,
            token,
            unit,
        )?;
        let sent_count = if let Some((count, flight)) = sent_opt {
            if let Some(flight) = flight {
                let arrive = flight.arrive_at_ns;
                let fseq = flight.seq;
                let target_obj = flight.sender.0;
                state.coordinator.schedule_world_event_with_seq(
                    arrive,
                    EventDomain::WorldNet,
                    target_obj,
                    fseq,
                    None,
                    move |_t_world| {
                        let wakes =
                            with_active(|st| st.coordinator.world.net.land_flight(arrive, fseq));
                        apply_net_wakes(wakes);
                    },
                );
            }
            Some(count)
        } else {
            None
        };
        Ok((sent_count, wakes))
    });
    match res {
        Ok((sent, wakes)) => {
            apply_net_wakes(wakes);
            if sent.is_some() {
                hook_on_crossing(CrossingPoint::after(
                    CrossingKind::WorldProviderOp(WorldProviderKind::Net, id),
                    Some(id),
                ));
            }
            Ok(sent)
        }
        Err(err) => Err(err),
    }
}

pub(super) fn hook_net_local_addr(id: SimObjectId) -> Result<SimNetAddr, IoError> {
    with_active(|state| {
        state
            .coordinator
            .world
            .net
            .local_addr(SimSocketId(id))
            .map(SimNetAddr::from)
    })
}

pub(super) fn hook_net_peer_addr(id: SimObjectId) -> Result<SimNetAddr, IoError> {
    with_active(|state| {
        state
            .coordinator
            .world
            .net
            .peer_addr(SimSocketId(id))
            .map(SimNetAddr::from)
    })
}

pub(super) fn hook_net_resolve(
    hostname: &str,
    max_addrs: usize,
) -> Result<Vec<SimNetAddr>, IoError> {
    with_active(|state| {
        let addrs = state.coordinator.world.net.resolve(hostname, max_addrs)?;
        Ok(addrs
            .into_iter()
            .map(|ip| SimNetAddr::from(SocketAddr::new(ip, 0)))
            .collect())
    })
}

pub(super) fn hook_net_abort(id: SimObjectId, token: u64) {
    with_active(|state| state.coordinator.world.net.abort(SimSocketId(id), token));
}

pub(super) fn hook_net_release(id: SimObjectId, part: u8) {
    let wakes = with_active(|state| state.coordinator.world.net.release(SimSocketId(id), part));
    apply_net_wakes(wakes);
}

pub(super) fn hook_net_detach(id: SimObjectId) {
    with_active(|state| {
        state
            .coordinator
            .world
            .net
            .detach_for_crossing(SimSocketId(id));
    });
    hook_on_crossing(CrossingPoint::before(
        CrossingKind::WorldProviderOp(WorldProviderKind::Net, id),
        Some(id),
    ));
}

pub(super) fn hook_net_attach(id: SimObjectId, local_key: u64) -> Ready {
    let edge = with_active(|state| {
        let owner = state.coordinator.current_unit.unwrap_or(SimUnitId(0));
        state
            .coordinator
            .world
            .net
            .attach_after_crossing(SimSocketId(id), owner, local_key)
    });
    hook_on_crossing(CrossingPoint::after(
        CrossingKind::WorldProviderOp(WorldProviderKind::Net, id),
        Some(id),
    ));
    edge
}

pub(super) fn hook_udp_create(
    opts: SimUdpCreateOpts,
) -> Result<(Vec<SimObjectId>, SimNetAddr), IoError> {
    let res = with_active(|state| {
        let count = usize::from(opts.members.max(1));
        let mut ids = Vec::with_capacity(count);
        for _ in 0..count {
            ids.push(state.coordinator.alloc_object_id());
        }
        let owner = state.coordinator.current_unit.unwrap_or(SimUnitId(0));
        let steer = if opts.steer_quic {
            SimUdpSteer::Quic
        } else {
            SimUdpSteer::Hash
        };
        let bound = state.coordinator.world.udp.create(
            ids.clone(),
            owner,
            SocketAddr::from(opts.endpoint),
            opts.bind,
            opts.slots,
            opts.slot_bytes,
            steer,
        )?;
        Ok((ids, SimNetAddr::from(bound)))
    });
    if let Ok((ref ids, _)) = res
        && let Some(&first) = ids.first()
    {
        hook_on_crossing(CrossingPoint::after(
            CrossingKind::WorldProviderOp(WorldProviderKind::Udp, first),
            Some(first),
        ));
    }
    res
}

pub(super) fn hook_udp_local_addr(id: SimObjectId) -> Result<SimNetAddr, IoError> {
    with_active(|state| {
        state
            .coordinator
            .world
            .udp
            .local_addr(id)
            .map(SimNetAddr::from)
    })
}

pub(super) fn hook_udp_send(
    id: SimObjectId,
    data: &[u8],
    packets: &[SimUdpTxDesc],
) -> Result<usize, IoError> {
    let res = with_active(|state| {
        let now = state.coordinator.now_world_ns;
        let mut batch = Vec::with_capacity(packets.len());
        for p in packets {
            let end = p.offset.saturating_add(p.len).min(data.len());
            let slice = if p.offset <= end {
                &data[p.offset..end]
            } else {
                &[]
            };
            batch.push((SocketAddr::from(p.to), p.ecn, slice));
        }
        let next_seq_base = &mut state.coordinator.next_event_seq;
        let (sent, wakes, scheduled) = state.coordinator.world.udp.send(id, now, &batch, || {
            let s = SimEventSeq(*next_seq_base);
            *next_seq_base += 1;
            s
        })?;
        for flight in scheduled {
            let arrive = flight.arrive_at_ns;
            let fseq = flight.seq;
            let obj = flight.target_binding.unwrap_or(id);
            state.coordinator.schedule_world_event_with_seq(
                arrive,
                EventDomain::WorldUdp,
                obj,
                fseq,
                None,
                move |_t_world| {
                    let wakes =
                        with_active(|st| st.coordinator.world.udp.deliver_flight(arrive, fseq));
                    apply_udp_wakes(wakes);
                },
            );
        }
        Ok((sent, wakes))
    });
    match res {
        Ok((sent, wakes)) => {
            apply_udp_wakes(wakes);
            hook_on_crossing(CrossingPoint::after(
                CrossingKind::WorldProviderOp(WorldProviderKind::Udp, id),
                Some(id),
            ));
            Ok(sent)
        }
        Err(err) => Err(err),
    }
}

pub(super) fn hook_udp_recv(
    id: SimObjectId,
    out_bytes: &mut [u8],
    max_packets: usize,
    waits: bool,
    token: u64,
) -> Result<Option<(usize, Vec<SimUdpRxDesc>)>, IoError> {
    let res = with_active(|state| {
        let unit = state.coordinator.current_unit;
        let got =
            state
                .coordinator
                .world
                .udp
                .recv(id, out_bytes, max_packets, waits, token, unit)?;
        Ok(got.map(|(written, recs)| {
            let descs = recs
                .into_iter()
                .map(|(peer, offset, len, appended, ecn)| SimUdpRxDesc {
                    peer: SimNetAddr::from(peer),
                    offset,
                    len,
                    appended,
                    ecn,
                })
                .collect();
            (written, descs)
        }))
    });
    if let Ok(Some(_)) = res {
        hook_on_crossing(CrossingPoint::after(
            CrossingKind::WorldProviderOp(WorldProviderKind::Udp, id),
            Some(id),
        ));
    }
    res
}

pub(super) fn hook_udp_abort(id: SimObjectId, token: u64) {
    with_active(|state| state.coordinator.world.udp.abort(id, token));
}

pub(super) fn hook_udp_release(id: SimObjectId) {
    with_active(|state| state.coordinator.world.udp.release(id));
}

pub(super) fn hook_udp_detach(id: SimObjectId) {
    with_active(|state| {
        state.coordinator.world.udp.detach_for_crossing(id);
    });
    hook_on_crossing(CrossingPoint::before(
        CrossingKind::WorldProviderOp(WorldProviderKind::Udp, id),
        Some(id),
    ));
}

pub(super) fn hook_udp_attach(id: SimObjectId) {
    let has_pending = with_active(|state| {
        let owner = state.coordinator.current_unit.unwrap_or(SimUnitId(0));
        state.coordinator.world.udp.attach_after_crossing(id, owner)
    });
    if has_pending && let Some(owner) = with_active(|st| st.coordinator.current_unit) {
        wake_sim_unit_key(owner);
    }
    hook_on_crossing(CrossingPoint::after(
        CrossingKind::WorldProviderOp(WorldProviderKind::Udp, id),
        Some(id),
    ));
}

pub(super) fn hook_fs_request(request: *mut Request, token: u64) -> Step {
    let (step, op_obj) = with_active(|state| {
        let now = state.coordinator.now_world_ns;
        let unit = state.coordinator.current_unit;
        // SAFETY: `request` follows the pinned Hirsel `Provider` callback contract.
        let (step, scheduled) = unsafe {
            state
                .coordinator
                .world
                .fs
                .handle_request(&mut *request, token, now, unit)
        };
        let obj = if let Some(sched) = scheduled {
            let tok = sched.token;
            let target_unit = sched.unit;
            let mount_obj = sched.mount.0;
            state.coordinator.schedule_world_event(
                sched.complete_at_ns,
                EventDomain::WorldFs,
                mount_obj,
                target_unit,
                move |_t_world| {
                    with_active(|st| st.coordinator.world.fs.mark_delayed_ready(tok));
                    if tok != 0 {
                        hirsel_core_ready(tok);
                    }
                    if let Some(u) = target_unit {
                        wake_sim_unit_key(u);
                    }
                },
            );
            None
        } else {
            // SAFETY: request is valid for reading its handle.
            let handle = unsafe { (*request).handle };
            Some(
                state
                    .coordinator
                    .world
                    .fs
                    .mount_for_dir(handle)
                    .map_or(SimObjectId(handle), |m| m.0),
            )
        };
        (step, obj)
    });
    if let Some(obj) = op_obj {
        hook_on_crossing(CrossingPoint::after(
            CrossingKind::WorldProviderOp(WorldProviderKind::Fs, obj),
            Some(obj),
        ));
    }
    step
}

pub(super) fn hook_fs_abort(_request: *mut Request, _token: u64, _reason: u8) -> Outcome {
    Outcome::default()
}
