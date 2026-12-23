# Hirsel core runtime

This package supplies the checked model and the bare core of the
[unified runtime](../README.md). Use the parent build and
law commands. The [static ELF harness](../tests/driver/unified.hirsel) links
[core checks](tests/native.c) and [provider replay](../tests/replay.c)
into the same process as containment, TLS, the reactor and the profiler.
The checked [reader](tests/reader/main.hirsel) consumes its output.

## Archive boundary

Core and the [kernel](../hirsel-rt-kernel) share one object on all three
targets. The [trace digest](../hirsel-rt-sim/bare/trace.hirsel) belongs to
the simulator. The [parity harness](../tests/driver/linux.hirsel) runs static Linux
x86-64 and arm64 binaries and a checked reader.

## Recording and replay

[Blocks](format.hirsel) encode the Format 36 little-endian HTB header,
canonical varints, sequence numbers and XXH3 checksums over tape ID plus
block bytes. The index tracks parent and spawn identities, terminal states,
opaque and pruned streams, and SHA-256 verified raw and shared blobs.
`prune` drops a subtree. `keep_epochs` orders root children by spawn index.
Both rebuild the blob stream from references in retained frames, including
nested shared values.

The [offline verifier](verify.hirsel) reads that index and the same frame
decoder without running a program. It checks nested blob references,
helper entries and outcomes, per-sender FIFO delivery, survivor releases,
and posted versions. The [causal graph](causality.hirsel) combines stream
order with spawn, join, message and register edges. A gap leaves dependent
checks unproven. Contradictions in intact evidence still take priority.
Witnesses contain structural positions and blob identifiers only.

[Frames](frames.hirsel), [units](units.hirsel) and [snapshots](snapshots.hirsel)
decode task changes, repeated choices, issues, deliveries, observations,
grants, continuations, take settlements, helper entries and ends.
`stream_blocks` writes root and helper blocks with task elision and DATA
chunk boundaries. `decode_stream` selects a stream. The helper cursor exposes its entry as
tag 0. Request and answer fields contain encoded bytes, including DATA
continuations. `step` checks the tag, gap, task and request before releasing
the answer. A mismatch persists. Seeking cannot extend the verified prefix.
The [semantic replay model](tape.hirsel) additionally tracks object,
wait and unit state and restores checkpoints without calling providers.

[Native recording](bare/record.hirsel) checks the identity, revision,
build, target, limits, arguments, requirements and supported grant
descriptors. Replay owns a copy of the input and checks every block
checksum and the final root boundary before entry. It compares each
request and the canonical block before exposing answer bytes. Divergence
returns 1. Damage, unsupported launch or an incompatible header returns 2.
Unsupported live launches return 103. XXH3 detects damage and binds frame
bytes to a tape ID. For untrusted inputs, `hirsel_core_os_replay_pinned`
checks a separately trusted SHA-256 digest of the complete file before entry.

The [writer](bare/tape_writer.hirsel) consumes a bounded queue of complete
blocks on its own thread. A full queue ends capture at the published prefix.
The launcher joins the writer after the guest exits and reports loss on
standard error. It never syncs the tape or substitutes an I/O failure for
the program's exit status.

The Linux x86-64 parity suite links the [output probe](tests/record_output.inc)
against the same runtime archive as the provider tests. To run just the
[output checks](../tests/driver/record_output.hirsel), use
`"$runner/host" "$runner/driver" record-output "$rt_build" "$out"`.
They check output and exit with capture off and on, private tape permissions,
no live writes during replay, and loss diagnostics for a missing directory
or a collision with an existing tape.

[Grants](bare/grants.hirsel) checks the ordered requirement rows, indices,
duplicate kinds, directory count, network rule and grant mask. [Operations](bare/operations.hirsel)
records choice, issue and completion for synchronous requests with up to
64 KiB of answer bytes. Replay uses recorded answers without calling live
providers. The recorded launch grants are Args, stdout, stderr, Clock,
Random, a read-only directory, Net listens, connects and UDP binds under a
multi-rule policy and Tasks. The recorder
refuses live-only Env, Secret and Compiler bindings before opening the tape.
Default `listen_with` and `connect_with` calls record and replay as `listen` and
`connect`. UDP opens and binds record too, with any buffer sizes. Tuned listens or
connects, UDP busy polling or timestamps, TCP option changes, statistics and stamped receives return
`Unsupported(RECORDING_UNSUPPORTED)` without a host call or a frame.

