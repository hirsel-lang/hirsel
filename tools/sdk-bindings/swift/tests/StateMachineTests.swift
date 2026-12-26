import Foundation
@testable import HirselCore
import HirselLive
import XCTest

private struct DialBoom: Error {}

private final class MockTransport: FrameTransport, @unchecked Sendable {
    private let lock = NSLock()
    private var incoming: [Result<Data, any Error>] = []
    private var receiveWaiter: CheckedContinuation<Data, any Error>?
    private var sentFrames: [Frame] = []
    private var sendWaiters: [CheckedContinuation<Void, Never>] = []
    private var _closeCount = 0
    private var _startCount = 0
    private let onStart: (@Sendable () -> Void)?
    private let onSend: (@Sendable (Frame) -> Void)?

    init(
        onStart: (@Sendable () -> Void)? = nil,
        onSend: (@Sendable (Frame) -> Void)? = nil
    ) {
        self.onStart = onStart
        self.onSend = onSend
    }

    var closeCount: Int { lock.withLock { _closeCount } }
    var startCount: Int { lock.withLock { _startCount } }
    var sent: [Frame] { lock.withLock { sentFrames } }

    func enqueue(_ result: Result<Data, any Error>) {
        let waiter: CheckedContinuation<Data, any Error>? = lock.withLock {
            if let current = receiveWaiter {
                receiveWaiter = nil
                return current
            }
            incoming.append(result)
            return nil
        }
        waiter?.resume(with: result)
    }

    func enqueueFrame(_ frame: Frame) throws {
        enqueue(.success(try FrameCodec.encode(frame)))
    }

    func waitForSendCount(_ count: Int) async {
        while true {
            let ready = lock.withLock { sentFrames.count >= count }
            if ready { return }
            await withCheckedContinuation { continuation in
                let resumeNow = lock.withLock { () -> Bool in
                    if sentFrames.count >= count { return true }
                    sendWaiters.append(continuation)
                    return false
                }
                if resumeNow { continuation.resume() }
            }
        }
    }

    func start() {
        lock.withLock { _startCount += 1 }
        onStart?()
    }

    func send(_ bytes: Data) async throws {
        let frame = try FrameCodec.decode(bytes)
        let waiters: [CheckedContinuation<Void, Never>] = lock.withLock {
            sentFrames.append(frame)
            let list = sendWaiters
            sendWaiters.removeAll()
            return list
        }
        for waiter in waiters { waiter.resume() }
        onSend?(frame)
    }

    func receive(limit: Int) async throws -> Data {
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { continuation in
                let immediate: Result<Data, any Error>? = lock.withLock {
                    if !incoming.isEmpty { return incoming.removeFirst() }
                    receiveWaiter = continuation
                    return nil
                }
                if let immediate { continuation.resume(with: immediate) }
            }
        } onCancel: {
            let waiter: CheckedContinuation<Data, any Error>? = lock.withLock {
                let current = receiveWaiter
                receiveWaiter = nil
                return current
            }
            waiter?.resume(throwing: CancellationError())
        }
    }

    func close() {
        let waiter: CheckedContinuation<Data, any Error>? = lock.withLock {
            _closeCount += 1
            let current = receiveWaiter
            receiveWaiter = nil
            return current
        }
        waiter?.resume(throwing: TransportFailure.closed(1006, fromPeer: false))
    }
}

final class StateMachineTests: XCTestCase {
    private let recoveredWant = Want(identity: Data([1]), args_fp: 0, result_fp: 0, recovery: .recovered)
    private let unrecoveredWant = Want(identity: Data([2]), args_fp: 0, result_fp: 0, recovery: .unrecovered)
    private let grantedWant = Want(identity: Data([3]), args_fp: 0, result_fp: 0, recovery: nil)
    private let queryWant = Want(identity: Data([4]), args_fp: 0, result_fp: 0, recovery: nil)

    private let bigBudget = Budget(bytes: 1 << 20, work: 100)
    private var openConfig: Open {
        Open(required: [], hard: bigBudget, reserve: Budget(bytes: 1024, work: 10))
    }

