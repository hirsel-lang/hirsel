import Foundation
@testable import HirselCore
import XCTest

private struct CloseMatrixRow: Decodable {
    let code: UInt32
    let welcomed: Bool
    let outcome: String
    let retryable: Bool
    let reported_close_code: UInt32?
}

private struct TraceStep: Decodable {
    let action: String
    let intent: UInt8?
    let call_kind: String?
    let arg: String?
    let code: UInt32?
    let token: String?
    let token_failed: Bool?
    let refusal: String?
    let expect_state: String?
    let expect_auto_retry: Bool?
    let expect_credential_requested: Bool?
    let check_close_code: Bool?
    let expect_close_code: UInt32?
    let expect_unknown: [UInt8]?
    let expect_unknown_at_least: [UInt8]?
    let expect_unknown_total: [UInt8]?
    let expect_retained: [UInt8]?
    let expect_replayed_same_identity: Bool?
    let expect_ambiguous_replayed: Int?
    let expect_settled_ok: [UInt8]?
}

private struct ReconnectTrace: Decodable {
    let name: String
    let initial_credential: String?
    let steps: [TraceStep]
}

private struct ReconnectTracesFile: Decodable {
    let contract: String
    let close_matrix: [CloseMatrixRow]
    let traces: [ReconnectTrace]
}

private struct SentRecovered {
    let intent: UInt8
    let stream: StreamId
    let p: UInt64
    let arg: Data
}

final class ReconnectTracesTests: XCTestCase {
    private let recoveredWant = Want(identity: Data([0]), args_fp: 1, result_fp: 2, recovery: .recovered)
    private let grantedWant = Want(identity: Data([1]), args_fp: 1, result_fp: 2, recovery: nil)
    private let unrecoveredWant = Want(identity: Data([2]), args_fp: 1, result_fp: 2, recovery: .unrecovered)
    private let bigBudget = Budget(bytes: 1_000_000, work: 10_000)

    private var openConfig: Open {
        Open(required: [], hard: bigBudget, reserve: Budget(bytes: 1024, work: 32))
    }

    private func loadFixture() throws -> ReconnectTracesFile {
        var candidates: [URL] = []
        if let envPath = ProcessInfo.processInfo.environment["HIRSEL_RECONNECT_TRACES"], !envPath.isEmpty {
            candidates.append(URL(fileURLWithPath: envPath))
        }
        let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        candidates.append(
            here.deletingLastPathComponent()
                .deletingLastPathComponent()
                .appendingPathComponent("Fixtures/client-reconnect-traces.json")
        )
        candidates.append(here.appendingPathComponent("Fixtures/client-reconnect-traces.json"))
        candidates.append(
            here.deletingLastPathComponent()
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .deletingLastPathComponent()
                .appendingPathComponent("core/programs/runner/tests/client-reconnect-traces.json")
        )
        for url in candidates where FileManager.default.fileExists(atPath: url.path) {
            let raw = try Data(contentsOf: url)
            return try JSONDecoder().decode(ReconnectTracesFile.self, from: raw)
        }
        throw NSError(domain: "ReconnectTracesTests", code: 1, userInfo: [
            NSLocalizedDescriptionKey: "client-reconnect-traces.json not found in \(candidates.map(\.path))"
        ])
    }

    private func makePlace() -> PlaceConfiguration {
        let entries = [
            EntryValidation(want: recoveredWant, arguments: { _ in }, result: { _ in }, slots: [], kind: .call),
            EntryValidation(want: grantedWant, arguments: { _ in }, result: { _ in }, slots: [], kind: .granted),
            EntryValidation(want: unrecoveredWant, arguments: { _ in }, result: { _ in }, slots: [], kind: .call),
        ]
        return PlaceConfiguration(digest: Data([0x25, 0x63]), target: "trace", allowance: 1_048_576, entries: entries)
    }

    private func makeWelcome(epoch: UInt64) -> Frame {
        .welcome(
            Caller(issuer: 3, subject: Data([1, 2])),
            epoch,
            CallCredit(calls: 64, byte_count: 262_144, share_calls: 64, share_bytes: 262_144),
            262_144,
            65_536,
            Data([0x25, 0x63]),
            "trace",
            1_048_576,
            1_369_353_600_000,
            100_000,
            StoreId(hi: 7, lo: 8),
            3,
            QueueLimits(item_bytes: 65_536, positions: 64, retained_bytes: 262_144)
        )
    }