[Live launches](bare/bindings.hirsel) snapshot an exact comma-separated
Env allowlist. Wildcards and reserved prefixes are refused. Secret records
bind indexed parameter names, a `file:` source and a space-separated use policy.
Before Env or any source is read, startup refuses a Dir root that holds a source
file, by device and inode. Files must be nonempty private regular files of at most 1 MiB. The runtime
checks metadata on the open descriptor, accounts for the bytes, and wipes
them on last release and during cleanup after partial startup. MAC uses the
native SHA-256 blocks. [Use checks](bare/policy.hirsel) gate MAC, verify,
KDF, digest and wrap. [Wrapping](bare/wrap.hirsel) seals opaque payloads
using a fresh 32-byte salt, HKDF-SHA512 and ChaCha20-Poly1305.

[Hosted serving starts](bare/serving.hirsel) admit one entry with its lifecycle,
scratch and Front rights, encoded fields and activated registration. Each
is handed out once, only to a caller that presents the entry.

The Compiler grant binds an installed operations address and two SHA-256
worker image pins. The publication check requires matching Compiler and
Stdin handles, the installed grant address, compiler and checker identities
and the version 17 recipe digest. The installed ABI carries no separate
signature. Checked [closure admission](../../compiler/hirsel-code-admission/publication.hirsel),
prepared indexes and target compilation remain separate from this check.

[Network rules](bare/network.hirsel) select direction, family, CIDR and
inclusive ports. Public-only Connect checks address class and takes a fresh
host interface snapshot before dialing. UDP validates the complete batch
before sending. Linux Unix sockets use a pinned root and an exact relative
path. Unmatched endpoints, unsupported options and deadlines are refused.

[File operations](bare/files.hirsel) use pinned directory descriptors and
run-owned file designations. Linux opens beneath the grant with
`RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS`. A conflicting Secret inode is
refused before truncation, including through a hard link. Read-only slots
use the native NUL-prefixed `ro:` marker. The stat result carries size,
modification time, kind and inode.

[Helpers](bare/helpers.hirsel) handles serial UNIT_SPAWN calls through
a supplied descriptor index and spawn table. It packs a flat input for
a bridge, reserves bytes and steps, runs a separate kernel context, copies
the cause chain before teardown and verifies child END against parent
TAKE. The bridge profile supports owner-free inputs up to 32,000 bytes,
a word result, and handover frames without descriptor transfer.
The `format36` module reads and verifies unit streams without a scheduler.
[Schedule verification](schedule.hirsel) in `recorded` parses the simulator's root
manifest, checks dispatch order, advances the disk and TCP plans, checks
handover frames, and compares a recorded trace and scripted replay.

### Concurrent workers

[Worker groups](../hirsel-rt-sim/bare/workers.hirsel) use a Tasks grant and
the launch worker count. Each thread enters a separate kernel context.
The parent reserves all worker byte grants before launch and releases them
after joining. Use `hirsel_core_worker_event` for word channels, shared
cells, monotonic deadlines and handover frames. Clock, Random and other
supported synchronous requests use the worker context's normal provider.

The root header bound records the worker count. Each worker observation
uses Format 36 tag 8 with an explicit worker task ID, phase 0 and query 6.
The length-prefixed body starts with a crossing tag followed by eleven
little-endian words for worker count, stream sequence, ordinal, worker
predecessor, object, object predecessor, consumed send or joined end,
argument, expected word, observed word and preceding block chain. Handover
bytes follow. The chain starts at zero and folds each post-header block
checksum with XXH3 over the previous chain and checksum. Each operation
linearizes under the tape lock. Receives wait outside that lock. Replay
admits the recorded worker, checks the edge and performs the state change
only after agreement. Timers never sleep in replay. The checked
[verifier](../hirsel-rt-sim/trace.hirsel) validates the graph and rebuilds
the cell state and simulator digest.

[Scheduled tasks](../hirsel-rt-sim/bare/scheduled.hirsel) use the same
envelope when a recording launch sets the worker count. Task IDs follow
spawn order independently of physical threads. Tags 38, 39 and 40 record
spawn, completion and consumption. Tag 41 records a nonblocking join check. Posted and Latest commits and reads
use the cell predecessor and the observed word or checksum. Values with
ownership rows are refused. Out-of-order tasks yield their continuation
until their recorded crossing. Arbitrary memory accesses, asynchronous
abort/resume and transferred descriptors remain outside this model.

## Other native limits

