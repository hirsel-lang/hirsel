import Foundation

private let frameHeader = 12
/// Runner refuses a `socket.max_frame` below this, so every Piece but the last carries at least
/// `pieceFrameFloor - pieceHeader` record bytes.
private let pieceFrameFloor: UInt64 = 41_248
private let pieceHeader: UInt64 = 24

/// The largest record whose frames, sent back to back, fit `room`: a record past the frame floor
/// may arrive as Pieces, each adding its header.
private func recordOfferWithin(_ room: UInt64) -> UInt64 {
    guard room > pieceFrameFloor else { return room }
    let full = room / pieceFrameFloor
    return max(pieceFrameFloor, full * (pieceFrameFloor - pieceHeader), room - pieceHeader * (full + 1))
}

private extension Budget {
    static var zero: Self { Self(bytes: 0, work: 0) }

    func fits(_ limit: Self) -> Bool { bytes <= limit.bytes && work <= limit.work }

    static func + (a: Self, b: Self) -> Self {
        let (bytes, byteOverflow) = a.bytes.addingReportingOverflow(b.bytes)
        let (work, workOverflow) = a.work.addingReportingOverflow(b.work)
        return Self(bytes: byteOverflow ? .max : bytes, work: workOverflow ? .max : work)
    }

    static func - (a: Self, b: Self) -> Self {
        Self(bytes: a.bytes - b.bytes, work: a.work - b.work)
    }
}

private struct LiveSubscription: Sendable {
    let wire: UInt32
    var established = false
    var denied = false
    var roster: Roster?
}

private struct Subscription: Sendable {
    let handle: UInt32
    let entry: Int
    let arguments: Data
    var live: LiveSubscription?
    var playback: RoomPlayback?
}

struct Roster: Sendable {
    let hi: UInt64
    let lo: UInt64
    var revision: UInt64
    var snapshotRevision: UInt64?
    var seat: UInt32?
    var members: Set<UInt32>
}

private struct Lane: Sendable {
    let stream: StreamId
    var position: UInt64 = 0
    var occupied = false
}

private enum SendAttempt: Sendable, Equatable {
    case initial
    case replay
}

private enum IntentState: Sendable {
    case unsent
    case sendingLocal
    case sendingStream(lane: UInt64, position: UInt64, attempt: SendAttempt)
    case retryStream(lane: UInt64, position: UInt64)
    case publishing(IntentPhase)
}

private struct Intent: Sendable {
    let id: Data
    let order: UInt64
    let entry: Int
    let argument: Data
    let deadline: UInt32
    var state: IntentState = .unsent

    var visiblePhase: IntentPhase {
        switch state {
        case .unsent, .sendingLocal: return .queued
        case let .sendingStream(_, position, _): return .sent(position)
        case let .retryStream(_, position): return .persisted(position)
        case let .publishing(phase): return phase
        }
    }

    var isSettling: Bool {
        if case .publishing = state { return true }
        return false
    }

    var isWaiting: Bool {
        if case .unsent = state { return true }
        return false
    }

    var isDispatchable: Bool {
        switch state {
        case .unsent, .retryStream: return true
        default: return false
        }
    }
}

private struct Unit: Sendable {
    let publication: Publication
    let budget: Budget
    let fates: [Fate]
}

private struct LiveConnection: Sendable {
    let attempt: UInt64
    let recordOffer: UInt32
    let store: StoreId
    let branch: UInt32
    let sample: UInt64
    let retention: UInt64
    let itemLimit: UInt32
    let argumentLimit: UInt64
    let creditEpoch: UInt64
    var clockSample: UInt64? = nil
    var entries: [Entry] = []
    var version: UInt64? = nil
    var credit: CallCredit
    var spentCalls: UInt64 = 0
    var spentBytes: UInt64 = 0
    var window: WindowWant?
    /// The room `Send` frames this connection may have written, and those it has.
    var sendCredit: UInt64 = 0
    var sends: UInt64 = 0

    mutating func advance(_ current: UInt64) throws {
        if let version, current < version { throw HirselCodecError.invalidTag }
        version = current
    }
}

private enum Phase: Sendable {
    case idle
    case awaitingCredential
    case dialing(attempt: UInt64)
    case awaitingWelcome(attempt: UInt64, window: WindowWant, recordOffer: UInt32)
    case placing(LiveConnection)
    case ready(LiveConnection)
    case offline
    case ended

    var attempt: UInt64? {
        switch self {
        case .idle, .awaitingCredential, .offline, .ended: return nil
        case let .dialing(attempt): return attempt
        case let .awaitingWelcome(attempt, _, _): return attempt
        case let .placing(conn), let .ready(conn): return conn.attempt
        }
    }

    var recordOffer: UInt32 {
        switch self {
        case let .awaitingWelcome(_, _, offer): return offer
        case let .placing(conn), let .ready(conn): return conn.recordOffer
        default: return 0
        }
    }
}

public enum HandshakeRefusal: Error, Equatable, Sendable {
    case subjectTooLong(limit: UInt64, actual: UInt64)
    case behind(StorePosition)
    case bookmarkReset
}

public enum ReconnectOutcome: Equatable, Sendable {
    case transient
    case refreshCredential
    case bindingRevoked
    case connectDenied
    case incompatible(UInt32)
}

public struct ClientState: Sendable {
    public static func classifyClose(welcomed: Bool, code: UInt32) -> ReconnectOutcome {
        switch code {
        case 4403: return .connectDenied
        case 4401: return .refreshCredential
        case 4402: return .bindingRevoked
        case 1008 where !welcomed: return .refreshCredential
        case 1002, 1003, 1007, 1008, 1009, 4404, 4405: return .incompatible(code)
        default: return .transient
        }
    }

