import Foundation
import HirselCore

public enum SessionError: Error, Sendable {
    case refused(EndReason)
    case pullInProgress
    case unsupportedURL
    case credentialNotHeaderText
}

private final class SocketEvents: NSObject, URLSessionWebSocketDelegate, Sendable {
    let followRedirects: Bool
    let opened: @Sendable (String?) -> Void
    let completed: @Sendable (UInt32) -> Void

    init(followRedirects: Bool, opened: @escaping @Sendable (String?) -> Void, completed: @escaping @Sendable (UInt32) -> Void) {
        self.followRedirects = followRedirects
        self.opened = opened
        self.completed = completed
    }

    func urlSession(_ session: URLSession, webSocketTask: URLSessionWebSocketTask,
                    didOpenWithProtocol name: String?) {
        opened(name)
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: (any Error)?) {
        if let socket = task as? URLSessionWebSocketTask { completed(closeCode(socket)) }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask,
                    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                    completionHandler: @escaping @Sendable (URLRequest?) -> Void) {
        completionHandler(followRedirects ? request : nil)
    }
}

/// Offered after `subprotocolName`. A server on another wire revision selects it and then sends
/// Close 4405 `WireRevision` (RUNNER-SPEC §3).
let neutralSubprotocolName = "hirsel"

private func closeCode(_ socket: URLSessionWebSocketTask) -> UInt32 {
    let code = socket.closeCode.rawValue
    return code == 0 ? 1006 : UInt32(code)
}

public struct RoomPlayout<State: WireValue>: Sendable {
    fileprivate let remote: RemoteSession
    fileprivate let handle: UInt32
    fileprivate let id: UUID
    fileprivate let codec: HirselCodec<State>

    public func sample(_ peer: UInt32, nowUs: UInt64) async throws -> RoomSample<State>? {
        guard let raw = await remote.roomSample(handle, id: id, peer: peer, nowUs: nowUs) else { return nil }
        return try RoomSample(before: codec.decode(raw.before), after: codec.decode(raw.after), fraction: raw.fraction,
                             pastUs: raw.pastUs, stale: raw.stale)
    }
}

public enum TransportFailure: Error, Sendable { case closed(UInt32, fromPeer: Bool), terminalPending }

public protocol FrameTransport: Sendable {
    func start()
    func send(_ bytes: Data) async throws
    func receive(limit: Int) async throws -> Data
    func close()
    /// Whether the connection is known to have ended, though `receive` may still owe earlier frames.
    var hasEnded: Bool { get }
    /// Calls `done`, once or more, after everything the peer sent before this call has reached
    /// this end, so `hasEnded` reports a Close among it. A connection that ends first need not
    /// call it.
    func catchUp(_ done: @escaping @Sendable () -> Void)
}

private final class WebSocketTransport: FrameTransport {
    private let session: URLSession
    private let socket: URLSessionWebSocketTask
    private let events: SocketEvents

    init(url: URL, token: Data?, followRedirects: Bool, opened: @escaping @Sendable (String?) -> Void, failed: @escaping @Sendable (UInt32) -> Void) throws {
        var request = URLRequest(url: url)
        request.setValue(subprotocolName + ", " + neutralSubprotocolName, forHTTPHeaderField: "Sec-WebSocket-Protocol")
        // The credential rides the upgrade (RUNNER-SPEC "Upgrade credential"). A token that
        // is not header text has no spelling there, so the dial fails before any byte.
        if let token {
            guard let text = String(data: token, encoding: .utf8), !text.isEmpty,
                  text.unicodeScalars.allSatisfy({ $0.value > 0x20 && $0.value < 0x7f }) else {
                throw SessionError.credentialNotHeaderText
            }
            request.setValue("Bearer " + text, forHTTPHeaderField: "Authorization")
        }
        events = SocketEvents(followRedirects: followRedirects, opened: opened, completed: failed)
        session = URLSession(configuration: .ephemeral, delegate: events, delegateQueue: nil)
        socket = session.webSocketTask(with: request)
    }

    func start() {
        socket.resume()
    }

    func send(_ bytes: Data) async throws {
        do { try await socket.send(.data(bytes)) }
        catch { throw TransportFailure.terminalPending }
    }