- Embed startup binds the declared handles in parameter order for the
  synchronous transport installed through the entry's state pointer. It
  accepts Args, explicit Env, typed Secrets, named directory descriptors,
  absolute paths to existing directories, Process, Stderr, Clock, Random,
  Tasks, Telemetry and Net with Connect rules. Unsupported grant sources
  and network rules refuse startup. The generation owns the inputs until
  stop. Place readiness, dialer capture, the WebSocket server pump, live
  TLS and timeout enforcement remain open. Fingerprints handle
  UTF-8, key sorting, launch and revision projection, and ordinary escapes.
  Escaped keys and Unicode escape sequences are refused. The three
  operation tables contain native byte operations. They cannot serve as
  Rust function tables.
- The process entry still needs production launch rights, error rendering,
  foreign workers and full simulator and scripted scheduling support.
  Provider transport needs scheduler ingress, typed operation responses,
  cancellation, wakeup, packet and host handle integration.
- Flow stages run synchronously. Parallel workers, full owner step
  accounting and exact failure propagation across tasks remain open.
  Decode requires a linked component. Full settings, graph image and
  diagnostic handling remain open. Coverage marks and counters run,
  while complete model reports and worker lifecycle handling are pending.

## Checked model inventory

The original checked-model audit counted physical lines including comments, blank lines and inline tests at
`74dac7d1`. The filename inventory had 43,428 Rust lines in 139 files after
excluding test directories, test files, testdata, schedule_cases and rl6.
Following module declarations leaves 107 production-bearing files. The
2,701 lines of specifically requested kernel checks are separate from the
36,601 production-bearing lines. Another 4,126 lines belong to test-only
helpers, fixtures and laws. These historical counts exclude the new codec and native files.

| Area | Production-bearing Rust | Hirsel | Files here |
|---|---:|---:|---|
| Embed | 5,430 | 554 | [embed](embed.hirsel) |
| Providers | 6,298 | 638 | [ports](provide.hirsel), [socket parts](net.hirsel), [clock](clock_cell.hirsel) |
| Process | 1,819 | 264 | [entry](entry.hirsel), [startup](startup.hirsel) |
| Containment and work | 106 | 179 | [scopes and copy](work.hirsel), [bare exports](bare/contain.hirsel) |
| Kernel checks | 0 | 167 | [task heap](task_heap.hirsel), [returnable](returnable.hirsel) |
| Flow | 1,360 | 349 | [pipeline](flow.hirsel) |
| Decode and settings | 1,187 | 274 | [data_decode](data_decode.hirsel) |
| Law and coverage | 1,273 | 163 | [observation](law.hirsel), [coverage page](coverage_page.hirsel) |
| Simulation | 428 | 34 | [simulation](simulation.hirsel) |
| Tape | 18,700 | 449 | [tape](tape.hirsel) |
| Total | 36,601 | 3,071 | Includes 73 bare lines. Laws add 949 lines. |

### Symbol inventory

The tables cover the union across feature configurations. They identify
linker names and the original source for each contract. A `.rs` owner
names a file of the removed Rust hirsel-core-rt crate, last present at
commit 4fc651c0. The tables do not prove behavioral equivalence. The 86
Rust-ABI hooks listed afterward still need their callers migrated.

The [decode entry](../hirsel-native-host/decode.hirsel) supplies
`hirsel_core_data_decode` and the HDW seal, and imports
`hirsel_data_decode_component`. Its [settings](../hirsel-native-host/settings.hirsel)
half supplies `__hirsel_settings_bind` on every target except iOS.