    public private(set) var handshakeRefusal: HandshakeRefusal?
    public private(set) var bookmark: StorePosition?
    package var awaitingWelcome: Bool {
        switch phase {
        case .awaitingCredential, .dialing, .awaitingWelcome: return true
        default: return false
        }
    }

    private let place: PlaceConfiguration
    private let nonce: UInt64
    private var phase: Phase = .idle
    private var nextOperation: UInt64 = 1
    private var inFlight: [UInt64: DriverRequest] = [:]
    private var credential: Data?
    private var refusedCredential: Data?
    private var refreshingCredential = false
    private var caller: Caller?
    private var subscriptions: [Subscription] = []
    private var nextWire: UInt64 = 1
    private var intents: [Intent] = []
    private var lanes: [UInt64: Lane] = [:]
    private var nextLane: UInt64 = 0
    private var nextIntent: UInt64 = 1
    private var open: Open?
    /// The stream whose latest position the host asked for, and whether this connection carries
    /// the ask. One is outstanding at a time.
    private var latest: (stream: StreamId, sent: Bool)?
    private var queued: [Unit] = []
    private var used: Budget = .zero
    private var held: [UInt64: Budget] = [:]
    private var nextPage: UInt64 = 1

    private var frameLimit = 262_144

    /// Set by a driver that answers `.clock` only once it has read everything its connection
    /// holds. Every call then waits for that answer, so one submitted after an unread Close is
    /// still unsent when the loss arrives.
    package var readsFirst = false

    public init(place: PlaceConfiguration, nonce: UInt64) {
        self.place = place
        self.nonce = nonce
    }

    public var canReceive: Bool {
        phase.attempt != nil && queued.isEmpty && held.isEmpty
    }

    /// Whether the budget holds this read-ahead beside the pages the host has not released.
    package func canReadAhead(bytes: Int, frames: Int) -> Bool {
        guard let open, !awaitingWelcome else { return false }
        return (used + Budget(bytes: UInt64(bytes), work: UInt64(frames))).fits(open.hard - open.reserve)
    }

    public var receiveLimit: Int {
        guard let open else { return frameLimit }
        return min(frameLimit, Int(open.hard.bytes - open.reserve.bytes))
    }

    /// The largest Batch carrying a Complete this connection takes, whole or from Pieces: the
    /// offer its Hello made.
    public var recordLimit: Int { Int(phase.recordOffer) }

    private var provisionedOffer: UInt32 {
        guard let open else { return 0 }
        return UInt32(clamping: recordOfferWithin(open.hard.bytes - open.reserve.bytes))
    }

    public var isEnded: Bool {
        if case .ended = phase { return true }
        return false
    }

    public var isOffline: Bool {
        if case .offline = phase { return true }
        return false
    }

    public private(set) var lastCloseCode: UInt32?
    public private(set) var lastReconnectOutcome: ReconnectOutcome?

    public var pendingIDs: [Data] { intents.map(\.id) }

    var hasLatest: Bool { latest != nil }

    func roomRoster(_ handle: UInt32) -> Roster? {
        subscriptions.first { $0.handle == handle }?.live?.roster
    }

    package mutating func playout(_ handle: UInt32, want: Want, rate: UInt32, minDelayUs: UInt32,
                                  maxDelayUs: UInt32, history: Int, id: UUID, tick: @escaping @Sendable (Data) throws -> UInt32) throws {
        guard let index = subscriptions.firstIndex(where: { $0.handle == handle }),
              place.entries[subscriptions[index].entry].want == want,
              place.entries[subscriptions[index].entry].kind == .room else { throw HirselCodecError.invalidTag }
        subscriptions[index].playback = try RoomPlayback(rate: rate, minDelayUs: minDelayUs, maxDelayUs: maxDelayUs,
                                                         history: history, id: id, tick: tick)
    }

    package mutating func roomSample(_ handle: UInt32, id: UUID, peer: UInt32, nowUs: UInt64) -> RoomSample<Data>? {
        guard let index = subscriptions.firstIndex(where: { $0.handle == handle }),
              subscriptions[index].playback?.id == id else { return nil }
        return subscriptions[index].playback?.sample(peer, at: nowUs)
    }

    public var pending: [PendingIntent] {
        intents.map { intent in
            PendingIntent(
                intent: intent.id, queue: Data(), order: intent.order, entry: place.entries[intent.entry].want,
                arguments: intent.argument, phase: intent.visiblePhase
            )
        }
    }

    public static func step(_ prior: Self, _ input: StepInput) -> (Self, StepOutput) {
        step(prior, input, arrivalUs: 0)
    }

    package static func step(_ prior: Self, _ input: StepInput, arrivalUs: UInt64,
                             fromPeer: Bool = true) -> (Self, StepOutput) {
        var state = prior
        var effects: [StepEffect] = []
        var pull: PullResult?
        var refusal: EndReason?
        do {
            switch input {
            case let .host(command):
                (pull, refusal) = try state.command(command, &effects)
            case let .completed(operation, completion):
                try state.complete(operation, completion, &effects)
            case let .received(attempt, frame):
                if attempt == state.phase.attempt { try state.receive(frame, arrivalUs, &effects) }
            case let .lost(attempt, code):
                if attempt == state.phase.attempt { try state.lost(code, &effects, fromPeer: fromPeer) }
            case .leaseLost:
                break
            }
        } catch {
            state = prior
            effects.removeAll()
            state.end(.malformed, &effects)
        }
        return (state, StepOutput(effects: effects, pull: pull, refusal: refusal))
    }

    private mutating func effect(_ request: DriverRequest, _ effects: inout [StepEffect]) -> UInt64 {
        let id = nextOperation
        nextOperation += 1
        inFlight[id] = request
        effects.append(StepEffect(operation: id, request: request))
        return id
    }

    private mutating func send(_ frame: Frame, _ effects: inout [StepEffect]) {
        _ = effect(.send(frame), &effects)
    }

