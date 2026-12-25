import Foundation
import HirselCore
import XCTest

final class WindowTests: XCTestCase {
    private let want = Want(identity: Data(), args_fp: 0, result_fp: 0, recovery: .unrecovered)

    private func ready(_ grant: CallCredit) -> ClientState {
        let entry = EntryValidation(want: want, arguments: { _ in }, result: { _ in }, slots: [])
        let place = PlaceConfiguration(digest: Data(), target: "", allowance: 0, entries: [entry])
        var state = ClientState(place: place, nonce: 1)
        let config = Open(required: [], hard: Budget(bytes: 1 << 20, work: 100), reserve: Budget(bytes: 1024, work: 10))
        let welcome = Frame.welcome(Caller(issuer: 0, subject: Data()), 9, grant, 262_144, 4096, Data(), "", 0, 0, 1,
                                    StoreId(hi: 0, lo: 0), 0, QueueLimits(item_bytes: 4096, positions: 1, retained_bytes: 4096))
        for input in [StepInput.host(.open(config)), .completed(1, .credential(nil)), .completed(2, .done),
                      .received(2, welcome), .received(2, .placed(.ready(1)))] {
            state = ClientState.step(state, input).0
        }
        return state
    }

    private func apply(_ grant: CallCredit, batch: Bool, to state: inout ClientState) -> [DriverRequest] {
        let frame = batch ? Frame.batch(1, .holder, 0, [], [], [], [], grant, nil) : .credit(9, grant)
        let (next, output) = ClientState.step(state, .received(2, frame))
        state = next
        return output.effects.map(\.request)
    }

    func testRepeatedIdleCuts() {
        let idle = WindowWant(calls: 1, byte_count: 262_144, head_bytes: 0)
        for batch in [false, true] {
            var state = ready(CallCredit(calls: 8, byte_count: 262_144, share_calls: 8, share_bytes: 262_144))
            for (calls, bytes) in [(UInt32(4), UInt64(4096)), (4, 128), (1, 128), (0, 0)] {
                let grant = CallCredit(calls: 8, byte_count: 262_144, share_calls: calls, share_bytes: bytes)
                XCTAssertEqual(apply(grant, batch: batch, to: &state),
                               [.send(.window(9, idle, 8 - UInt64(calls), 262_144 - bytes, []))])
                XCTAssertTrue(apply(grant, batch: !batch, to: &state).isEmpty)
            }
        }
    }

    func testPartialGrantPreservesHeadUntilItCanSend() {
        for batch in [false, true] {
            for (calls, bytes) in [(UInt64(4), UInt64(80)), (0, 600)] {
                var state = ready(CallCredit(calls: calls, byte_count: bytes, share_calls: UInt32(calls), share_bytes: bytes))
                let call = HostCommand.call(Data([1]), want, Data(repeating: 0, count: 128), 1, Data())
                state = ClientState.step(state, .host(call)).0
                let cut = CallCredit(calls: calls, byte_count: bytes, share_calls: 0, share_bytes: 32)
                let head = WindowWant(calls: 1, byte_count: 160, head_bytes: 160)
                XCTAssertEqual(apply(cut, batch: batch, to: &state),
                               [.send(.window(9, head, calls > 0 ? 3 : 0, bytes > 160 ? 440 : 0, []))])
                XCTAssertTrue(apply(cut, batch: !batch, to: &state).isEmpty)
                let fill = CallCredit(calls: max(calls, 1), byte_count: max(bytes, 160), share_calls: 0, share_bytes: 32)
                let sent = apply(fill, batch: !batch, to: &state)
                guard case .send(.call) = sent.first else { return XCTFail("waiting call starved") }
                let idle = WindowWant(calls: 1, byte_count: 262_144, head_bytes: 0)
                XCTAssertEqual(sent.last, .send(.window(9, idle, fill.calls, fill.byte_count, [])))
            }
        }
    }
}