| C function owner | Symbols |
|---|---|
| [Native launch](bare/record.hirsel) | `hirsel_core_os_run` |
| [Capability adapters](bare/grants.hirsel) | `hirsel_core_host_clock`, `hirsel_core_host_io`, `hirsel_core_host_listen`, `hirsel_core_secret_wrap` |
| contain.rs | `hirsel_core_contain_enter`, `hirsel_core_contain_leave` |
| coverage.rs | `hirsel_core_coverage_open`, `hirsel_core_coverage_outcome` |
| data_decode.rs | `__hirsel_decode_bound` |
| data_decode/native.rs | `hirsel_data_decode_admit`, `hirsel_data_decode_alloc`, `hirsel_data_decode_free`, `hirsel_data_decode_block` |
| destination.rs | `hirsel_core_dest_id` |
| embed/abi.rs | `hirsel_embed_v4_manifest`, `hirsel_embed_v4_start`, `hirsel_embed_archive_start`, `hirsel_embed_v4_dial`, `hirsel_embed_v4_hangup`, `hirsel_embed_v4_send`, `hirsel_embed_v4_recv`, `hirsel_embed_v4_wait`, `hirsel_embed_v4_stop` |
| embed/gate.rs | `hirsel_embed_gate_pause_empty_recv`, `hirsel_embed_gate_reads`, `hirsel_embed_gate_bytes`, `hirsel_embed_gate_inject` |
| embed/measure.rs | `hirsel_embed_harness_measure_fibers`, `hirsel_embed_harness_live_fibers` |
| embed/mod.rs | `__hirsel_default_embed`, `hirsel_embed_harness_manifest_fp` |
| flow/native.rs | `hirsel_core_flow`, `hirsel_core_flow_drop`, `hirsel_core_test_flow_run`, `hirsel_core_test_flow_run_pool` |
| host/settings.rs | `__hirsel_settings_install` |
| isa.rs | `hirsel_core_init_isa` |
| law.rs | `hirsel_core_law_witness`, `hirsel_core_law_observe` |
| law_reach.rs | `hirsel_core_law_reach_sites`, `hirsel_core_law_reach`, `hirsel_core_law_reach_loop` |
| process.rs | `hirsel_core_main_error`, `hirsel_core_front_session`, `hirsel_core_ingress_right`, `hirsel_core_seat_right`, `hirsel_core_lifecycle_session`, `hirsel_core_startup_scratch`, `hirsel_core_launch_target`, `hirsel_core_describe_emit`, `hirsel_core_test_run_scripted`, `hirsel_core_test_run_last`, `hirsel_core_run`, `hirsel_core_run_with_foreign`, `hirsel_core_test_io_sweep`, `hirsel_core_byte_grant`, `hirsel_core_args_len`, `hirsel_core_args_get` |
| provide.rs | `hirsel_core_provide_random`, `hirsel_core_provide_process`, `hirsel_core_process_trigger`, `hirsel_core_provide_dir`, `hirsel_core_provide_net`, `hirsel_core_provide_exec`, `hirsel_core_provide_stdout`, `hirsel_core_provide_stderr` |
| provide/clock.rs | `hirsel_core_provide_clock`, `hirsel_core_entry_sim_clock`, `hirsel_core_entry_sim_telemetry`, `hirsel_core_clock_idle`, `hirsel_core_clock_idle_armed`, `hirsel_core_clock_advance_to`, `hirsel_core_clock_advance_to_with_boot`, `hirsel_core_clock_set_wall` |
| provide/payload.rs | `hirsel_core_call_payload`, `hirsel_core_call_payload_prefix` |
| provide/random.rs | `hirsel_core_provide_random_tape`, `hirsel_core_entry_sim_random` |
| provide/transport.rs | `hirsel_core_port_next`, `hirsel_core_call_word`, `hirsel_core_call_secret`, `hirsel_core_port_fill`, `hirsel_core_port_reply` |
| provide/udp.rs | `hirsel_core_udp_fill_packets` |
| sim_world_entry.rs | `hirsel_core_entry_sim_net`, `hirsel_core_entry_sim_fs`, `hirsel_core_os_run_sim_world` |
| tape/run.rs | `hirsel_core_test_replay_provider_calls`, `hirsel_core_os_replay` |
| tape/run/start.rs | `hirsel_core_os_run_recording`, `hirsel_core_os_run_recording_with_units` |
| test_teardown.rs | `hirsel_core_test_db_teardown_register`, `hirsel_core_test_db_teardown` |

| Data owner | Symbols |
|---|---|
| embed/ops.rs | `hirsel_embed_net_ops`, `hirsel_embed_secret_ops`, `hirsel_embed_exec_ops` |
| isa.rs | `hirsel_core_isa_level` |
| lib.rs | `hirsel_core_prof_runtime` |
| sim_world_entry.rs | `hirsel_core_sim_world_runtime` |

The following hooks use Rust types or Rust calling conventions. Retire
their callers into the typed kernel, host and replay interfaces during
the cut. Exporting C functions with the same names would leave the
calling convention unresolved.