    private mutating func command(_ command: HostCommand, _ effects: inout [StepEffect]) throws -> (PullResult?, EndReason?) {
        switch command {
        case let .open(config):
            guard case .idle = phase else { return (nil, .closed) }
            if let capability = config.required.first(where: { $0 == .crashDurable }) {
                return (nil, .capabilityUnavailable(capability))
            }
            guard config.reserve.work > 0, config.reserve.fits(config.hard),
                  Int(exactly: config.hard.bytes) != nil, Int(exactly: config.hard.work) != nil,
                  config.hard.work > config.reserve.work, config.hard.bytes > config.reserve.bytes
            else { return (nil, .malformed) }
            open = config
            phase = .awaitingCredential
            _ = effect(.credential, &effects)
        case let .pull(budget):
            guard let head = queued.first else { return (.empty, nil) }
            guard head.budget.fits(budget) else { return (.needBudget(head.budget), nil) }
            queued.removeFirst()
            let ids = Set(head.fates.map(\.intent))
            intents.removeAll { ids.contains($0.id) }
            let id = nextPage
            nextPage += 1
            held[id] = head.budget
            return (.page(Page(id: id, unit: head.publication)), nil)
        case let .release(id):
            if let size = held.removeValue(forKey: id) { used = used - size }
        case .close:
            end(.closed, &effects)
        case .reconnect:
            if phase.attempt != nil {
                try lost(1006, &effects, fromPeer: false)
                _ = effect(.hangup, &effects)
            }
            guard case .offline = phase else { return (nil, nil) }
            handshakeRefusal = nil
            phase = .awaitingCredential
            _ = effect(.credential, &effects)
        default:
            guard let open, !isEnded else { return (nil, .closed) }
            switch command {
            // This port stores no intent: a call names a deadline and no queue.
            case let .call(id, want, argument, limit, queue):
                guard let entry = entryIndex(want), place.entries[entry].kind.acceptsCall,
                      !intents.contains(where: { $0.id == id }), let deadline = limit, deadline > 0, queue.isEmpty
                else { return (nil, .malformed) }
                let bytes = intents.reduce(UInt64(argument.count + id.count)) {
                    $0 + UInt64($1.argument.count + $1.id.count)
                }
                guard UInt64(intents.count) < open.reserve.work, bytes <= open.hard.bytes - open.reserve.bytes
                else { return (nil, .capacity(CapacityEnd(required: Budget(bytes: bytes, work: UInt64(intents.count + 1)), hard: open.hard, owed: []))) }
                try place.entries[entry].arguments(argument)
                intents.append(Intent(id: id, order: nextIntent, entry: entry, argument: argument, deadline: deadline))
                nextIntent += 1
            case let .subscribe(handle, want, argument):
                guard let entry = entryIndex(want), !place.entries[entry].kind.acceptsCall,
                      !subscriptions.contains(where: { $0.handle == handle })
                else { return (nil, .malformed) }
                let bytes = subscriptions.reduce(UInt64(argument.count)) { $0 + UInt64($1.arguments.count) }
                guard UInt64(subscriptions.count) < open.hard.work, bytes <= open.hard.bytes - open.reserve.bytes
                else { return (nil, .capacity(CapacityEnd(required: Budget(bytes: bytes, work: UInt64(subscriptions.count + 1)), hard: open.hard, owed: []))) }
                try place.entries[entry].arguments(argument)
                subscriptions.append(Subscription(handle: handle, entry: entry, arguments: argument))
            case let .unsubscribe(handle):
                if let index = subscriptions.firstIndex(where: { $0.handle == handle }) {
                    if let wire = subscriptions.remove(at: index).live?.wire { send(.unsubscribe(wire), &effects) }
                }
            case let .detach(id):
                if let index = intents.firstIndex(where: { $0.id == id && $0.isWaiting }) {
                    let fate = refuse(index, "Cancelled")
                    try publishLocal([fate])
                }
            case let .set(handle, state):
                guard let sub = subscriptions.first(where: { $0.handle == handle }),
                      let validate = place.entries[sub.entry].state, let live = sub.live,
                      live.roster?.seat != nil else { return (nil, .malformed) }
                if let state { try validate(state) }
                send(.set(live.wire, state), &effects)
            case let .send(handle, peer, message):
                guard case var .ready(conn) = phase,
                      let sub = subscriptions.first(where: { $0.handle == handle }),
                      let validate = place.entries[sub.entry].message, let live = sub.live,
                      live.roster?.seat != nil else { return (nil, .malformed) }
                try validate(message)
                guard conn.sends < conn.sendCredit else {
                    return (nil, .capacity(CapacityEnd(required: Budget(bytes: UInt64(message.count), work: 1),
                                                       hard: open.hard, owed: [])))
                }
                conn.sends += 1
                phase = .ready(conn)
                send(.send(live.wire, peer, message), &effects)
            case .acknowledge:
                // Nothing is retained in session memory.
                return (nil, .malformed)
            case let .latest(stream):
                guard latest == nil else { return (nil, .malformed) }
                latest = (stream, false)
            default:
                break
            }
            if case .ready = phase { try activate(&effects) }
        }
        return (nil, nil)
    }

    private func entryIndex(_ want: Want) -> Int? {
        place.entries.firstIndex { $0.want == want }
    }

