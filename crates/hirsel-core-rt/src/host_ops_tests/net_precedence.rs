use crate::provide::{
    hirsel_core_call_word, hirsel_core_port_next, hirsel_core_port_reply, hirsel_core_provide_net,
};
use hirsel_core_net::tcp_options::RxStampAbi;
use hirsel_rt_host::{
    host_file,
    net::{
        hirsel_core_host_connect, hirsel_core_host_recv_bounded, hirsel_core_host_recv_stamped,
        hirsel_core_socket_drop,
    },
};
use hirsel_rt_kernel::{
    Context,
    abi_tasks::{hirsel_core_join, hirsel_core_spawn},
    cause, causes, context, object_abi,
    provider::{Buffer, IoError, Outcome},
    tasks::{
        self,
        layout::{TaskLayout, ValueLayout},
    },
};
use std::{ptr, sync::atomic::Ordering};

unsafe fn run_net_precedence_task(mut body: impl FnMut(*mut Context)) {
    type Body<'a> = &'a mut dyn FnMut(*mut Context);
    unsafe extern "C" fn root(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: `run_net_precedence_task` pins the closure until `run_root` returns.
        unsafe { (**input.cast::<*mut Body<'_>>())(context) };
        0
    }
    let mut ctx = context::new(2 << 20);
    let mut files = host_file::Files::default();
    ctx.host_files = files.handle().into();
    causes::task_start(&mut ctx).unwrap();
    let mut dyn_body: Body<'_> = &mut body;
    let mut input: *mut Body<'_> = &mut dyn_body;
    // SAFETY: the closure and context stay pinned for the cooperative run.
    let status = unsafe {
        tasks::run_root(
            &mut ctx,
            root,
            (&raw mut input).cast(),
            ptr::null_mut(),
            size_of::<*mut Body<'_>>(),
            0,
            tasks::SchedulerProvider::default(),
        )
    };
    assert_eq!(status, 0);
    // SAFETY: all test sockets were dropped before exit.
    unsafe { files.close_all(&mut ctx) };
}

unsafe fn open_served_net_socket(context: *mut Context) -> (u64, u64, u64) {
    unsafe extern "C" fn connect_task(
        context: *mut Context,
        result: *mut u8,
        input: *mut u8,
    ) -> u8 {
        // SAFETY: parent pins the Net grant handle and result slot until join.
        unsafe {
            let net_grant = input.cast::<u64>().read();
            let got =
                hirsel_core_host_connect(context, net_grant, 0, 0, 0x7f00_0001, 80, 0, 0, 0, 0);
            assert_eq!(got.error, IoError::OK);
            result.cast::<u64>().write(got.value);
        }
        0
    }

    let scalar = ValueLayout {
        bytes: 8,
        align: 8,
        logical: 8,
        clean: None,
    };
    // SAFETY: caller runs inside an initialized task context.
    unsafe {
        let pair = hirsel_core_provide_net(context, 65536, 0);
        assert_eq!(pair.status, 0);
        let (net_grant, served) = (pair.value, pair.written);
        let mut arg = net_grant;
        let layout = TaskLayout {
            input: scalar,
            result: scalar,
        };
        let spawned = hirsel_core_spawn(
            context,
            0,
            65536,
            (&raw mut arg).cast(),
            connect_task,
            layout,
            0,
        );
        assert!(!spawned.task.is_null());

        const NET_CONNECT: u64 = 0;
        const R_SOCKET: u64 = 9;
        let next = hirsel_core_port_next(context, served, 0);
        assert_eq!((next.status, next.written), (0, 1));
        assert_eq!(
            hirsel_core_call_word(context, next.value, 0, 0).value,
            NET_CONNECT
        );
        let replied = hirsel_core_port_reply(
            context,
            served,
            next.value,
            R_SOCKET,
            8,
            0,
            0,
            0x7f00_0001,
            80,
            0,
            0,
        );
        assert_eq!((replied.status, replied.value), (0, 0));

        let mut socket = 0u64;
        let joined = hirsel_core_join(context, spawned.task, (&raw mut socket).cast(), 0);
        assert_eq!(joined.status, 0);
        (net_grant, served, socket)
    }
}

#[test]
fn cancelled_zero_room_stream_recv_reports_cancelled_not_no_space() {
    // SAFETY: runs inside a self-contained cooperative task context.
    unsafe {
        for (max_receive, site, label) in
            [(0u64, 41u64, "max_receive=0"), (4u64, 42u64, "full buffer")]
        {
            run_net_precedence_task(|ctx| {
                let (_net_grant, _served, socket) = open_served_net_socket(ctx);
                let mut bytes = [0x5au8; 4];
                let mut full = Buffer {
                    data: bytes.as_mut_ptr(),
                    len: 4,
                    capacity: 4,
                };
                let no_space =
                    hirsel_core_host_recv_bounded(ctx, socket, &mut full, max_receive, 0, 0, 0, 40);
                assert_eq!(
                    (no_space.status, no_space.error),
                    (0, IoError { tag: 14, code: 0 }),
                    "control: uncancelled zero-room recv returns NoSpace ({label})"
                );

                (*ctx).cancel_requested.store(true, Ordering::Release);
                let cancelled = hirsel_core_host_recv_bounded(
                    ctx,
                    socket,
                    &mut full,
                    max_receive,
                    0,
                    0,
                    0,
                    site,
                );
                assert_eq!(
                    (cancelled.status, cancelled.error),
                    (Outcome::CANCELLED.status, IoError::OK),
                    "cancellation must precede NoSpace ({label})"
                );
                hirsel_core_socket_drop(ctx, socket);
            });
        }
    }
}

#[test]
fn withdrawn_zero_room_stream_recv_reports_withdrawn_not_no_space() {
    // SAFETY: runs inside a self-contained cooperative task context.
    unsafe {
        for (stamped_op, site, label) in [
            (false, 51u64, "recv_bounded"),
            (true, 52u64, "recv_stamped"),
        ] {
            run_net_precedence_task(|ctx| {
                (*ctx).limit_enter(1 << 18).unwrap();
                let (_net_grant, _served, socket) = open_served_net_socket(ctx);
                // Exiting the owning limit withdraws the served Net port while the
                // caller still holds `socket`.
                object_abi::hirsel_core_limit_exit(ctx);

                let mut bytes = [0x5au8; 4];
                let mut full = Buffer {
                    data: bytes.as_mut_ptr(),
                    len: 4,
                    capacity: 4,
                };
                let out = if stamped_op {
                    let mut stamp = RxStampAbi::encode(None);
                    hirsel_core_host_recv_stamped(
                        ctx, socket, &mut full, 0, 0, 0, 0, &mut stamp, site,
                    )
                } else {
                    hirsel_core_host_recv_bounded(ctx, socket, &mut full, 0, 0, 0, 0, site)
                };
                assert_eq!(
                    (out.status, out.error),
                    (Outcome::CANCELLED.status, IoError::OK),
                    "withdrawal must precede NoSpace on {label}"
                );
                let chain = object_abi::hirsel_core_causes_take(ctx);
                assert!(
                    !chain.is_null(),
                    "withdrawn {label} must record a Bounds cause"
                );
                let refusal = &*object_abi::hirsel_core_cause_value(chain);
                assert_eq!((refusal.kind(), refusal.site), (cause::BOUNDS, site));
                object_abi::hirsel_core_causes_drop(chain);

                hirsel_core_socket_drop(ctx, socket);
            });
        }
    }
}
