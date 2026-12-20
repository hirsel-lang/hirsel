# Hirsel runtime kernel

Two compilation surfaces share this directory. The checked package owns typed
state transitions. The trusted [bare unit](bare/kernel.hirsel) builds a Linux
x86-64 SysV archive with **15 existing ABI definitions**. The production linker
still selects the Rust crates. Linking both definitions would be an error.

## Execution contracts

* [Funding](funding.hirsel) gives each Unit a unique domain and its root task
  owner 0. A payer names a slot in that domain. Enter debits the parent first.
  Leave forwards later block refunds and returns unused room. Widen checks both
  ancestry and domain. Cross-task credit waits for the owner's drain. Host
  `widen_unit_root` and `give_back_unit_root` operate on slot 0 and have no
  C export. The ceiling applies to capacity, including outstanding charges.
* [Failures](failures.hirsel) reserves 32 bytes once per cell. Ordinary isolates
  release the reserve on exit. Prepared calls reuse it. Catch transfers funding
  only when replacing an obligation cell. Cancellation and timeouts naming any
  active bound propagate after the saved chain.
* [Scheduler](scheduler.hirsel) moves whole Units between worker deques.
  Workers take their newest local Unit or steal the oldest from a peer. Within
  a Unit a single task runs at a time, in FIFO order. Polling a live child
  preserves its handle. A parked join retries after wake. A paid row crosses
  65,536-step slices without a second debit. The last user returns a nested
  account's residual even if its lexical owner left first.
* [Timers](timers.hirsel) orders exact deadlines then arm order, the ordering
  of the native indexed heap. Equal deadlines share a bucket. Cancellation
  unlinks in constant time. Insertion walks one bucket and next-deadline
  selection reads 64 heads regardless of the clock jump. Wait tickets reject
  stale wakes. The caller supplies clock samples and rechecks the queue on wake.
* [Messages](messages.hirsel) admits a ring at 64 + capacity × logical stride
  plus connection room. Channel entries cost zero additional bytes. Oversize
  gives the value back for Bounds cleanup. Waiting sends settle oldest first.
  A receive charges the destination before dequeue. Its moved payload owns
  that charge until refund. The caller supplies descriptor-derived costs.
* [Custody](custody.hirsel) uses pool-local node slots. A retained read pins
  the observed value through a swap. Posted starts at version 1. Latest is
  unversioned. Only the home can collect a remote last release. Held checks
  both the pool and all 32 witness bytes before moving the payload. Origin
  records image and recipe identity. The loader must keep that image pinned.

These transitions assume exclusive access during a commit and trusted, unique
Unit and pool IDs. The checked structures use ordinary Hirsel collections.
Task, payer and step slots live for the run. Physical allocation, bounded slot
recycling, guest layout, resumable destruction, provider commits and concurrent
publication remain integration work. The checked laws do not measure overhead
or exercise native thread interleavings. UTF-8 validation already lives in
`core/core/string.hirsel`. There is no UTF-8 validator export in either crate.

## Build and exercise

Run here with an installed Hirsel kit. The package manifest deliberately
excludes the two private-kernel sources. The ordinary checker rejects that mode.

```sh
hirsel fmt --check .
hirsel check .
hirsel test . --filter /laws/ -j 2 --test-timeout 300 --rerun
```

Build `compiler/hirsel-runtime-build` from compiler commit `0a510f23` with
its pinned seed. Set `RT_BUILD` to that executable. The second Hirsel object
is an independent consumer. It defines only the test process's overflow stop
and its probes. The normal entry exits 0 after 32 checks. The overflow entry
must exit 73 through the imported stop. Neither entry needs libc.

```sh
set -eu
d=$(mktemp -d)
"$RT_BUILD" --runtime-build --emit=archive < bare/kernel.hirsel > "$d/kernel.a"
"$RT_BUILD" --runtime-build --emit=obj < tests/bare.hirsel > "$d/laws.o"
ld -z noexecstack -e hirsel_core_kernel_laws "$d/laws.o" "$d/kernel.a" -o "$d/laws"
"$d/laws"
ld -z noexecstack -e hirsel_core_overflow_law "$d/laws.o" "$d/kernel.a" -o "$d/overflow"
status=0
"$d/overflow" || status=$?
test "$status" -eq 73
```