    private func makePlace() -> PlaceConfiguration {
        let entries = [
            EntryValidation(want: recoveredWant, arguments: { _ in }, result: { _ in }, slots: [], kind: .call),
            EntryValidation(want: unrecoveredWant, arguments: { _ in }, result: { _ in }, slots: [], kind: .call),
            EntryValidation(want: grantedWant, arguments: { _ in }, result: { _ in }, slots: [], kind: .granted),
            EntryValidation(want: queryWant, arguments: { _ in }, result: { _ in }, slots: [], kind: .query),
        ]
        return PlaceConfiguration(digest: Data(), target: "", allowance: 0, entries: entries)
    }

    private func makeWelcome(
        epoch: UInt64 = 1,
        grant: CallCredit = CallCredit(calls: 8, byte_count: 262_144, share_calls: 8, share_bytes: 262_144),
        frameLimit: UInt32 = 262_144,
        time: UInt64 = 1_000,
        ttl: UInt64 = 60_000,
        store: StoreId = StoreId(hi: 7, lo: 8),
        branch: UInt32 = 3
    ) -> Frame {
        .welcome(
            Caller(issuer: 0, subject: Data("alice".utf8)),
            epoch,
            grant,
            frameLimit,
            4096,
            Data(),
            "",
            0,
            time,
            ttl,
            store,
            branch,
            QueueLimits(item_bytes: 4096, positions: 1, retained_bytes: 4096)
        )
    }

    @discardableResult
    private func step(_ state: inout ClientState, _ input: StepInput, fromPeer: Bool = true) -> StepOutput {
        let (next, output) = ClientState.step(state, input, arrivalUs: 0, fromPeer: fromPeer)
        state = next
        return output
    }

    private func connectAndReady(
        _ state: inout ClientState,
        welcome: Frame,
        isReconnect: Bool = false
    ) -> (attempt: UInt64, hello: Frame?) {
        let startOut = step(&state, .host(isReconnect ? .reconnect : .open(openConfig)))
        let credOp = startOut.effects.first { $0.request == .credential }!.operation
        let connOut = step(&state, .completed(credOp, .credential(nil)))
        let attempt = connOut.effects.first { $0.request == .connect }!.operation
        let helloOut = step(&state, .completed(attempt, .done))
        let hello = helloOut.effects.compactMap { effect -> Frame? in
            if case let .send(frame) = effect.request { return frame }
            return nil
        }.first
        let welcomeOut = step(&state, .received(attempt, welcome))
        if let clockOp = welcomeOut.effects.first(where: { $0.request == .clock })?.operation {
            _ = step(&state, .completed(clockOp, .time(100)))
        }
        for slot in UInt32(0)..<4 {
            _ = step(&state, .received(attempt, .placed(.ready(slot))))
        }
        return (attempt, hello)
    }

    private func pullAll(_ state: inout ClientState) -> [Publication] {
        var out: [Publication] = []
        while true {
            let result = step(&state, .host(.pull(bigBudget))).pull
            guard case let .page(page) = result else { break }
            out.append(page.unit)
            _ = step(&state, .host(.release(page.id)))
        }
        return out
    }