    private mutating func complete(_ id: UInt64, _ completion: Completion, _ effects: inout [StepEffect]) throws {
        guard let request = inFlight.removeValue(forKey: id) else { return }
        switch (request, completion) {
        case let (.credential, .credential(token)):
            guard case .awaitingCredential = phase else { return }
            if refreshingCredential {
                refreshingCredential = false
                guard let token, !token.isEmpty, token != refusedCredential else {
                    credential = nil
                    refusedCredential = nil
                    end(.fenced, &effects)
                    return
                }
            }
            credential = token
            phase = .dialing(attempt: effect(.connect, &effects))
        case (.connect, .done):
            guard case let .dialing(attempt) = phase, attempt == id else { return }
            let want = WindowWant(calls: 1, byte_count: UInt64(frameLimit), head_bytes: 0)
            let offer = provisionedOffer
            phase = .awaitingWelcome(attempt: attempt, window: want, recordOffer: offer)
            send(.hello(place.entries.map(\.want), want, bookmark, offer), &effects)
        case (.send, .done), (.hangup, .done):
            break
        case let (.clock, .time(ms)):
            switch phase {
            case var .placing(conn):
                conn.clockSample = conn.clockSample ?? ms
                phase = .placing(conn)
            case var .ready(conn):
                let anchor = conn.clockSample ?? ms
                conn.clockSample = anchor
                let (now, overflow) = conn.sample.addingReportingOverflow(ms - min(ms, anchor))
                phase = .ready(conn)
                try activate(&effects, keyedNow: overflow ? .max : now)
            default:
                break
            }
        case (.credential, .failed):
            credential = nil
            refusedCredential = nil
            refreshingCredential = false
            end(.fenced, &effects)
        default:
            throw HirselCodecError.invalidTag
        }
    }

    private mutating func receive(_ frame: Frame, _ arrivalUs: UInt64, _ effects: inout [StepEffect]) throws {
        let bytes = try FrameCodec.encode(frame).count
        var limit = frameLimit
        if case let .batch(_, _, _, groups, _, _, _, _, _) = frame,
           groups.contains(where: { if case .complete = $0 { true } else { false } }) {
            limit = recordLimit
        }
        guard bytes <= limit else { throw HirselCodecError.invalidTag }
        switch (phase, frame) {
        case (.awaitingWelcome, let .refusedOpen(.behind(applied))):
            try refusedOpen(.behind(applied), &effects)
        case (.awaitingWelcome, let .reset(_, _, _, stored, local, queued))
            where stored.isEmpty && local.isEmpty && queued.isEmpty:
            try refusedOpen(.bookmarkReset, &effects)
        case (.awaitingWelcome, let .subjectTooLong(limit, actual)):
            guard actual > limit else { throw HirselCodecError.invalidTag }
            handshakeRefusal = .subjectTooLong(limit: limit, actual: actual)
            intents.removeAll()
            retire(&effects)
        case let (.awaitingWelcome(attempt, window, recordOffer),
                  .welcome(principal, epoch, grant, limit, argumentMax, digest, target, allowance, time, ttl, store, branch, limits)):
            guard limit >= frameHeader, digest == place.digest, target == place.target,
                  allowance == place.allowance, principal.subject.count <= 64 else {
                end(.fenced, &effects)
                return
            }
            guard let open else { throw HirselCodecError.invalidTag }
            let required = Budget(bytes: UInt64(limit), work: 0)
            guard required.fits(open.hard - open.reserve) else {
                end(.capacity(CapacityEnd(required: required, hard: open.hard, owed: [])), &effects)
                return
            }
            if caller != nil && caller != principal {
                try publishLocal(unknownFates())
                lanes.removeAll()
            }
            caller = principal
            handshakeRefusal = nil
            refusedCredential = nil
            refreshingCredential = false
            frameLimit = Int(limit)
            _ = effect(.clock, &effects)
            let conn = LiveConnection(
                attempt: attempt, recordOffer: recordOffer, store: store, branch: branch,
                sample: time, retention: ttl, itemLimit: limits.item_bytes,
                argumentLimit: argumentMax, creditEpoch: epoch, credit: grant, window: window
            )
            phase = place.entries.isEmpty ? .ready(conn) : .placing(conn)
        case (var .placing(conn), let .placed(entry)):
            conn.entries.append(entry)
            phase = conn.entries.count == place.entries.count ? .ready(conn) : .placing(conn)
        case (var .ready(conn), let .credit(epoch, grant)):
            if epoch == conn.creditEpoch,
               grant.calls >= conn.credit.calls, grant.byte_count >= conn.credit.byte_count {
                conn.credit = grant
                phase = .ready(conn)
            }
        case (var .ready(conn), let .windowRefused(epoch, head, _)):
            if epoch == conn.creditEpoch, let window = conn.window, window.head_bytes == head {
                conn.window = nil
                phase = .ready(conn)
                if let index = intents.firstIndex(where: \.isDispatchable) {
                    let fate = refuse(index, "WindowRefused")
                    try publishLocal([fate])
                }
            }
        case (var .ready(conn), let .sendCredit(total)):
            conn.sendCredit = max(conn.sendCredit, total)
            phase = .ready(conn)
        case (var .ready(conn), let .batch(version, _, _, groups, stored, local, queued, credit, _))
            where queued.isEmpty:
            if let grant = credit,
               grant.calls >= conn.credit.calls, grant.byte_count >= conn.credit.byte_count {
                conn.credit = grant
            }
            try conn.advance(version)
            phase = .ready(conn)
            let fates = try settle(stored, local, version)
            let ordered = groups.enumerated().sorted {
                (wireID($0.element), $0.offset) < (wireID($1.element), $0.offset)
            }
            var roomGrants: [Int: Data] = [:]
            let mapped = try ordered.compactMap { try apply($0.element, roomGrants: &roomGrants) }
            for (index, grant) in roomGrants {
                // runner.Grant's Denied variant has the little-endian u32 tag 0.
                let denied = grant == Data(repeating: 0, count: 4)
                if denied && subscriptions[index].live?.denied == false {
                    subscriptions[index].live?.roster = nil
                    subscriptions[index].playback?.tracks.removeAll()
                }
                subscriptions[index].live?.denied = denied
            }
            let work = mapped.reduce(fates.count) { count, group in
                switch group {
                case let .complete(_, _, rows, _): return count + 1 + rows.count
                case let .delta(_, _, rows, events, _): return count + 1 + rows.count + events.count
                }
            }
            try enqueue(.batch(PublishedBatch(version: version, groups: mapped, fates: fates)),
                        bytes, work, fates, &effects)
            remember(version)
        case (var .ready(conn), let .reset(version, _, _, stored, local, queued)) where queued.isEmpty:
            let after = conn.version
            try conn.advance(version)
            phase = .ready(conn)
            let fates = try settle(stored, local, version)
            let affected = invalidate(sendUnsubscribe: true, &effects)
            let gap = PublishedGap(after: after, handles: affected, fates: fates)
            try enqueue(.gap(gap), bytes, fates.count, fates, &effects)
            remember(version)
        case (.ready, let .ended(wire, outcome)):
            if let index = try subscription(wire) {
                let sub = subscriptions.remove(at: index)
                try validate(outcome, sub.entry, stored: false)
                try enqueue(.ended(PublishedEnd(reason: .subscription(sub.handle, outcome), fates: [])),
                            bytes, 0, [], &effects)
            }
        case (.ready, let .live(parts)):
            let mapped = try parts.compactMap { try apply($0, arrivalUs) }
            if !mapped.isEmpty { try enqueue(.room(mapped), bytes, 0, [], &effects) }
        case (.ready, let .latestPosition(stream, answer)):
            // The answer names the stream of the one ask this connection carries.
            guard let asked = latest, asked.sent, asked.stream == stream,
                  answer.map({ $0.item1.count == 32 }) ?? true
            else { throw HirselCodecError.invalidTag }
            latest = nil
            try enqueue(.latest(stream, answer.map { .init(item0: $0.item0, item1: $0.item1) }),
                        bytes, 0, [], &effects)
        default:
            throw HirselCodecError.invalidTag
        }
        if case .ready = phase { try activate(&effects) }
    }

