import Darwin
import Foundation
import HirselCore
import HirselLive
import InputsGate
import XCTest

final class InputsTests: XCTestCase {
    func testOwnedInputsAfterReady() async throws {
        let files = FileManager.default
        let base = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let store = base.appendingPathComponent("store")
        let data = base.appendingPathComponent("data")
        let cache = base.appendingPathComponent("cache")
        defer { try? files.removeItem(at: base) }
        for directory in [store, data, cache] {
            try files.createDirectory(at: directory, withIntermediateDirectories: true)
        }
        let marker = Data("pinned-root".utf8)
        try marker.write(to: data.appendingPathComponent("state.bin"))
        for restart in [false, true] {
            let root = Darwin.open(store.path, O_RDONLY | O_DIRECTORY | O_CLOEXEC)
            guard root >= 0 else { throw POSIXError(.EBADF) }
            defer { Darwin.close(root) }
            let fd = Darwin.open(data.path, O_RDONLY | O_DIRECTORY | O_CLOEXEC)
            guard fd >= 0 else { throw POSIXError(.EBADF) }
            defer { Darwin.close(fd) }
            let unrelated = Darwin.open(cache.path, O_RDONLY | O_DIRECTORY | O_CLOEXEC)
            guard unrelated >= 0 else { throw POSIXError(.EBADF) }
            defer { Darwin.close(unrelated) }
            var arguments = restart ? ["restart"] : ["", "snapshot"]
            var environment = restart ? [:] : ["SELECTED": Data("original".utf8), "BINARY": Data([0xff])]
            var key = Data((restart ? "replacement" : "input-test-sentinel").utf8)
            let runtime = try EmbeddedPlace.start(
                grants: "Dir=\(cache.path)\nClock\nRandom\nTelemetry\nTasks\nStderr\nNet=Connect 127.0.0.1/32 1-1",
                arguments: arguments, environment: environment,
                secrets: ["api_key": EmbedSecret(material: key, uses: "verify")],
                directories: ["data_dir": EmbedDirectory(fd: fd, access: .readOnly)],
                storeHandle: (parameter: "store_dir", fd: root))
            arguments.removeAll()
            environment.removeAll()
            key.resetBytes(in: 0..<key.count)
            XCTAssertEqual(dup2(unrelated, root), root)
            XCTAssertEqual(dup2(unrelated, fd), fd)

            let session = runtime.session { Data("0102030405060708090a0b0c0d0e0f10".utf8) }
            let budget = Budget(bytes: 1_000_000, work: 10_000)
            try await session.submit(.open(Open(required: [.sessionMemory], hard: budget,
                                                reserve: Budget(bytes: 1024, work: 32))))
            let binding = Place.Modules.main.Entries.read_data
            try await session.submit(binding.command(Data([1]), HirselUnit(), deadline: 5_000))
            guard case let .page(page) = try await session.next(budget),
                  case let .batch(batch) = page.unit, let fate = batch.fates.first,
                  case let .runner(.returned(bytes), _) = fate.outcome else {
                return XCTFail("Missing read_data result")
            }
            XCTAssertEqual(try binding.result.decode(bytes), restart ? Data("replacement confirmed".utf8) : marker)
            await session.release(page.id)
            await session.close()
            try runtime.stop()
        }
    }
}