| Internal owner | Hooks |
|---|---|
| embed/mod.rs | `hirsel_rt_unit_conn_opened` |
| process.rs | `hirsel_rt_process_run_foreign`, `hirsel_rt_process_run_contained`, `hirsel_rt_process_run_pinned_root` |
| provide/cells.rs | `hirsel_rt_port_dir_rights`, `hirsel_rt_port_pinned` |
| provide/clock.rs | `hirsel_rt_port_clock_id`, `hirsel_rt_provider_retire_deadline`, `hirsel_rt_channel_clock_of`, `hirsel_rt_channel_clock_arm` |
| provide/net.rs | `hirsel_rt_port_exec`, `hirsel_rt_port_split_socket`, `hirsel_rt_port_join_socket`, `hirsel_rt_port_release_socket`, `hirsel_rt_port_grant_child`, `hirsel_rt_port_grant_live`, `hirsel_rt_port_track_derived_word`, `hirsel_rt_port_socket_live`, `hirsel_rt_port_socket_stamps`, `hirsel_rt_port_denials` |
| provide/net/detached.rs | `hirsel_rt_port_detach`, `hirsel_rt_port_detached_collect` |
| provide/random.rs | `hirsel_rt_port_fill_random` |
| provide/udp.rs | `hirsel_rt_port_release_udp` |
| tape/dir_grants/mounts.rs | `hirsel_rt_recording_served_dir` |
| tape/dispatch.rs | `hirsel_rt_recording_owns`, `hirsel_rt_recording_check_tasks`, `hirsel_rt_recording_active`, `hirsel_rt_recording_source`, `hirsel_rt_recording_net_rules`, `hirsel_rt_recording_exec_rules`, `hirsel_rt_recording_narrow_exec`, `hirsel_rt_recording_narrow_net` |
| tape/helper.rs | `hirsel_rt_helper_record`, `hirsel_rt_helper_replay_args` |
| tape/observations.rs | `hirsel_rt_recording_observe_handles`, `hirsel_rt_recording_observe_deadline` |
| tape/retirement.rs | `hirsel_rt_recording_pool_retirement`, `hirsel_rt_recording_register_udp_retirements`, `hirsel_rt_recording_close_udp_pool`, `hirsel_rt_recording_served_udp_pools` |
| tape/run/startup.rs | `hirsel_rt_recording_prepare_root`, `hirsel_rt_recording_finish_root` |
| tape/typed.rs | `hirsel_rt_recording_typed_socket`, `hirsel_rt_recording_socket_parts` |
| tape/units.rs | `hirsel_rt_recording_current_stream`, `hirsel_rt_recording_next_designation`, `hirsel_rt_recording_next_made`, `hirsel_rt_recording_conn_new`, `hirsel_rt_recording_client_new`, `hirsel_rt_recording_client_drop`, `hirsel_rt_recording_inbox_drop`, `hirsel_rt_recording_retained`, `hirsel_rt_recording_conn_freed`, `hirsel_rt_recording_send_item`, `hirsel_rt_recording_send`, `hirsel_rt_recording_cancel`, `hirsel_rt_recording_take` |
| tape/units/crossing.rs | `hirsel_rt_recording_depart`, `hirsel_rt_recording_settle` |
| tape/units/posted.rs | `hirsel_rt_recording_posted_new`, `hirsel_rt_recording_posted_reader`, `hirsel_rt_recording_posted_drop`, `hirsel_rt_recording_posted_publish`, `hirsel_rt_recording_posted_read`, `hirsel_rt_replay_posted_publish`, `hirsel_rt_replay_posted_read` |
| tape/units/replay.rs | `hirsel_rt_replay_cancel`, `hirsel_rt_replay_due`, `hirsel_rt_replay_refuse_take`, `hirsel_rt_replay_diverged_take`, `hirsel_rt_replay_keep_survivors`, `hirsel_rt_replay_drain_survivors`, `hirsel_rt_replay_withdraw_wins` |
| tape/units/replay/crossings.rs | `hirsel_rt_replay_spawn`, `hirsel_rt_replay_send` |
| tape/units/replay/shared.rs | `hirsel_rt_recording_shared_ready`, `hirsel_rt_recording_shared_taken`, `hirsel_rt_recording_shared_ready_due`, `hirsel_rt_recording_shared_taken_due`, `hirsel_rt_recording_shared_sent`, `hirsel_rt_recording_shared_sent_due`, `hirsel_rt_recording_shared_mismatch` |
| tape/units/shared.rs | `hirsel_rt_recording_shared_new` |
| tape/verdict.rs | `hirsel_rt_recording_format_verdict` |
| tape/writer.rs | `hirsel_rt_recording_flush` |