    private mutating func activate(_ effects: inout [StepEffect], keyedNow: UInt64? = nil) throws {
        guard case var .ready(conn) = phase else { return }
        for index in subscriptions.indices where subscriptions[index].live == nil {
            let sub = subscriptions[index]
            guard case let .ready(slot) = conn.entries[sub.entry] else {
                throw HirselCodecError.invalidTag
            }
            guard let wire = UInt32(exactly: nextWire) else {
                end(.fenced, &effects)
                return
            }
            nextWire += 1
            subscriptions[index].live = LiveSubscription(wire: wire)
            send(.subscribe(wire, slot, sub.arguments, nil, nil, nil), &effects)
        }
        if let asked = latest, !asked.sent {
            latest?.sent = true
            send(.latest(asked.stream), &effects)
        }

        let credit = conn.credit
        let window = conn.window
        var fates: [Fate] = []
        var head: UInt64 = 0
        for index in intents.indices where intents[index].isDispatchable {
            let intent = intents[index]
            let recovery = place.entries[intent.entry].want.recovery
            let usesStream = recovery == nil || recovery == .recovered
            let retryingPosition: (lane: UInt64, position: UInt64)?
            if case let .retryStream(lane, position) = intent.state {
                retryingPosition = (lane, position)
            } else {
                retryingPosition = nil
            }
            let slot: UInt32
            switch conn.entries[intent.entry] {
            case let .ready(value): slot = value
            case let .resolve(value, _) where recovery == .recovered && retryingPosition != nil: slot = value
            default:
                fates.append(refuse(index, "NoEntry"))
                continue
            }
            let metadata = usesStream ? 48 : 32
            let length = intent.argument.count
            let capacity = frameLimit - frameHeader - metadata
            guard capacity >= 0 else {
                fates.append(refuse(index, "FrameTooLarge"))
                continue
            }
            let initial = min(length, capacity)
            let width = frameLimit - 20
            let pieces = length > initial ? 1 + (length - initial - 1) / width : 0
            let cost = UInt64(metadata + length + pieces * 20)
            guard UInt64(length) <= conn.argumentLimit, cost <= conn.itemLimit else {
                fates.append(refuse(index, "WindowRefused"))
                continue
            }
            guard conn.spentCalls < credit.calls, cost <= credit.byte_count - conn.spentBytes else {
                head = cost
                break
            }
            if readsFirst && keyedNow == nil {
                if !inFlight.values.contains(.clock) { _ = effect(.clock, &effects) }
                break
            }
            let frame: Frame
            if usesStream {
                let id: UInt64
                let sendAttempt: SendAttempt
                if let previous = retryingPosition {
                    id = previous.lane
                    sendAttempt = .replay
                } else if let keyedNow {
                    id = availableLane(at: keyedNow, retention: conn.retention)
                    sendAttempt = .initial
                } else {
                    if !inFlight.values.contains(.clock) { _ = effect(.clock, &effects) }
                    head = cost
                    break
                }
                var lane = lanes[id]!
                if conn.sample >= conn.retention && lane.stream.t <= conn.sample - conn.retention {
                    fates.append(refuse(index, "HistoryUnavailable"))
                    continue
                }
                let position = retryingPosition?.position ?? lane.position
                lane.occupied = true
                lanes[id] = lane
                intents[index].state = .sendingStream(lane: id, position: position, attempt: sendAttempt)
                frame = .call([.streamStart(UInt32(length), CallItem(stream: lane.stream, p: position, slot: slot,
                                        deadline_ms: intent.deadline, arg: intent.argument.prefix(initial), trace: nil))], [])
            } else {
                intents[index].state = .sendingLocal
                frame = .call([.localStart(UInt32(length), LocalItem(id: intent.order, slot: slot, deadline_ms: intent.deadline, arg: intent.argument.prefix(initial), trace: nil))], [])
            }
            conn.spentCalls += 1
            conn.spentBytes += cost
            send(frame, &effects)
            var offset = initial
            while offset < length {
                let end = offset + min(width, length - offset)
                let bytes = intent.argument.dropFirst(offset).prefix(end - offset)
                send(.callPiece(conn.spentCalls - 1, UInt32(offset), bytes), &effects)
                offset = end
            }
        }
        if !fates.isEmpty { try publishLocal(fates) }
        let demand = WindowWant(calls: 1, byte_count: head == 0 ? UInt64(frameLimit) : head, head_bytes: UInt32(head))
        let keepCalls = max(UInt64(credit.share_calls), head == 0 ? 0 : 1)
        let keepBytes = max(credit.share_bytes, head)
        let calls = credit.calls - conn.spentCalls
        let bytes = credit.byte_count - conn.spentBytes
        if window != demand || calls > keepCalls || bytes > keepBytes {
            if calls > keepCalls { conn.spentCalls += calls - keepCalls }
            if bytes > keepBytes { conn.spentBytes += bytes - keepBytes }
            conn.window = demand
            phase = .ready(conn)
            send(.window(conn.creditEpoch, demand, conn.spentCalls, conn.spentBytes, []), &effects)
        } else {
            phase = .ready(conn)
        }
    }