## ABI map

At `bb138ea0`, the two source trees define 301 functions and five data
symbols across configurations. This counts explicit unmangled definitions,
including feature-gated hooks, excluding test doubles and extern declarations.
Of 526 prefixed names in [native_imports](../../crates/hirsel-core-ids/src/native_import.rs),
203 belong to rt-kernel and 44 to core-rt. The remaining 279 belong outside
this definition set. The six extern declarations here are `capability_handle`,
`capability_provider`, `host_clock`, `media_drop`, `socket_drop` and `data_decode`.

Every name below omits `hirsel_core_`. **B** is an emitted ABI function,
**S** has checked state logic only, **R** remains native. The last column
covers definitions outside the compiler's native import table. A row's
dependency describes the remaining work for that group.

| State and dependency | Native imports | Other definitions |
|---|---|---|
| B · prepared key lanes and 40-byte scratch | map_hash_add_bytes map_hash_add_word map_hash_bytes map_hash_finish map_hash_start map_hash_word map_strong_bytes map_strong_start map_strong_word | |
| B · scalar memory | cause_next cause_value compare_bytes | ct_erase foreign_deliver_float |
| B · relaxed fetch-add and imported count_overflow | shared_share | |
| S · payer pointers, capacity returns, refund events | limit_enter limit_exit widen give_back | refund refunds_drain |
| S · obligation cells and unwind frames | isolate_catch isolate_enter isolate_leave reserve_catch reserve_drop reserve_enter reserve_leave reserve_new reserve_refill | |
| S · task frames, continuations and event commits | cancel check_cancel join join_rec spawn try_join | |
| S · bound slots, work descriptors and checkpoints | step_enter_at step_enter_clamped step_leave step_remaining work_begin work_next | step_enter |
| S · pinned queue, transfers and waiter registration | channel_depth channel_new channel_sender receive receive_rec receive_until receiver_drop receiver_release send sender_drop try_receive try_send | |
| S · port arrivals, atomic room reservation and packing | client_drop conn_client conn_new conn_receive conn_receive_rec conn_receive_until conn_send conn_send_rec inbox_drop | |
| S · Arc commits and drain | latest_drop latest_handle latest_new latest_publish latest_read latest_release | |
| S · lock, version publication, home accounting and replay | posted_new posted_publish posted_publisher_drop posted_read posted_read_if_newer posted_reader posted_reader_drop shared_new shared_release | |
| S · erased payload layout and pinned cleanup recipe | held_new held_take resource_origin | |
| R · block, frame and region allocation | admit_lent_frame alloc alloc_admitted alloc_byte_head alloc_byte_tail alloc_file_buffer alloc_file_partner alloc_private_bytes frame_admit frame_refund free_box free_value grow_cold grow_small_bytes promote_frame_list region_close region_lower_charge region_refill region_slot_alloc text_copy_in | block_payer context_free context_new free region_alloc region_open |
| R · counted ownership, replay and run stops | arc_decrement_for_replay arc_initialized arc_released arc_shared arc_unwrapped count_overflow counted_init null_walk release release_buffer release_buffer_enqueue share try_unwrap | |
| R · causes, literal owners and failure delivery | cause_owner causes_drop drop_frozen_bytes drop_static_strings fail_causes raise raise_assert_message raise_builtin raise_capacity raise_string raise_unwrap release_static_bytes share_static_frozen static_frozen static_string | causes_take |
| R · finalizers and staged destruction | finalizer_begin finalizer_end held_drop held_release private_resource_alloc resource_alloc resource_release resource_stage task_drop task_release | resource_free |
| R · executable mapping, code pins and dispatch | code_activate code_bind code_dispatch_begin code_dispatch_end code_drop code_identity code_load code_revision code_share code_slot_drop code_slot_new instance_drop | |
| R · stack switch, TLS, foreign thunks and I/O wake | foreign_cleanup frame_record glue_cut glue_mark glue_pop glue_push stack_out transfer | foreign_call foreign_empty foreign_stack foreign_wait ready stack_reserve task_bind task_start |
| R · worker affinity, core loans and helper launch | cores_available cores_drop cores_split spawn_unit spawn_unit_on | |
| R · metering windows and refusal chain | step_catch step_out work_open work_progress work_steps | |
| R · object layout and destination cursors | clone_locator finish_builder freeze_span locator_element locator_field locator_step seal_builder seq_index_element sequence_offsets | |
| R · stream builder and writer descriptors | build_stream writer_append writer_case writer_close_sequence writer_close_text writer_completed writer_emit_leaf writer_emit_plain writer_field writer_field_scalar writer_field_value writer_finish_record writer_last writer_plain writer_push writer_scalar | |
| R · telemetry, profiling and charge observation | observe_charge prof_count prof_link prof_mark prof_unit_state telemetry_add telemetry_cell telemetry_close telemetry_drain telemetry_emit telemetry_open | memory_checkpoint memory_report peak_charge |
| R · testing and timing hooks | test_inline_admission test_probe_admission | law_timing_init test_cores_root_drop test_cores_root_new test_hold test_ready_wait_backing test_step_observe test_step_report test_sweep_begin test_sweep_end test_sweep_room |
| R · core-rt launch, CPU discovery and global identity | args_get args_len byte_grant describe_emit dest_id front_session ingress_right isa_level launch_target lifecycle_session seat_right startup_scratch | init_isa main_error prof_runtime run run_with_foreign |
| R · core-rt containment and flow execution | contain_enter contain_leave flow flow_drop | test_flow_run test_flow_run_pool |
| R · core-rt provided clocks and idle detection | clock_advance_to clock_advance_to_with_boot clock_idle clock_idle_armed clock_set_wall provide_clock | entry_sim_clock entry_sim_telemetry |
| R · core-rt transport, grants and provider calls | call_payload call_payload_prefix call_secret call_word port_fill port_next port_reply process_trigger provide_dir provide_exec provide_net provide_process provide_random provide_random_tape provide_stderr provide_stdout udp_fill_packets | entry_sim_random |
| R · core-rt simulation, tape, instrumentation and teardown | law_observe law_reach law_reach_loop law_witness test_db_teardown | coverage_open coverage_outcome entry_sim_fs entry_sim_net law_reach_sites os_replay os_run_recording os_run_recording_with_units os_run_sim_world sim_world_runtime test_db_teardown_register test_io_sweep test_replay_provider_calls test_run_last test_run_scripted |

