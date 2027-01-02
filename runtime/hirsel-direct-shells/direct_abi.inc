type Outcome {
    value: u64,
    error: u64,
    written: u64,
    status: u8,
    kind: u8
}

type Allocation {
    ptr: u64,
    requested: u64,
    available: u64
}

type Growth {
    ptr: u64,
    available: u64
}

type Process {
    outcome: Outcome,
    input: u64,
    output: u64,
    err: u64
}

type StatOutcome {
    outcome: Outcome,
    inode: u64
}

type RequestRow {
    next: u64,
    id: u64,
    words: Inline[u64, 11],
    port_kind: u8,
    lifecycle: u8,
    payload_mode: u8,
    payload_fields: u8,
    dst_mode: u8,
    receipt_bytes: u8,
    data: u64,
    length: u64,
    dst: u64,
    room: u64,
    written: u64,
    reply: u64,
    secret: u64,
    completion: u64,
    prev: u64,
    waiter: u64,
    wake: u64,
    timer: u64,
    deadline: u64
}

type DirHandle {
    key: u64,
    peer: u64,
    kind: u64,
    rights: u64
}

type NetPortSlot {
    key: u64,
    peer: u64,
    kind: u64,
    state: u64
}

type ExecPortSlot {
    key: u64,
    peer: u64,
    notice: u64,
    reserved: u64
}

// A served half uses its otherwise unused descriptor watch for this ticket.
type SharedTicket {
    next: u64,
    prev: u64,
    head: u64,
    member: u64,
    unit: u64,
    port: u64,
    call: u64,
    embedded: bool,
}

type SharedHeads {
    receivers: u64,
    parked: u64,
    retired_udp: u64
}

type IoMember {
    state: u64,
    tail: u64,
    woken: u64,
    ticket: u64,
    head: u64,
    group: u64,
    unused: Inline[u64, 2]
}

type IoGroup {
    drain: u64,
    woken: u64,
    idle: u64,
    armed: u64,
    fired: u64,
    next: u64,
    poller: u64,
    fd: u64,
    members: u64,
    first: u64,
    ticket: Inline[u64, 10],
    unused: Inline[u64, 4]
}

type ValueLayout {
    size: u64,
    align: u64,
    logical: u64,
    clean: u64
}

type TaskLayout {
    input: ValueLayout,
    result: ValueLayout
}

type UnitEntry {
    bridge: fn(u64, u64, u64) -> u8 nowait,
    adapter: u64,
    layout: TaskLayout
}

type ScopeLists {
    net_scopes: u64,
    exec_scopes: u64,
    env_scopes: u64
}

type NetDenials {
    missing_rule: u64,
    has_last: u64,
    direction: u64,
    family: u64,
    hi: u64,
    lo: u64,
    port: u64
}

type PlacesEntry {
    run: fn(u64, u64, u64) -> u8 nowait
}

type Agreements {
    all: u64,
    shares: u64,
    buckets: u64,
    capacity: u64,
    count: u64
}

type KernelConfig {
    root_limit: u64,
    args: u64,
    args_len: u64,
    grants: u64,
    grants_len: u64,
    provider: u64,
    input: u64,
    diagnostic: u64,
    describe: u64,
    settings: u64
}

// Where a Place that the host runs writes its declared output: the host's log. `op` is the custody
// operation that started the Place, and 0 in a run that has standard streams of its own.
type LogTarget {
    op: u64
}

type LiveConfig {
    base: KernelConfig,
    run_lock: u64,
    handles: u64,
    next_handle: u64,
    resolver_fd: u64,
    resolver_nonce: Inline[u64, 2],
    resolver_lock: u64,
    unix_roots: u64,
    places_fd: u64,
    entry: PlacesEntry,
    agreements: Agreements,
    send_agreements: Agreements,
    handover: u64,
    handle_index: u64,
    net_denials: NetDenials,
    reserved_net: Inline[u64, 2],
    launcher_rights: u64,
    launch: u64,
    reactor_report: Inline[u64, 7],
    tls_cache: u64,
    // Compiled entries read this word at offset 408.
    entry_roots: u64,
    compiler_fd: u64,
    serving_start: u64,
    host_binding: u64,
    sockets: u64,
    stdout_spent: u64,
    grant_names: u64,
    tape_run: u64,
    secret_files: u64,
    secret_files_len: u64,
    file_chunks: Inline[u64, 18],
    file_count: u64,
    free_file: u64,
    log: LogTarget,
    live_launch: bool,
    clock_granted: bool
}

// One terminal line. `data` has room for 1025 bytes. `terminal` 1 reads /dev/tty and 0 fd 0.
type PromptLine {
    data: u64,
    terminal: u64,
    prompt: u64,
    prompt_len: u64,
    hidden: u64
}

// The trusted launcher's Exec binding resolves the logical call to a pinned
// plan and a private helper session. A virtual provider can never supply an
// fd. The loader owns the borrowed cwd and plan through finish, and reaps
// the helper on disconnect. The Proc alone owns the connected endpoint.
type ExecLoader {
    version: u64,
    prepare: fn(u64, u64, u64, u64) -> u64 nowait,
    finish: fn(u64) nowait
}

// One borrowed `{pointer, length}` span for each word of `policy_order`.
type PolicySpan {
    data: u64,
    size: u64
}

type PolicySlots {
    tls_send: PolicySpan,
    tls_serve: PolicySpan,
    mac: PolicySpan,
    verify: PolicySpan,
    kdf: PolicySpan,
    digest: PolicySpan,
    ed25519: PolicySpan,
    p256: PolicySpan,
    rsa: PolicySpan,
    mldsa: PolicySpan,
    chacha: PolicySpan,
    aes128: PolicySpan,
    aes256: PolicySpan,
    open_chacha: PolicySpan,
    open_aes128: PolicySpan,
    open_aes256: PolicySpan,
    wrap: PolicySpan,
    mtls: PolicySpan,
    single: PolicySpan,
    stdout_plain: PolicySpan,
    host_stdin: PolicySpan,
    kernel: PolicySpan
}

// A secret record is one designation: the common header, its policy, then this
// view. The record that admitted the bytes continues with their backing, the
// caches and the bytes, and stays allocated until the last view of them drops.
type SecretView {
    flags: u64,
    backing: u64,
    charge: u64,
    slots: PolicySlots
}

// `record` names the admitting record, whose designation is the backing's id.
// `layout` is zero for Bytes.
type SecretBacking {
    record: u64,
    data: u64,
    capacity: u64,
    views: u64,
    pins: u64,
    spent: u64,
    layout: Inline[u64, 4],
    cached: u64
}

// `target` is the descriptor (encoded as fd + 1), or the peer id at `port`.
// The high bits distinguish these handles from sockets, even across runs.
// `host` is the address of a host command's HostChild, and zero for every other record.
// A native Proc retains a partially received exit frame across withdrawals.
type ExecResource {
    next: u64,
    key: u64,
    kind: u64,
    port: u64,
    target: u64,
    cached: u64,
    id: u64,
    have: u64,
    wait_error: u64,
    loader: u64,
    token: u64,
    frame: Inline[u64, 4],
    host: u64,
    pool: u64
}