    private mutating func refuse(_ index: Int, _ reason: String) -> Fate {
        let intent = intents[index]
        switch intent.state {
        case .unsent:
            intents[index].state = .publishing(.queued)
            return Fate(intent: intent.id, outcome: .localRefusal(reason))
        case .sendingLocal:
            intents[index].state = .publishing(.queued)
            return Fate(intent: intent.id, outcome: .locallyUnknown)
        case let .sendingStream(lane, position, _):
            lanes.removeValue(forKey: lane)
            intents[index].state = .publishing(.sent(position))
            return Fate(intent: intent.id, outcome: .locallyUnknown)
        case let .retryStream(lane, position):
            lanes.removeValue(forKey: lane)
            intents[index].state = .publishing(.persisted(position))
            return Fate(intent: intent.id, outcome: .locallyUnknown)
        case let .publishing(phase):
            intents[index].state = .publishing(phase)
            return Fate(intent: intent.id, outcome: .locallyUnknown)
        }
    }

    private mutating func availableLane(at now: UInt64, retention: UInt64) -> UInt64 {
        if now >= retention {
            lanes = lanes.filter { $0.value.occupied || $0.value.stream.t > now - retention }
        }
        if let id = lanes.filter({ !$0.value.occupied }).keys.min() { return id }
        let id = nextLane
        nextLane += 1
        lanes[id] = Lane(stream: StreamId(t: now, n: nonce &+ id))
        return id
    }

    private mutating func settle(_ stored: [Done], _ local: [LocalDone], _ version: UInt64) throws -> [Fate] {
        var fates: [Fate] = []
        for done in stored {
            guard let id = lanes.first(where: { $0.value.stream == done.stream })?.key,
                  let index = intents.firstIndex(where: {
                      if case let .sendingStream(lane, position, _) = $0.state {
                          return lane == id && position == done.p
                      }
                      return false
                  }),
                  case let .sendingStream(_, _, attempt) = intents[index].state
            else { throw HirselCodecError.invalidTag }
            let intent = intents[index]
            let recorded = place.entries[intent.entry].want.recovery == .recovered
            try validate(done.outcome, intent.entry, stored: true)
            switch done.outcome {
            case .refused(.requestMismatch), .refused(.historyUnavailable):
                lanes.removeValue(forKey: id)
            case .refused:
                lanes[id]?.occupied = false
            default:
                if recorded && done.p == .max {
                    lanes.removeValue(forKey: id)
                } else {
                    // Compute and granted calls use the position as a reply label only.
                    if recorded { lanes[id]?.position = done.p + 1 }
                    lanes[id]?.occupied = false
                }
            }
            intents[index].state = .publishing(.sent(done.p))
            let outcome: FateOutcome
            if attempt == .replay && done.outcome == .refused(.historyUnavailable) {
                outcome = .locallyUnknown
            } else {
                outcome = .runner(done.outcome, version)
            }
            fates.append(Fate(intent: intent.id, outcome: outcome))
        }
        for done in local {
            guard let index = intents.firstIndex(where: {
                if case .sendingLocal = $0.state { return $0.order == done.id }
                return false
            })
            else { throw HirselCodecError.invalidTag }
            try validate(done.outcome, intents[index].entry, stored: false)
            intents[index].state = .publishing(.queued)
            fates.append(Fate(intent: intents[index].id, outcome: .runner(done.outcome, version)))
        }
        return fates
    }

    private func validate(_ outcome: Outcome, _ entry: Int, stored: Bool) throws {
        if case let .returned(bytes) = outcome { try place.entries[entry].result(bytes) }
        if stored && outcome == .inDoubt { throw HirselCodecError.invalidTag }
    }

    private mutating func refusedOpen(_ refusal: HandshakeRefusal, _ effects: inout [StepEffect]) throws {
        try lost(1006, &effects, fromPeer: false)
        handshakeRefusal = refusal
        _ = effect(.hangup, &effects)
    }

    private mutating func remember(_ version: UInt64) {
        if case let .ready(conn) = phase {
            bookmark = StorePosition(store: conn.store, branch: conn.branch, version: version)
        }
    }

    private func subscription(_ wire: UInt32) throws -> Int? {
        guard wire != 0 && UInt64(wire) < nextWire else { throw HirselCodecError.invalidTag }
        return subscriptions.firstIndex { $0.live?.wire == wire }
    }

    private func wireID(_ group: Group) -> UInt32 {
        switch group {
        case let .complete(wire, _, _, _), let .delta(wire, _, _, _, _): return wire
        }
    }