    func testIntentFullLifecycleAndReplayHistoryUnavailable() {
        var state = ClientState(place: makePlace(), nonce: 10)
        let (attempt1, _) = connectAndReady(&state, welcome: makeWelcome(epoch: 1))

        let id = Data([0xAA])
        let callOut = step(&state, .host(.call(id, recoveredWant, Data([1, 2, 3]), 5_000, Data())))
        // Needs a fresh clock sample before picking a lane.
        XCTAssertEqual(state.pending.map(\.phase), [.queued])
        let clockOp = callOut.effects.first { $0.request == .clock }!.operation
        let sentOut = step(&state, .completed(clockOp, .time(200)))
        guard case let .send(.call(starts, _))? = sentOut.effects.map(\.request).first,
              case let .streamStart(_, item) = starts.first else {
            return XCTFail("expected streamStart call")
        }
        XCTAssertEqual(state.pending.map(\.phase), [.sent(0)])

        // Transport loss moves replayable stream call to .retryStream (.persisted(0)).
        _ = step(&state, .lost(attempt1, 1006))
        XCTAssertTrue(state.isOffline)
        XCTAssertEqual(state.pending.map(\.phase), [.persisted(0)])
        _ = pullAll(&state)

        // Reconnect replays on the exact same stream and position.
        let (attempt2, _) = connectAndReady(&state, welcome: makeWelcome(epoch: 2), isReconnect: true)
        XCTAssertEqual(state.pending.map(\.phase), [.sent(0)])

        // Replay receiving .refused(.historyUnavailable) becomes .locallyUnknown.
        _ = step(
            &state,
            .received(
                attempt2,
                .batch(1, .holder, 0, [], [Done(stream: item.stream, p: 0, outcome: .refused(.historyUnavailable))], [], [], nil, nil)
            )
        )
        let pubs = pullAll(&state)
        guard case let .batch(batch)? = pubs.first else { return XCTFail("expected batch") }
        XCTAssertEqual(batch.fates, [Fate(intent: id, outcome: .locallyUnknown)])
        XCTAssertTrue(state.pending.isEmpty)
    }

    func testDetachIsUnsentOnlyWhileWindowRefusedRefusesUnsentAndRetryStream() {
        let zeroGrant = CallCredit(calls: 0, byte_count: 0, share_calls: 0, share_bytes: 0)
        var state = ClientState(place: makePlace(), nonce: 20)
        let (attempt1, _) = connectAndReady(&state, welcome: makeWelcome(epoch: 1))

        // 1. Detach cancels an .unsent intent with .localRefusal("Cancelled").
        let unsentDetach = Data([1])
        let call1Out = step(&state, .host(.call(unsentDetach, recoveredWant, Data([1]), 5_000, Data())))
        let clockOp = call1Out.effects.first { $0.request == .clock }!.operation
        XCTAssertEqual(state.pending.map(\.phase), [.queued])
        _ = step(&state, .host(.detach(unsentDetach)))
        let detachPubs = pullAll(&state)
        guard case let .batch(detachBatch)? = detachPubs.first else { return XCTFail("expected detach batch") }
        XCTAssertEqual(detachBatch.fates, [Fate(intent: unsentDetach, outcome: .localRefusal("Cancelled"))])
        XCTAssertTrue(state.pending.isEmpty)

        // 2. Send a recovered stream call, then lose the link so it enters .retryStream.
        let retryID = Data([2])
        _ = step(&state, .host(.call(retryID, recoveredWant, Data([9, 9]), 5_000, Data())))
        _ = step(&state, .completed(clockOp, .time(250)))
        XCTAssertEqual(state.pending.map(\.phase), [.sent(0)])

        // Detach on .sendingStream is a no-op.
        _ = step(&state, .host(.detach(retryID)))
        XCTAssertTrue(pullAll(&state).isEmpty)

        _ = step(&state, .lost(attempt1, 1006))
        _ = pullAll(&state)
        XCTAssertEqual(state.pending.map(\.phase), [.persisted(0)])

        // Detach on .retryStream MUST be a no-op (only .unsent can be detached).
        _ = step(&state, .host(.detach(retryID)))
        XCTAssertTrue(pullAll(&state).isEmpty)
        XCTAssertEqual(state.pending.map(\.intent), [retryID])

        // Reconnect with zero credit so retryID stays blocked in .retryStream and advertises head_bytes = 50.
        let (attempt2, _) = connectAndReady(&state, welcome: makeWelcome(epoch: 2, grant: zeroGrant), isReconnect: true)
        XCTAssertEqual(state.pending.map(\.phase), [.persisted(0)])

        // windowRefused MUST refuse .retryStream with .locallyUnknown (NOT skip it!).
        _ = step(&state, .received(attempt2, .windowRefused(2, 50, 0)))
        let retryRefusePubs = pullAll(&state)
        guard case let .batch(retryBatch)? = retryRefusePubs.first else {
            return XCTFail("expected windowRefused batch for .retryStream")
        }
        XCTAssertEqual(retryBatch.fates, [Fate(intent: retryID, outcome: .locallyUnknown)])
        XCTAssertTrue(state.pending.isEmpty)

        // 3. windowRefused on .unsent produces .localRefusal("WindowRefused").
        let unsentRefuse = Data([3])
        _ = step(&state, .host(.call(unsentRefuse, unrecoveredWant, Data([7, 7]), 5_000, Data())))
        // Unrecovered call cost = 32 + 2 = 34.
        _ = step(&state, .received(attempt2, .windowRefused(2, 34, 0)))
        let unsentRefusePubs = pullAll(&state)
        guard case let .batch(unsentBatch)? = unsentRefusePubs.first else {
            return XCTFail("expected windowRefused batch for .unsent")
        }
        XCTAssertEqual(unsentBatch.fates, [Fate(intent: unsentRefuse, outcome: .localRefusal("WindowRefused"))])
        XCTAssertTrue(state.pending.isEmpty)
    }