### Compiler requirements

* The bare compiler already supports raw reads, writes, copy, ordered atomics,
  fences, Linux syscalls and direct word calls. The archive's only undefined
  symbol is the nonreturning `hirsel_core_count_overflow`. Its additional
  visible `hirsel_core_kernel_hash` helper is internal to the translation unit
  by convention. Give private helpers local ELF binding when available.
* Preserve the prepared map lanes at Context offsets 64 and 96, the cause
  at cell offset 0, next at 32 and Shared count at node offset 0. Compare
  returns signed order in AL. Float delivery uses IEEE bits in memory.
  Keep explicit erase stores non-elidable if an optimizer is added.
* Add SysV aggregate passing and returns, including two-register Resize,
  hidden result pointers for Allocation and stack-passed ValueLayout.
  Preserve narrow integer and boolean widths. Add indirect calls for entry,
  drop, poll, foreign and continuation recipes. Foreign FP register arguments
  and results need typed calls or compiler-created thunks.
* Support addressable data symbols (cause_owner, foreign_empty, isa_level,
  prof_runtime, sim_world_runtime), TLS, nonreturning transfers, stack guards
  and save/restore of stack and callee-saved registers. The checked package
  needs runtime-independent lowering of records, lists, sums and ownership
  before these state machines can live below the runtime they currently use.
  Keep provider and tape event boundaries when replacing the native callers.