    // A group's boundaries name each slot once, and a covered slot's spans are nonempty,
    // ascending and disjoint (RUNNER-SPEC §3 Coverage).
    private static func validCovers(_ covers: [SlotCover]) -> Bool {
        guard Set(covers.map(\.slot)).count == covers.count else { return false }
        return covers.allSatisfy { entry in
            guard case let .covered(spans, _) = entry.cover else { return true }
            var floor: Data?, open = false
            for (index, span) in spans.enumerated() {
                if open { return false }
                if index > 0 {
                    guard let lo = span.lo, let floor, !lo.lexicographicallyPrecedes(floor) else { return false }
                }
                if let lo = span.lo, let hi = span.hi, !lo.lexicographicallyPrecedes(hi) { return false }
                if let hi = span.hi { floor = hi } else { open = true }
            }
            return true
        }
    }

    private mutating func apply(_ group: Group, roomGrants: inout [Int: Data]) throws -> Group? {
        switch group {
        case let .complete(_, _, _, covers), let .delta(_, _, _, _, covers):
            guard Self.validCovers(covers) else { throw HirselCodecError.invalidTag }
        }
        switch group {
        case let .complete(wire, value, rows, covers):
            guard let index = try subscription(wire) else { return nil }
            let sub = subscriptions[index]
            let entry = place.entries[sub.entry]
            try entry.result(value)
            for row in rows {
                guard row.value != nil else { throw HirselCodecError.invalidTag }
                try entry.validate(row)
            }
            subscriptions[index].live?.established = true
            if entry.kind == .room { roomGrants[index] = value }
            return .complete(sub.handle, value, rows, covers)
        case let .delta(wire, value, rows, events, covers):
            guard let index = try subscription(wire) else { return nil }
            let sub = subscriptions[index]
            let entry = place.entries[sub.entry]
            guard sub.live?.established == true else { throw HirselCodecError.invalidTag }
            if let value { try entry.result(value) }
            if entry.kind == .room, let value { roomGrants[index] = value }
            for row in rows { try entry.validate(row) }
            var previous: UInt32?
            for event in events {
                guard let validate = entry.event, previous.map({ $0 < event.order }) ?? true
                else { throw HirselCodecError.invalidTag }
                try validate(event.payload)
                previous = event.order
            }
            return .delta(sub.handle, value, rows, events, covers)
        }
    }

    private mutating func apply(_ part: Part, _ arrivalUs: UInt64) throws -> Part? {
        let wire: UInt32
        switch part {
        case let .waiting(sub, _), let .complete(sub, _, _), let .delta(sub, _): wire = sub
        }
        guard let index = try subscription(wire) else { return nil }
        let sub = subscriptions[index]
        let entry = place.entries[sub.entry]
        guard let validateState = entry.state, let validateMessage = entry.message else {
            throw HirselCodecError.invalidTag
        }
        let update: RoomUpdate
        var current: Roster
        switch part {
        case let .waiting(_, reason):
            subscriptions[index].playback?.tracks.removeAll()
            subscriptions[index].live?.roster = nil
            return .waiting(sub.handle, reason)
        case let .complete(_, seat, body):
            update = body
            current = Roster(hi: body.incarnation.item0, lo: body.incarnation.item1,
                             revision: body.revision, seat: seat, members: [])
        case let .delta(_, body):
            guard let prior = sub.live?.roster, prior.hi == body.incarnation.item0,
                  prior.lo == body.incarnation.item1, body.revision >= prior.revision
            else { throw HirselCodecError.invalidTag }
            update = body
            current = prior
        }
        if let old = sub.live?.roster, old.hi != update.incarnation.item0 || old.lo != update.incarnation.item1 {
            subscriptions[index].playback?.tracks.removeAll()
        }
        for peer in update.joined {
            subscriptions[index].playback?.tracks.removeValue(forKey: peer.item0)
            guard peer.item1.subject.count <= 64, current.members.insert(peer.item0).inserted
            else { throw HirselCodecError.invalidTag }
        }
        for state in update.states {
            guard current.members.contains(state.item0) else { throw HirselCodecError.invalidTag }
            if let data = state.item1 {
                try validateState(data)
                if let tick = try subscriptions[index].playback?.tick(data) {
                    subscriptions[index].playback?.observe(state.item0, tick: tick, state: data, arrivalUs: arrivalUs)
                }
            } else {
                subscriptions[index].playback?.tracks.removeValue(forKey: state.item0)
            }
        }
        for msg in update.msgs { try validateMessage(msg.item2) }
        for peer in update.left {
            subscriptions[index].playback?.tracks.removeValue(forKey: peer)
            current.members.remove(peer)
            if current.seat == peer { current.seat = nil }
        }
        current.revision = update.revision
        if update.snapshot {
            current.snapshotRevision = update.revision
            if let ids = subscriptions[index].playback?.tracks.keys {
                for peer in ids where !current.members.contains(peer) {
                    subscriptions[index].playback?.tracks.removeValue(forKey: peer)
                }
            }
        }
        subscriptions[index].live?.roster = current
        switch part {
        case .waiting:
            preconditionFailure("unreachable")
        case let .complete(_, seat, body):
            return .complete(sub.handle, seat, body)
        case let .delta(_, body):
            return .delta(sub.handle, body)
        }
    }

    private mutating func invalidate(sendUnsubscribe: Bool, _ effects: inout [StepEffect]) -> [UInt32] {
        var affected: [UInt32] = []
        for index in subscriptions.indices {
            if let live = subscriptions[index].live {
                if live.established && place.entries[subscriptions[index].entry].kind == .event {
                    affected.append(subscriptions[index].handle)
                }
                if sendUnsubscribe { send(.unsubscribe(live.wire), &effects) }
                subscriptions[index].live = nil
            }
            subscriptions[index].playback?.tracks.removeAll()
        }
        return affected
    }