    func testSubjectTooLongClearsLatestWithoutEndedPublication() {
        var state = ClientState(place: makePlace(), nonce: 30)
        let openOut = step(&state, .host(.open(openConfig)))
        let credOp = openOut.effects.first { $0.request == .credential }!.operation
        let connOut = step(&state, .completed(credOp, .credential(nil)))
        let attempt = connOut.effects.first { $0.request == .connect }!.operation
        _ = step(&state, .completed(attempt, .done))

        _ = step(&state, .host(.latest(StreamId(t: 12, n: 34))))
        XCTAssertTrue(state.hasLatest)

        let refuseOut = step(&state, .received(attempt, .subjectTooLong(64, 65)))
        XCTAssertTrue(state.isEnded)
        XCTAssertEqual(state.handshakeRefusal, .subjectTooLong(limit: 64, actual: 65))
        XCTAssertFalse(state.hasLatest)
        XCTAssertEqual(refuseOut.effects.map(\.request), [.hangup])
        XCTAssertEqual(step(&state, .host(.pull(bigBudget))).pull, .empty)
    }

    func testLostReconnectPreservesFrameLimitAndBookmark() {
        var state = ClientState(place: makePlace(), nonce: 40)
        let store = StoreId(hi: 99, lo: 100)
        let (attempt1, _) = connectAndReady(
            &state,
            welcome: makeWelcome(epoch: 1, frameLimit: 65_536, store: store, branch: 5)
        )
        XCTAssertEqual(state.receiveLimit, 65_536)

        _ = step(&state, .received(attempt1, .batch(42, .holder, 0, [], [], [], [], nil, nil)))
        _ = pullAll(&state)
        let expectedBookmark = StorePosition(store: store, branch: 5, version: 42)
        XCTAssertEqual(state.bookmark, expectedBookmark)

        _ = step(&state, .lost(attempt1, 1006))
        XCTAssertTrue(state.isOffline)
        XCTAssertEqual(state.receiveLimit, 65_536)
        XCTAssertEqual(state.bookmark, expectedBookmark)

        let (_, hello) = connectAndReady(
            &state,
            welcome: makeWelcome(epoch: 2, frameLimit: 65_536, store: store, branch: 5),
            isReconnect: true
        )
        guard case let .hello(_, window, sentBookmark, _)? = hello else {
            return XCTFail("expected Hello on reconnect")
        }
        XCTAssertEqual(window.byte_count, 65_536)
        XCTAssertEqual(sentBookmark, expectedBookmark)
        XCTAssertEqual(state.bookmark, expectedBookmark)
    }

    func testRemoteSessionSynchronousDialThrowDoesNotHang() async throws {
        let session = RemoteSession(place: makePlace()) { _, _, _ in
            throw DialBoom()
        }
        try await session.submit(.open(openConfig))
        let offline = await session.isOffline
        XCTAssertTrue(offline)
        let pulled = try await session.pull(bigBudget)
        guard case let .page(page) = pulled, case .gap = page.unit else {
            return XCTFail("expected gap after synchronous dial throw")
        }
        await session.release(page.id)
    }