    func receive(limit: Int) async throws -> Data {
        socket.maximumMessageSize = limit
        let message: URLSessionWebSocketTask.Message
        do { message = try await socket.receive() }
        catch { throw TransportFailure.closed(closeCode(socket), fromPeer: true) }
        if case let .data(bytes) = message { return bytes }
        throw TransportFailure.closed(1003, fromPeer: false)
    }

    func close() {
        socket.cancel(with: .normalClosure, reason: nil)
        session.invalidateAndCancel()
    }

    var hasEnded: Bool { socket.closeCode != .invalid || socket.state != .running }

    // The peer answers a Ping after everything it sent before, a Close included.
    func catchUp(_ done: @escaping @Sendable () -> Void) {
        socket.sendPing { _ in done() }
    }
}

private struct PartialRecord: Sendable {
    let transfer: UInt64
    let total: UInt32
    var record: Data
}

private enum AssemblyStep: Sendable {
    case incomplete
    case complete(Frame, Int)
    case invalid
}

private enum Arrival: Sendable {
    case bytes(Data, arrivalUs: UInt64)
    case ended(UInt32, fromPeer: Bool)
}

private struct LiveLink: Sendable {
    let attempt: UInt64
    let transport: any FrameTransport
    var receiver: Task<Void, Never>? = nil
    /// Read from the transport and not yet given to the kernel, oldest first.
    var arrivals: [Arrival] = []
    var arrivedBytes = 0
    /// When the reader was last known to have everything the peer had sent; nil after it stopped
    /// reading for want of budget.
    var caughtUp: ContinuousClock.Instant? = .now
    /// The kernel's outstanding clock request, answered once the reader has caught up.
    var clock: UInt64? = nil
    var catchingUp = false
    /// A record arriving as Pieces: inert until its last byte, then one Batch carrying a Complete.
    var assembling: PartialRecord? = nil
    var sender: Task<Void, Never>? = nil
    var sends: [StepEffect] = []

    mutating func assemble(_ transfer: UInt64, _ total: UInt32, _ offset: UInt32, _ data: Data,
                           recordLimit: Int) -> AssemblyStep {
        guard !data.isEmpty else { return .invalid }
        var open: PartialRecord
        if let current = assembling {
            open = current
        } else {
            guard offset == 0, Int(total) <= recordLimit else { return .invalid }
            open = PartialRecord(transfer: transfer, total: total, record: Data(capacity: Int(total)))
        }
        assembling = nil
        guard open.transfer == transfer, open.total == total, Int(offset) == open.record.count,
              data.count <= Int(total) - open.record.count else { return .invalid }
        open.record.append(data)
        if open.record.count < Int(total) {
            assembling = open
            return .incomplete
        }
        guard let frame = try? FrameCodec.decode(open.record),
              case let .batch(_, _, _, groups, _, _, _, _, _) = frame,
              groups.contains(where: { if case .complete = $0 { true } else { false } }) else { return .invalid }
        return .complete(frame, open.record.count)
    }

    func close() {
        receiver?.cancel()
        sender?.cancel()
        transport.close()
    }
}

private enum Link: Sendable {
    case down
    case dialing(attempt: UInt64, transport: any FrameTransport)
    case up(LiveLink)

    var attempt: UInt64? {
        switch self {
        case .down: return nil
        case let .dialing(attempt, _): return attempt
        case let .up(live): return live.attempt
        }
    }

    func close() {
        switch self {
        case .down: break
        case let .dialing(_, transport): transport.close()
        case let .up(live): live.close()
        }
    }
}