    private func outcomeName(_ outcome: ReconnectOutcome) -> String {
        switch outcome {
        case .transient: return "transient"
        case .refreshCredential: return "refresh_credential"
        case .bindingRevoked: return "binding_revoked"
        case .connectDenied: return "connect_denied"
        case .incompatible: return "incompatible"
        }
    }

    private func outcomeRetryable(_ outcome: ReconnectOutcome) -> Bool {
        switch outcome {
        case .transient, .refreshCredential: return true
        case .bindingRevoked, .connectDenied, .incompatible: return false
        }
    }

    func testSharedCloseMatrixMatchesSwiftClassifyClose() throws {
        let fixture = try loadFixture()
        XCTAssertEqual(fixture.contract, "hirsel.client.reconnect.v1")
        XCTAssertEqual(fixture.close_matrix.count, 40)
        for row in fixture.close_matrix {
            let got = ClientState.classifyClose(welcomed: row.welcomed, code: row.code)
            XCTAssertEqual(outcomeName(got), row.outcome, "code=\(row.code) welcomed=\(row.welcomed)")
            XCTAssertEqual(outcomeRetryable(got), row.retryable, "retryable code=\(row.code) welcomed=\(row.welcomed)")

            var state = ClientState(place: makePlace(), nonce: 77)
            let openOut = ClientState.step(state, .host(.open(openConfig)))
            state = openOut.0
            let credOp = openOut.1.effects.first { $0.request == .credential }!.operation
            let connOut = ClientState.step(state, .completed(credOp, .credential(Data("tok".utf8))))
            state = connOut.0
            let attempt = connOut.1.effects.first { $0.request == .connect }!.operation
            state = ClientState.step(state, .completed(attempt, .done)).0
            if row.welcomed {
                let wOut = ClientState.step(state, .received(attempt, makeWelcome(epoch: 1)))
                state = wOut.0
                if let clockOp = wOut.1.effects.first(where: { $0.request == .clock })?.operation {
                    state = ClientState.step(state, .completed(clockOp, .time(100))).0
                }
                for slot in UInt32(0)..<3 {
                    state = ClientState.step(state, .received(attempt, .placed(.ready(slot)))).0
                }
            }
            state = ClientState.step(state, .lost(attempt, row.code)).0
            XCTAssertEqual(state.lastCloseCode, row.reported_close_code, "reported closeCode code=\(row.code) welcomed=\(row.welcomed)")
        }
    }