    func testRemoteSessionPieceAssemblyAndResetClearing() async throws {
        let transport = MockTransport()
        let session = RemoteSession(place: makePlace()) { _, opened, _ in
            Task { opened(subprotocolName) }
            return transport
        }

        let config = openConfig
        let openTask = Task { try await session.submit(.open(config)) }
        await transport.waitForSendCount(1) // Hello
        try transport.enqueueFrame(makeWelcome(epoch: 1))
        for slot in UInt32(0)..<4 {
            try transport.enqueueFrame(.placed(.ready(slot)))
        }
        try await openTask.value

        try await session.submit(.subscribe(10, queryWant, Data()))
        await transport.waitForSendCount(2) // Subscribe
        guard case let .subscribe(wire, _, _, _, _, _) = transport.sent[1] else {
            return XCTFail("expected subscribe")
        }

        // Split a Batch carrying a Complete group into 3 pieces.
        let completeBatch = Frame.batch(
            7, .holder, 0, [.complete(wire, Data([1, 2, 3]), [], [])], [], [], [], nil, nil
        )
        let encoded = try FrameCodec.encode(completeBatch)
        let cut1 = encoded.count / 3
        let cut2 = (encoded.count * 2) / 3
        try transport.enqueueFrame(.piece(1, UInt32(encoded.count), 0, encoded.subdata(in: 0..<cut1)))
        try transport.enqueueFrame(.piece(1, UInt32(encoded.count), UInt32(cut1), encoded.subdata(in: cut1..<cut2)))
        try transport.enqueueFrame(.piece(1, UInt32(encoded.count), UInt32(cut2), encoded.subdata(in: cut2..<encoded.count)))

        let page1 = try await session.next(bigBudget)
        guard case let .page(batchPage) = page1,
              case let .batch(published) = batchPage.unit,
              published.version == 7,
              case let .complete(handle, value, _, _)? = published.groups.first else {
            return XCTFail("expected assembled batch")
        }
        XCTAssertEqual(handle, 10)
        XCTAssertEqual(value, Data([1, 2, 3]))
        await session.release(batchPage.id)

        // Partial piece interrupted by Reset clears assembling cleanly without error.
        try transport.enqueueFrame(.piece(2, UInt32(encoded.count), 0, encoded.subdata(in: 0..<cut1)))
        try transport.enqueueFrame(.reset(8, .holder, 0, [], [], []))
        let page2 = try await session.next(bigBudget)
        guard case let .page(gapPage) = page2, case let .gap(gap) = gapPage.unit else {
            return XCTFail("expected gap after reset")
        }
        XCTAssertEqual(gap.after, 7)
        await session.release(gapPage.id)

        // Mid-assembly Batch without Reset must fail as malformed.
        try transport.enqueueFrame(.piece(3, UInt32(encoded.count), 0, encoded.subdata(in: 0..<cut1)))
        try transport.enqueueFrame(.batch(9, .holder, 0, [], [], [], [], nil, nil))
        let page3 = try await session.next(bigBudget)
        guard case let .page(endPage) = page3,
              case let .ended(end) = endPage.unit,
              end.reason == .malformed else {
            return XCTFail("expected malformed end when batch interrupts piece assembly")
        }
        await session.release(endPage.id)
        XCTAssertEqual(transport.closeCount, 1)
    }

    func testRemoteSessionReentrantHangupInReceivedLeavesLinkDown() async throws {
        let transport = MockTransport()
        let session = RemoteSession(place: makePlace()) { _, opened, _ in
            Task { opened(subprotocolName) }
            return transport
        }

        let config = openConfig
        let openTask = Task { try await session.submit(.open(config)) }
        await transport.waitForSendCount(1) // Hello (proves link = .up was written before apply in opened)
        // Delivering SubjectTooLong during awaitingWelcome triggers synchronous .hangup inside apply(.received).
        try transport.enqueueFrame(.subjectTooLong(64, 70))

        do {
            try await openTask.value
            XCTFail("expected SubjectTooLong refusal")
        } catch let refusal as HandshakeRefusal {
            XCTAssertEqual(refusal, .subjectTooLong(limit: 64, actual: 70))
        }
        XCTAssertEqual(transport.closeCount, 1)
        let refusal = await session.handshakeRefusal
        XCTAssertEqual(refusal, .subjectTooLong(limit: 64, actual: 70))
    }
}