public actor RemoteSession {
    /// The first argument is the bearer token this connection presents, nil for none.
    public typealias Dial = @Sendable (Data?, @escaping @Sendable (String?) -> Void, @escaping @Sendable (UInt32) -> Void) throws -> any FrameTransport
    private let connect: Dial
    private let credential: @Sendable () async throws -> Data?
    private var token: Data?
    private var state: ClientState
    private var link: Link = .down
    private var waiter: (UUID, CheckedContinuation<Void, Never>)?
    private var opening: CheckedContinuation<Void, any Error>?
    private var pulling = false
    private var delivering = false
    /// After this long without a frame the program may have been suspended, so what arrived
    /// meanwhile can still be unread.
    private var quietLimit: Duration = .seconds(10)
#if HIRSEL_TAP
    private var tapHook: (@Sendable (StepInput, StepOutput) -> Void)?
    /// The Tap product's only way in. A plain build has neither this method nor the field.
    package func installTap(_ hook: @escaping @Sendable (StepInput, StepOutput) -> Void) { tapHook = hook }
#endif

    public init(url: URL, place: PlaceConfiguration, followRedirects: Bool = false,
                credential: @escaping @Sendable () async throws -> Data? = { nil }) throws {
        guard url.scheme == "ws" || url.scheme == "wss" else { throw SessionError.unsupportedURL }
        self.init(place: place, credential: credential) { token, opened, failed in
            try WebSocketTransport(url: url, token: token, followRedirects: followRedirects, opened: opened, failed: failed)
        }
    }

    public init(place: PlaceConfiguration, credential: @escaping @Sendable () async throws -> Data? = { nil },
                connect: @escaping Dial) {
        self.connect = connect
        self.credential = credential
        self.state = ClientState(place: place, nonce: .random(in: .min ... .max))
        state.readsFirst = true
    }

    package func setQuietLimit(_ limit: Duration) { quietLimit = limit }

    deinit { link.close() }

    public var handshakeRefusal: HandshakeRefusal? { state.handshakeRefusal }
    public var isOffline: Bool { state.isOffline }
    public var lastCloseCode: UInt32? { state.lastCloseCode }
    public var lastReconnectOutcome: ReconnectOutcome? { state.lastReconnectOutcome }

    public func pending() -> [PendingIntent] { state.pending }

    public func submit(_ command: HostCommand) async throws {
        let reconnecting: Bool
        switch command {
        case .reconnect: reconnecting = state.isOffline
        default: reconnecting = false
        }
        if let refusal = state.handshakeRefusal, !reconnecting {
            throw refusal
        }
        let output = apply(.host(command))
        if let refusal = output.refusal { throw SessionError.refused(refusal) }
        if case .open = command, state.awaitingWelcome {
            try await withTaskCancellationHandler {
                try await withCheckedThrowingContinuation { opening = $0 }
            } onCancel: {
                Task { await self.cancelOpen() }
            }
        }
        if let refusal = state.handshakeRefusal { throw refusal }
    }

    public func playout<A, V, S, M>(_ handle: UInt32, _ binding: RoomBinding<A, V, S, M>,
                                    rate: UInt32, minDelayUs: UInt32, maxDelayUs: UInt32 = 250_000, history: Int = 64,
                                    tick: @escaping @Sendable (S) -> UInt32) throws -> RoomPlayout<S> {
        let id = UUID()
        try state.playout(handle, want: binding.query.want, rate: rate, minDelayUs: minDelayUs,
                          maxDelayUs: maxDelayUs, history: history, id: id) {
            tick(try binding.state.decode($0))
        }
        return RoomPlayout(remote: self, handle: handle, id: id, codec: binding.state)
    }

    fileprivate func roomSample(_ handle: UInt32, id: UUID, peer: UInt32, nowUs: UInt64) -> RoomSample<Data>? {
        state.roomSample(handle, id: id, peer: peer, nowUs: nowUs)
    }

    public func pull(_ budget: Budget) throws -> PullResult {
        if let refusal = state.handshakeRefusal { throw refusal }
        return apply(.host(.pull(budget))).pull ?? .empty
    }

    public func next(_ budget: Budget) async throws -> PullResult {
        try await nextWithPending(budget).result
    }

    public func nextWithPending(_ budget: Budget) async throws -> (result: PullResult, pending: [Data]) {
        guard !pulling else { throw SessionError.pullInProgress }
        pulling = true
        defer { pulling = false }
        while true {
            try Task.checkCancellation()
            let result = try pull(budget)
            if result != .empty || state.isEnded { return (result, state.pendingIDs) }
            let id = UUID()
            await withTaskCancellationHandler {
                await withCheckedContinuation { waiter = (id, $0) }
            } onCancel: {
                Task { await self.cancelPull(id) }
            }
        }
    }

    public func release(_ id: UInt64) {
        _ = apply(.host(.release(id)))
    }

    public func close() { _ = apply(.host(.close)) }

    @discardableResult
    private func apply(_ input: StepInput, arrivalUs: UInt64 = 0, fromPeer: Bool = true,
                       wireBytes: Int? = nil) -> StepOutput {
        let (next, output) = ClientState.step(state, input, arrivalUs: arrivalUs, fromPeer: fromPeer,
                                              wireBytes: wireBytes)
        state = next
#if HIRSEL_TAP
        tapHook?(input, output)
#endif
        if !state.awaitingWelcome, let opening {
            self.opening = nil
            if let refusal = state.handshakeRefusal { opening.resume(throwing: refusal) }
            else { opening.resume() }
        }
        for effect in output.effects { perform(effect) }
        deliverIfReady()
        readIfReady()
        answerClock()
        if output.pull == nil { wake() }
        return output
    }

    private func perform(_ effect: StepEffect) {
        switch effect.request {
        case .credential:
            Task { [weak self, credential] in
                do { await self?.fetched(effect.operation, try await credential()) }
                catch { await self?.apply(.completed(effect.operation, .failed("CredentialUnavailable"))) }
            }
        case .connect:
            dial(effect.operation)
        case .send:
            guard case var .up(live) = link else { return }
            live.sends.append(effect)
            link = .up(live)
            sendIfReady()
        case .hangup:
            hangup()
            _ = apply(.completed(effect.operation, .done))
        case .clock:
            guard case var .up(live) = link else { return }
            live.clock = effect.operation
            link = .up(live)
        case .waitUntil, .storage:
            _ = apply(.completed(effect.operation, .failed("CapabilityUnavailable")))
        }
    }

    // The next connection presents `value`; the kernel learns only that a source answered.
    private func fetched(_ id: UInt64, _ value: Data?) {
        token = value
        _ = apply(.completed(id, .credential(value)))
    }

    private func dial(_ id: UInt64) {
        do {
            let channel = try connect(token,
                { [weak self] name in Task { await self?.opened(id, name) } },
                { [weak self] code in Task { await self?.failedHandshake(id, code) } })
            link = .dialing(attempt: id, transport: channel)
            channel.start()
        } catch {
            _ = apply(.lost(id, 1006), fromPeer: true)
        }
    }

    private func opened(_ id: UInt64, _ name: String?) {
        guard case let .dialing(attempt, transport) = link, attempt == id else { return }
        // A server on another wire revision selects the neutral entry and closes 4405 at once;
        // that close completes the task and ends the session.
        if name == neutralSubprotocolName { return }
        guard name == subprotocolName else { lost(id, 1007, fromPeer: false); return }
        link = .up(LiveLink(attempt: id, transport: transport))
        _ = apply(.completed(id, .done))
    }

    private func failedHandshake(_ id: UInt64, _ code: UInt32) {
        guard case let .dialing(attempt, _) = link, attempt == id else { return }
        lost(id, code)
    }

    private func sendIfReady() {
        guard case var .up(live) = link, live.sender == nil, let head = live.sends.first,
              case let .send(frame) = head.request else { return }
        let id = live.attempt
        let transport = live.transport
        live.sender = Task { [weak self] in
            do {
                try await transport.send(try FrameCodec.encode(frame))
                await self?.sent(id, head.operation)
            } catch TransportFailure.terminalPending {
                // The ordered receiver will deliver any earlier frames and the terminal code.
                return
            } catch TransportFailure.closed(let code, let fromPeer) {
                await self?.lost(id, code, fromPeer: fromPeer)
            } catch {
                await self?.lost(id, 1006, fromPeer: false)
            }
        }
        link = .up(live)
    }

    private func sent(_ id: UInt64, _ operation: UInt64) {
        guard case var .up(live) = link, live.attempt == id else { return }
        live.sender = nil
        live.sends.removeFirst()
        link = .up(live)
        _ = apply(.completed(operation, .done))
        sendIfReady()
    }

    /// Reads ahead of the host within its budget, so a Close behind a page it still holds is seen.
    private func readIfReady() {
        guard case var .up(live) = link, live.receiver == nil else { return }
        if case .ended? = live.arrivals.last { return }
        let limit = state.receiveLimit
        guard (state.canReceive && live.arrivals.isEmpty)
                || state.canReadAhead(bytes: live.arrivedBytes + limit, frames: live.arrivals.count + 1) else {
            live.caughtUp = nil
            link = .up(live)
            return
        }
        let id = live.attempt
        let transport = live.transport
        live.receiver = Task { [weak self] in
            do {
                let bytes = try await transport.receive(limit: limit)
                await self?.arrived(id, .bytes(bytes, arrivalUs: DispatchTime.now().uptimeNanoseconds / 1000))
            } catch TransportFailure.closed(let code, let fromPeer) {
                await self?.arrived(id, .ended(code, fromPeer: fromPeer))
            } catch {
                await self?.arrived(id, .ended(1007, fromPeer: false))
            }
        }
        link = .up(live)
    }

    private func arrived(_ id: UInt64, _ arrival: Arrival) {
        guard case var .up(live) = link, live.attempt == id else { return }
        live.receiver = nil
        live.arrivals.append(arrival)
        if case let .bytes(bytes, _) = arrival {
            live.arrivedBytes += bytes.count
            if let caughtUp = live.caughtUp, .now - caughtUp <= quietLimit { live.caughtUp = .now }
        }
        link = .up(live)
        deliverIfReady()
        readIfReady()
        answerClock()
    }

    private func deliverIfReady() {
        guard !delivering else { return }
        delivering = true
        defer { delivering = false }
        while state.canReceive, case var .up(live) = link, !live.arrivals.isEmpty {
            let arrival = live.arrivals.removeFirst()
            if case let .bytes(bytes, _) = arrival { live.arrivedBytes -= bytes.count }
            link = .up(live)
            switch arrival {
            case let .bytes(bytes, arrivalUs):
                if let frame = try? FrameCodec.decode(bytes) { received(live.attempt, frame, arrivalUs, bytes.count) }
                else { lost(live.attempt, 1007, fromPeer: false) }
            case let .ended(code, fromPeer):
                lost(live.attempt, code, fromPeer: fromPeer)
            }
        }
    }

    /// The kernel marks a call sent when its clock request is answered. A Close already here
    /// must come first: its loss drops the request and the call waits for the next connection.
    private func answerClock(confirmed: Bool = false) {
        guard case var .up(live) = link, let operation = live.clock, live.receiver != nil,
              live.arrivals.isEmpty, !live.catchingUp, !live.transport.hasEnded else { return }
        if let caughtUp = live.caughtUp, confirmed || .now - caughtUp <= quietLimit {
            live.clock = nil
            link = .up(live)
            let milliseconds = Date().timeIntervalSince1970 * 1_000
            _ = apply(.completed(operation, .time(UInt64(max(0, milliseconds)))))
            return
        }
        let id = live.attempt
        live.caughtUp = .now
        live.catchingUp = true
        link = .up(live)
        live.transport.catchUp { [weak self] in Task { await self?.caughtUp(id) } }
    }

    private func caughtUp(_ id: UInt64) {
        guard case var .up(live) = link, live.attempt == id, live.catchingUp else { return }
        live.catchingUp = false
        if live.caughtUp != nil { live.caughtUp = .now }
        link = .up(live)
        answerClock(confirmed: true)
    }

    private func received(_ id: UInt64, _ frame: Frame, _ arrivalUs: UInt64, _ wireBytes: Int) {
        guard case var .up(live) = link, live.attempt == id else { return }
        var whole = frame
        var recordBytes = wireBytes
        switch frame {
        case let .piece(transfer, total, offset, data):
            switch live.assemble(transfer, total, offset, data, recordLimit: state.recordLimit) {
            case .invalid:
                link = .up(live)
                lost(id, 1007, fromPeer: false)
                return
            case .incomplete:
                link = .up(live)
                return
            case let .complete(record, size):
                whole = record
                recordBytes = size
            }
        case .batch where live.assembling != nil:
            link = .up(live)
            lost(id, 1007, fromPeer: false)
            return
        case .reset:
            live.assembling = nil
        default:
            break
        }
        link = .up(live)
        _ = apply(.received(id, whole), arrivalUs: arrivalUs, wireBytes: recordBytes)
    }

    private func lost(_ id: UInt64, _ code: UInt32, fromPeer: Bool = true) {
        guard link.attempt == id else { return }
        hangup()
        _ = apply(.lost(id, code), fromPeer: fromPeer)
    }

    private func hangup() {
        let current = link
        link = .down
        current.close()
    }

    private func cancelPull(_ id: UUID) {
        if waiter?.0 == id { wake() }
    }

    private func cancelOpen() {
        guard let opening else { return }
        self.opening = nil
        opening.resume(throwing: CancellationError())
        close()
    }

    private func wake() {
        let current = waiter
        waiter = nil
        current?.1.resume()
    }
}