    private mutating func lost(_ code: UInt32, _ effects: inout [StepEffect], fromPeer: Bool) throws {
        let welcomed: Bool
        let after: UInt64?
        switch phase {
        case .placing:
            welcomed = true
            after = nil
        case let .ready(conn):
            welcomed = true
            after = conn.version
        default:
            welcomed = false
            after = nil
        }
        let outcome = Self.classifyClose(welcomed: welcomed, code: code)
        lastReconnectOutcome = outcome
        lastCloseCode = fromPeer && ![0, 1005, 1006, 1015].contains(code) ? code : nil
        inFlight.removeAll()
        phase = .offline
        switch outcome {
        case .incompatible:
            refreshingCredential = false
            end(.malformed, &effects)
            return
        case .bindingRevoked:
            credential = nil
            refusedCredential = nil
            refreshingCredential = false
            end(.fenced, &effects)
            return
        case .connectDenied:
            refreshingCredential = false
            end(.fenced, &effects)
            return
        case .refreshCredential:
            guard let current = credential, !current.isEmpty, refusedCredential == nil else {
                credential = nil
                refusedCredential = nil
                refreshingCredential = false
                end(.fenced, &effects)
                return
            }
            if welcomed {
                latest?.sent = false
                let affected = invalidate(sendUnsubscribe: false, &effects)
                let fates = unknownFates(nonReplayableOnly: true)
                for index in intents.indices {
                    if case let .sendingStream(lane, position, _) = intents[index].state {
                        intents[index].state = .retryStream(lane: lane, position: position)
                    }
                }
                let gap = PublishedGap(after: after, handles: affected, fates: fates)
                try enqueue(.gap(gap), 0, fates.count, fates, &effects)
                guard !isEnded else { return }
            }
            refusedCredential = current
            credential = nil
            refreshingCredential = true
            phase = .awaitingCredential
            _ = effect(.credential, &effects)
            return
        case .transient:
            refreshingCredential = false
            // The read changes nothing, so the next connection asks again.
            latest?.sent = false
            let affected = invalidate(sendUnsubscribe: false, &effects)
            let fates = unknownFates(nonReplayableOnly: true)
            for index in intents.indices {
                if case let .sendingStream(lane, position, _) = intents[index].state {
                    intents[index].state = .retryStream(lane: lane, position: position)
                }
            }
            let gap = PublishedGap(after: after, handles: affected, fates: fates)
            try enqueue(.gap(gap), 0, fates.count, fates, &effects)
        }
    }

    private mutating func unknownFates(nonReplayableOnly: Bool = false, includeQueued: Bool = false) -> [Fate] {
        var fates: [Fate] = []
        for index in intents.indices where !intents[index].isSettling {
            let intent = intents[index]
            switch intent.state {
            case .unsent:
                guard includeQueued else { continue }
                intents[index].state = .publishing(.queued)
                fates.append(Fate(intent: intent.id, outcome: .localRefusal("Closed")))
            case .sendingLocal:
                intents[index].state = .publishing(.queued)
                fates.append(Fate(intent: intent.id, outcome: .locallyUnknown))
            case let .sendingStream(lane, position, _):
                if nonReplayableOnly {
                    guard place.entries[intent.entry].kind == .granted else { continue }
                    lanes[lane]?.occupied = false
                }
                intents[index].state = .publishing(.sent(position))
                fates.append(Fate(intent: intent.id, outcome: .locallyUnknown))
            case let .retryStream(lane, position):
                if nonReplayableOnly {
                    guard place.entries[intent.entry].kind == .granted else { continue }
                    lanes[lane]?.occupied = false
                }
                intents[index].state = .publishing(.persisted(position))
                fates.append(Fate(intent: intent.id, outcome: .locallyUnknown))
            case .publishing:
                continue
            }
        }
        return fates
    }

    private mutating func publishLocal(_ fates: [Fate]) throws {
        let budget = Budget(bytes: 0, work: UInt64(fates.count))
        guard let open, (used + budget).fits(open.hard) else { throw HirselCodecError.countOverflow }
        used = used + budget
        queued.append(Unit(publication: .batch(PublishedBatch(version: nil, groups: [], fates: fates)),
                           budget: budget, fates: fates))
    }

    private mutating func enqueue(_ unit: Publication, _ bytes: Int, _ work: Int, _ fates: [Fate],
                                  _ effects: inout [StepEffect]) throws {
        guard let open else { throw HirselCodecError.invalidTag }
        let budget = Budget(bytes: UInt64(bytes), work: UInt64(work))
        if !(used + budget).fits(open.hard - open.reserve) {
            let reason = EndReason.capacity(CapacityEnd(required: budget, hard: open.hard, owed: []))
            let abandoned = fates.map { Fate(intent: $0.intent, outcome: .locallyUnknown) }
            end(reason, &effects, settled: abandoned)
            return
        }
        used = used + budget
        queued.append(Unit(publication: unit, budget: budget, fates: fates))
    }

    private mutating func retire(_ effects: inout [StepEffect]) {
        let hadAttempt = phase.attempt != nil
        phase = .ended
        inFlight.removeAll()
        subscriptions.removeAll()
        latest = nil
        if hadAttempt { _ = effect(.hangup, &effects) }
    }

    private mutating func end(_ reason: EndReason, _ effects: inout [StepEffect], settled: [Fate] = []) {
        guard !isEnded else { return }
        let owed = settled + unknownFates(includeQueued: true)
        retire(&effects)
        let size = Budget(bytes: 0, work: UInt64(owed.count))
        queued.append(Unit(publication: .ended(PublishedEnd(reason: reason, fates: owed)), budget: size, fates: owed))
        used = used + size
    }
}