    func testSharedReconnectTracesMatchSwiftKernel() throws {
        let fixture = try loadFixture()
        XCTAssertEqual(fixture.traces.count, 17)

        for trace in fixture.traces {
            var state = ClientState(place: makePlace(), nonce: 77)
            var attempt: UInt64 = 0
            var epoch: UInt64 = 0
            var clockMs: UInt64 = 100
            var pendingCredentialOp: UInt64? = nil
            var recovered: [SentRecovered] = []
            var replayedSame = false
            var ambiguousReplayed = 0
            var endedReason: EndReason? = nil
            var settledUnknown: [UInt8] = []
            var allSettledUnknown: [UInt8] = []
            var settledOk: [UInt8] = []

            func inspectSentCall(_ frame: Frame) {
                guard case let .call(starts, _) = frame else { return }
                for start in starts {
                    switch start {
                    case let .streamStart(_, item):
                        if item.slot == 0 {
                            if recovered.contains(where: { $0.stream == item.stream && $0.p == item.p && $0.arg == item.arg }) {
                                replayedSame = true
                            } else if let pending = state.pending.first(where: { $0.entry == recoveredWant && $0.arguments == item.arg }) {
                                recovered.append(SentRecovered(intent: pending.intent[0], stream: item.stream, p: item.p, arg: item.arg))
                            }
                        } else if epoch > 1 {
                            ambiguousReplayed += 1
                        }
                    case .localStart:
                        if epoch > 1 {
                            ambiguousReplayed += 1
                        }
                    default:
                        break
                    }
                }
            }

            func drainPublications() {
                while true {
                    let (next, out) = ClientState.step(state, .host(.pull(bigBudget)))
                    state = next
                    guard case let .page(page) = out.pull else { return }
                    let fates: [Fate]
                    switch page.unit {
                    case let .batch(batch): fates = batch.fates
                    case let .gap(gap): fates = gap.fates
                    case let .ended(end):
                        endedReason = end.reason
                        fates = end.fates
                    case .room, .latest:
                        fates = []
                    }
                    for fate in fates {
                        switch fate.outcome {
                        case .locallyUnknown:
                            settledUnknown.append(fate.intent[0])
                            allSettledUnknown.append(fate.intent[0])
                        case .runner(.returned, _): settledOk.append(fate.intent[0])
                        default: break
                        }
                    }
                    state = ClientState.step(state, .host(.release(page.id))).0
                }
            }

            func processEffects(_ effects: [StepEffect]) {
                for effect in effects {
                    switch effect.request {
                    case .credential:
                        pendingCredentialOp = effect.operation
                    case .connect:
                        attempt = effect.operation
                        let (next, out) = ClientState.step(state, .completed(effect.operation, .done))
                        state = next
                        XCTAssertNil(out.refusal, trace.name)
                        processEffects(out.effects)
                    case .clock:
                        clockMs += 10
                        let (next, out) = ClientState.step(state, .completed(effect.operation, .time(clockMs)))
                        state = next
                        XCTAssertNil(out.refusal, trace.name)
                        processEffects(out.effects)
                    case let .send(frame):
                        inspectSentCall(frame)
                        let (next, out) = ClientState.step(state, .completed(effect.operation, .done))
                        state = next
                        XCTAssertNil(out.refusal, trace.name)
                        processEffects(out.effects)
                    case .hangup:
                        let (next, out) = ClientState.step(state, .completed(effect.operation, .done))
                        state = next
                        XCTAssertNil(out.refusal, trace.name)
                        processEffects(out.effects)
                    default:
                        XCTFail("unexpected effect in \(trace.name)")
                    }
                }
            }

            func supplyCredential(_ token: String?, failed: Bool = false) {
                guard let op = pendingCredentialOp else {
                    XCTFail("\(trace.name): expected pending credential op")
                    return
                }
                pendingCredentialOp = nil
                let completion: Completion = failed
                    ? .failed("CredentialUnavailable")
                    : .credential(token.map { Data($0.utf8) })
                let (next, out) = ClientState.step(state, .completed(op, completion))
                state = next
                XCTAssertNil(out.refusal, trace.name)
                processEffects(out.effects)
                drainPublications()
            }

            func finishWelcome() {
                epoch += 1
                let (next, out) = ClientState.step(state, .received(attempt, makeWelcome(epoch: epoch)))
                state = next
                XCTAssertNil(out.refusal, trace.name)
                processEffects(out.effects)
                for slot in UInt32(0)..<3 {
                    let (n2, o2) = ClientState.step(state, .received(attempt, .placed(.ready(slot))))
                    state = n2
                    XCTAssertNil(o2.refusal, trace.name)
                    processEffects(o2.effects)
                }
                drainPublications()
            }

            func currentStateLabel() -> String {
                if state.isEnded {
                    if case .subjectTooLong = state.handshakeRefusal { return "terminal_subject_too_long" }
                    switch state.lastReconnectOutcome {
                    case .incompatible: return "terminal_incompatible"
                    case .bindingRevoked: return "terminal_revoked"
                    case .connectDenied: return "terminal_denied"
                    case .refreshCredential: return "terminal_unbound"
                    default:
                        if endedReason == .malformed { return "terminal_incompatible" }
                        if endedReason == .fenced { return "terminal_unbound" }
                        return "terminated"
                    }
                }
                if state.isOffline {
                    switch state.handshakeRefusal {
                    case .behind: return "handshake_behind"
                    case .bookmarkReset: return "handshake_bookmark_reset"
                    default: return "retryable"
                    }
                }
                if pendingCredentialOp != nil { return "refresh_credential" }
                if !state.awaitingWelcome { return "ready" }
                return "await_welcome"
            }

            for step in trace.steps {
                settledUnknown.removeAll()
                settledOk.removeAll()
                replayedSame = false

                switch step.action {
                case "connect_ready":
                    let (next, out) = ClientState.step(state, .host(.open(openConfig)))
                    state = next
                    XCTAssertNil(out.refusal, trace.name)
                    processEffects(out.effects)
                    supplyCredential(trace.initial_credential)
                    finishWelcome()
                case "connect_await_welcome":
                    let (next, out) = ClientState.step(state, .host(.open(openConfig)))
                    state = next
                    XCTAssertNil(out.refusal, trace.name)
                    processEffects(out.effects)
                    supplyCredential(trace.initial_credential)
                case "send_call":
                    let id = step.intent!
                    let want: Want
                    switch step.call_kind! {
                    case "recovered": want = recoveredWant
                    case "granted": want = grantedWant
                    case "unrecovered": want = unrecoveredWant
                    default:
                        XCTFail("unknown call_kind")
                        return
                    }
                    let arg = Data(step.arg!.utf8)
                    let (next, out) = ClientState.step(state, .host(.call(Data([id]), want, arg, 5_000, Data())))
                    state = next
                    XCTAssertNil(out.refusal, trace.name)
                    processEffects(out.effects)
                case "lose":
                    let (next, out) = ClientState.step(state, .lost(attempt, step.code!))
                    state = next
                    XCTAssertNil(out.refusal, trace.name)
                    processEffects(out.effects)
                    drainPublications()
                case "supply_credential", "supply_credential_await_welcome":
                    supplyCredential(step.token, failed: step.token_failed == true)
                case "supply_credential_ready":
                    supplyCredential(step.token, failed: step.token_failed == true)
                    finishWelcome()
                case "reconnect_ready":
                    let (next, out) = ClientState.step(state, .host(.reconnect))
                    state = next
                    XCTAssertNil(out.refusal, trace.name)
                    processEffects(out.effects)
                    supplyCredential(step.token)
                    finishWelcome()
                case "refusal":
                    let frame: Frame
                    switch step.refusal! {
                    case "subject_too_long":
                        frame = .subjectTooLong(64, 70)
                    case "behind":
                        frame = .refusedOpen(.behind(StorePosition(store: StoreId(hi: 7, lo: 8), branch: 3, version: 4)))
                    case "bookmark_reset":
                        frame = .reset(4, .holder, 0, [], [], [])
                    default:
                        XCTFail("unknown refusal")
                        return
                    }
                    let (next, out) = ClientState.step(state, .received(attempt, frame))
                    state = next
                    XCTAssertNil(out.refusal, trace.name)
                    processEffects(out.effects)
                    drainPublications()
                case "reply_ok", "reply_history_unavailable":
                    let id = step.intent!
                    guard let rec = recovered.first(where: { $0.intent == id }) else {
                        XCTFail("\(trace.name): missing recovered record for \(id)")
                        return
                    }
                    let outcome: Outcome = step.action == "reply_ok" ? .returned(Data("ok".utf8)) : .refused(.historyUnavailable)
                    let batch = Frame.batch(epoch + 10, .holder, 0, [], [Done(stream: rec.stream, p: rec.p, outcome: outcome)], [], [], nil, nil)
                    let (next, out) = ClientState.step(state, .received(attempt, batch))
                    state = next
                    XCTAssertNil(out.refusal, trace.name)
                    processEffects(out.effects)
                    drainPublications()
                default:
                    XCTFail("unknown action \(step.action)")
                }

                if let expected = step.expect_state {
                    XCTAssertEqual(currentStateLabel(), expected, "\(trace.name): state mismatch")
                }
                if let expected = step.expect_auto_retry {
                    let label = currentStateLabel()
                    let autoRetry = label == "retryable" || label == "refresh_credential"
                    XCTAssertEqual(autoRetry, expected, "\(trace.name): auto_retry mismatch")
                }
                if let expected = step.expect_credential_requested {
                    XCTAssertEqual(pendingCredentialOp != nil, expected, "\(trace.name): credential_requested mismatch")
                }
                if step.check_close_code == true {
                    XCTAssertEqual(state.lastCloseCode, step.expect_close_code, "\(trace.name): lastCloseCode mismatch")
                }
                if let expected = step.expect_unknown {
                    XCTAssertEqual(settledUnknown.sorted(), expected.sorted(), "\(trace.name): settled_unknown mismatch")
                }
                if let expected = step.expect_unknown_at_least {
                    for id in expected {
                        XCTAssertTrue(settledUnknown.contains(id), "\(trace.name): missing unknown intent \(id)")
                    }
                }
                if let expected = step.expect_unknown_total {
                    XCTAssertEqual(allSettledUnknown.sorted(), expected.sorted(), "\(trace.name): all_settled_unknown mismatch")
                }
                if let expected = step.expect_retained {
                    XCTAssertEqual(state.pending.map { $0.intent[0] }.sorted(), expected.sorted(), "\(trace.name): retained mismatch")
                }
                if let expected = step.expect_replayed_same_identity {
                    XCTAssertEqual(replayedSame, expected, "\(trace.name): replayed_same_identity mismatch")
                }
                if let expected = step.expect_ambiguous_replayed {
                    XCTAssertEqual(ambiguousReplayed, expected, "\(trace.name): ambiguous_replayed mismatch")
                }
                if let expected = step.expect_settled_ok {
                    XCTAssertEqual(settledOk.sorted(), expected.sorted(), "\(trace.name): settled_ok mismatch")
                }
            }
        }
    }
}
