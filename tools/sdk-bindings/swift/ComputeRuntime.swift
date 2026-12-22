import Foundation

/// Byte and step credit for one invocation.
public struct ComputeLimits: Sendable, Equatable {
    public var bytes: UInt64
    public var steps: UInt64
    public init(bytes: UInt64, steps: UInt64) {
        self.bytes = bytes
        self.steps = steps
    }
}

/// One ordered cause of an ordinary failure, at a descriptor site.
public enum ComputeCause: Sendable, Equatable {
    case overflow(site: UInt32)
    case bounds(site: UInt32)
    case division(site: UInt32)
    case unwrap(site: UInt32, message: String)
    case fail(site: UInt32, message: String)
    case cancelled(site: UInt32)
    case capacity(site: UInt32, requested: UInt64, available: UInt64)
    case outOfTime(site: UInt32, steps: UInt64)
    case stack(site: UInt32)
}

/// Why the guest refused the argument frame, at a byte offset into it.
public enum ComputeFrameError: UInt32, Sendable, Equatable {
    case truncated = 16, invalid, utf8, duplicate, trailing, schema, value, countOverflow
}

public enum ComputeRefusal: Sendable, Equatable {
    /// The bytes the argument frame or the result needs, over the descriptor's wire limit.
    case wireLimit(required: UInt64, limit: UInt64)
    case frame(ComputeFrameError, offset: UInt64)
    /// A step or view whose byte budget is below the bytes its machine holds. Nothing ran.
    case held(required: UInt64)
}

/// A run stop. The instance retired immediately; nothing was released.
public enum ComputeStop: UInt32, Sendable, Equatable {
    case hostMemory = 32
    case null = 33
}

public enum ComputeOutcome<Value> {
    case returned(Value)
    case failed([ComputeCause])
    case refused(ComputeRefusal)
    case stopped(ComputeStop)

    public func map<Other>(_ transform: (Value) throws -> Other) rethrows -> ComputeOutcome<Other> {
        switch self {
        case .returned(let value): return .returned(try transform(value))
        case .failed(let causes): return .failed(causes)
        case .refused(let refusal): return .refused(refusal)
        case .stopped(let stop): return .stopped(stop)
        }
    }
}

extension ComputeOutcome: Sendable where Value: Sendable {}
extension ComputeOutcome: Equatable where Value: Equatable {}

/// A typed open whose `Result[S, E]` returned: an owning machine or the application's refusal.
public enum ComputeOpened<Machine, Failure> {
    case ok(Machine)
    case error(Failure)
}

extension ComputeOpened: Sendable where Machine: Sendable, Failure: Sendable {}

/// The product broke its ABI. The instance that raised it is retired and destroyed.
public struct ComputeEngineFault: Error, Sendable, Equatable {
    public let message: String
}

public enum ComputeUsageError: Error, Sendable, Equatable {
    /// The owner is already running an invocation; nothing was staged.
    case reentrant
    /// The machine was closed or retired.
    case notHeld
    /// The product could not reserve a new instance. Nothing was published.
    case instanceUnavailable
    /// The linked product is not the one this binding was generated for.
    case productMismatch(String)
}

enum ComputeRole { case call, open, step, view }

/// The verified immutable operation table of the linked product.
final class ComputeProduct: @unchecked Sendable {
    let create: @convention(c) () -> OpaquePointer?
    let destroy: @convention(c) (OpaquePointer?) -> Void
    let memory: @convention(c) (OpaquePointer?) -> UnsafeMutablePointer<UInt8>?
    let control: @convention(c) (OpaquePointer?) -> UnsafePointer<HcControl>?
    let begin: @convention(c) (OpaquePointer?, UInt32, UInt32, UInt64, UInt64, UInt64, UInt64) -> UInt32
    let run: @convention(c) (OpaquePointer?) -> UInt32
    let detail: @convention(c) (OpaquePointer?, UInt32) -> UInt32
    let release: @convention(c) (OpaquePointer?) -> UInt32
    let close: @convention(c) (OpaquePointer?) -> UInt32
    let memoryBytes: UInt64
    let wireBytes: UInt32
    let sites: UInt32
    let mapKey: Bool

    init(descriptor: String, wireBytes: UInt32, sites: UInt32, mapKey: Bool) throws {
        let mismatch = { (what: String) in ComputeUsageError.productMismatch(what) }
        guard let api: UnsafePointer<HcApi> = hirsel_compute() else { throw mismatch("no operation table") }
        let table = api.pointee
        guard table.abi == 2 else { throw mismatch("compute ABI \(table.abi)") }
        guard table.size == UInt32(MemoryLayout<HcApi>.size) else { throw mismatch("operation table size") }
        // Offsets are 32-bit, so an instance spans at most 4 GiB.
        guard table.memory_bytes > 0, table.memory_bytes <= 1 << 32 else { throw mismatch("memory partition") }
        let expected = Array(descriptor.utf8)
        guard let bytes = table.descriptor, table.descriptor_length == UInt64(expected.count),
              expected.withUnsafeBytes({ memcmp($0.baseAddress!, bytes, expected.count) == 0 })
        else { throw mismatch("descriptor") }
        guard let create = table.create, let destroy = table.destroy, let memory = table.memory,
              let control = table.control, let begin = table.begin, let run = table.run,
              let detail = table.detail, let release = table.release, let close = table.close
        else { throw mismatch("missing operation") }
        self.create = create
        self.destroy = destroy
        self.memory = memory
        self.control = control
        self.begin = begin
        self.run = run
        self.detail = detail
        self.release = release
        self.close = close
        self.memoryBytes = table.memory_bytes
        self.wireBytes = wireBytes
        self.sites = sites
        self.mapKey = mapKey
    }
}

/// Status 8: the product detected an engine fault and retired the instance. Nothing is released.
private let engineFault: UInt32 = 8

/// One native instance. Its owner serializes every use and destroys it exactly once.
final class ComputeInstance {
    let product: ComputeProduct
    let handle: OpaquePointer
    let base: UnsafeMutablePointer<UInt8>

    init(_ product: ComputeProduct) throws {
        guard let handle = product.create() else { throw ComputeUsageError.instanceUnavailable }
        self.product = product
        self.handle = handle
        guard let base = product.memory(handle) else {
            product.destroy(handle)
            throw ComputeEngineFault(message: "instance has no memory")
        }
        self.base = base
        // Fully initialized from here: a throw runs deinit, which destroys the handle.
        guard (try? rest()) == 0 else { throw ComputeEngineFault(message: "invalid idle control") }
    }

    deinit { product.destroy(handle) }

    func words() throws -> [UInt32] {
        guard let control = product.control(handle) else { throw ComputeEngineFault(message: "no control record") }
        let c = control.pointee
        let words = [c.version, c.phase, c.input_offset, c.input_length, c.result_offset,
                     c.result_length, c.detail_tag, c.detail_site, c.held_low, c.held_high]
        try abi(words[0] == 2, "invalid compute ABI version")
        return words
    }

    func control(_ phase: UInt32) throws -> [UInt32] {
        let words = try words()
        try abi(words[1] == phase, "invalid compute phase")
        return words
    }

    func rest() throws -> UInt32 {
        let w = try words()
        let phase = w[1]
        try abi(zero(w, 2, 8) && (phase == 5 || (phase == 0 || phase == 4) && zero(w, 8, 10)),
                "invalid control at rest")
        return phase
    }

    func held() throws -> UInt64 {
        let w = try words()
        return UInt64(w[9]) << 32 | UInt64(w[8])
    }

    func checkSpan(_ at: UInt32, _ count: UInt32) throws {
        let memory = product.memoryBytes
        try abi((count == 0 || at > 0) && UInt64(at) <= memory && UInt64(count) <= memory - UInt64(at),
                "invalid compute span")
    }

    func copy(_ at: UInt32, _ count: UInt32) throws -> Data {
        try checkSpan(at, count)
        return Data(bytes: base + Int(at), count: Int(count))
    }
}

private func abi(_ condition: Bool, _ message: String) throws {
    if !condition { throw ComputeEngineFault(message: message) }
}

private func zero(_ words: [UInt32], _ from: Int, _ to: Int) -> Bool {
    words[from..<to].allSatisfy { $0 == 0 }
}

private func le32(_ bytes: Data, _ at: Int) -> UInt32 {
    (0..<4).reduce(0) { $0 | UInt32(bytes[bytes.startIndex + at + $1]) << (8 * $1) }
}

private func le64(_ bytes: Data, _ at: Int) -> UInt64 {
    UInt64(le32(bytes, at)) | UInt64(le32(bytes, at + 4)) << 32
}

/// Exclusive owner of at most one instance: the stateless call seat, or one machine.
final class ComputeSeat: @unchecked Sendable {
    let product: ComputeProduct
    private let lock = NSLock()
    private var instance: ComputeInstance?
    private(set) var machine = false
    private var stopped = false

    init(_ product: ComputeProduct) { self.product = product }

    /// Runs `body` with exclusive access, rejecting reentry from this or any other thread.
    private func exclusive<T>(_ body: () throws -> T) throws -> T {
        guard lock.try() else { throw ComputeUsageError.reentrant }
        defer { lock.unlock() }
        return try body()
    }

    /// Wipes and frees the instance. A machine stays retired; the call seat makes a fresh one.
    private func retire() {
        instance = nil
        if machine { stopped = true }
    }

    // No user code runs inside an invocation, so these reads wait for one on another thread.
    var held: UInt64 {
        get throws { try lock.withLock { try instance?.held() ?? 0 } }
    }

    var retired: Bool { lock.withLock { stopped } }

    func invoke(_ entry: UInt32, _ role: ComputeRole, _ input: Data, _ limits: ComputeLimits) throws
        -> ComputeOutcome<Data>
    {
        try exclusive {
            if machine && instance == nil { throw ComputeUsageError.notHeld }
            if input.count > Int(product.wireBytes) {
                return .refused(.wireLimit(required: UInt64(input.count), limit: UInt64(product.wireBytes)))
            }
            let live = try instance ?? ComputeInstance(product)
            instance = live
            do {
                return try execute(live, entry, role, input, limits)
            } catch let fault as ComputeEngineFault {
                retire()
                throw fault
            }
        }
    }

    private func execute(
        _ live: ComputeInstance, _ entry: UInt32, _ role: ComputeRole, _ input: Data, _ limits: ComputeLimits
    ) throws -> ComputeOutcome<Data> {
        let p = product, h = live.handle
        var keyLow: UInt64 = 0, keyHigh: UInt64 = 0
        // A machine keeps the key it opened with.
        if p.mapKey && !machine {
            var random = SystemRandomNumberGenerator()
            (keyLow, keyHigh) = (random.next(), random.next())
        }
        let size = UInt32(input.count)
        var status = p.begin(h, entry, size, limits.bytes, limits.steps, keyLow, keyHigh)
        if status == engineFault { throw ComputeEngineFault(message: "begin faulted") }
        if status == 3 { return try stop(live) }
        if status == 4 && machine {
            let required = try live.held()
            try abi(required > limits.bytes, "invalid begin status")
            return .refused(.held(required: required))
        }
        try abi(status == 0, "invalid begin status")
        let staged = try live.control(1)
        try abi(staged[3] == size && zero(staged, 4, 8), "invalid staged size")
        try live.checkSpan(staged[2], size)
        input.copyBytes(to: live.base + Int(staged[2]), count: input.count)
        status = p.run(h)
        if status == engineFault { throw ComputeEngineFault(message: "run faulted") }
        if status == 3 { return try stop(live) }
        let outcome: ComputeOutcome<Data>
        var returned = false
        if status == 1 || status == 2 || status == 5 {
            outcome = try details(live, status)
        } else {
            try abi(status == 0, "invalid run status")
            let row = try live.control(2)
            try abi(zero(row, 2, 4) && zero(row, 6, 8) && row[5] <= p.wireBytes, "invalid result header")
            // Copied before release, so a later decode failure can never replay the step.
            outcome = .returned(try live.copy(row[4], row[5]))
            returned = true
        }
        status = p.release(h)
        if status == engineFault { throw ComputeEngineFault(message: "release faulted") }
        try abi(status == 0, "invalid release status")
        let phase = try live.rest()
        if machine {
            try abi(phase == (role == .step && !returned ? 4 : 5), "invalid rest")
        } else {
            try abi(phase == 0 || phase == 5 && role == .open && returned, "invalid rest")
        }
        if phase == 4 { retire() }
        return outcome
    }

    private func stop(_ live: ComputeInstance) throws -> ComputeOutcome<Data> {
        let row = try live.control(4)
        guard let reason = ComputeStop(rawValue: row[6]), zero(row, 2, 6), row[7] == 0 else {
            throw ComputeEngineFault(message: "invalid terminal stop")
        }
        retire()
        return .stopped(reason)
    }

    private func details(_ live: ComputeInstance, _ status: UInt32) throws -> ComputeOutcome<Data> {
        let first = try live.control(3)
        try abi(zero(first, 2, 6), "partial result on failure")
        var causes: [ComputeCause] = []
        var refusal: ComputeRefusal?
        // A distinct nonempty cause record fits in the instance's memory for each detail.
        for index in 0...UInt32(min(product.memoryBytes / 32, UInt64(UInt32.max - 1))) {
            let code = product.detail(live.handle, index)
            if code == engineFault { throw ComputeEngineFault(message: "detail faulted") }
            if code == 6 {
                try abi(zero(try live.control(3), 4, 8), "invalid end of details")
                if let refusal { return .refused(refusal) }
                try abi(!causes.isEmpty, "invalid end of details")
                return .failed(causes)
            }
            try abi(code == 0, "invalid detail status")
            let row = try live.control(3)
            let kind = row[6], site = row[7]
            try abi(row[5] == 32 && (index != 0 || kind == first[6] && site == first[7]), "invalid detail header")
            // Each record is copied before the next detail is requested.
            let record = try live.copy(row[4], 32)
            try abi(le32(record, 0) == kind && le32(record, 4) == site, "invalid detail record")
            let a = le64(record, 8), b = le64(record, 16)
            if status == 1 {
                guard index == 0, let frame = ComputeFrameError(rawValue: kind) else {
                    throw ComputeEngineFault(message: "invalid codec refusal")
                }
                refusal = .frame(frame, offset: a)
                continue
            }
            if status == 5 {
                try abi(index == 0 && kind == 24, "invalid wire refusal")
                refusal = .wireLimit(required: a, limit: b)
                continue
            }
            try abi(kind > 0 && kind < 10 && site <= product.sites, "invalid failure kind or site")
            func message() throws -> String {
                let text = try live.copy(le32(record, 24), le32(record, 28))
                guard let message = String(data: text, encoding: .utf8) else {
                    throw ComputeEngineFault(message: "invalid failure message")
                }
                return message
            }
            switch kind {
            case 1: causes.append(.overflow(site: site))
            case 2: causes.append(.bounds(site: site))
            case 3: causes.append(.division(site: site))
            case 4: causes.append(.unwrap(site: site, message: try message()))
            case 5: causes.append(.fail(site: site, message: try message()))
            case 6: causes.append(.cancelled(site: site))
            case 7: causes.append(.capacity(site: site, requested: a, available: b))
            case 8: causes.append(.outOfTime(site: site, steps: a))
            default: causes.append(.stack(site: site))
            }
        }
        throw ComputeEngineFault(message: "unterminated detail sequence")
    }

    /// Opens on a fresh instance. The seat becomes a machine only when the instance is held,
    /// which must agree with the decoded result. A decode failure destroys the instance.
    static func open<T: Sendable & Equatable>(
        _ product: ComputeProduct, _ entry: UInt32, _ input: Data, _ limits: ComputeLimits,
        _ codec: HirselCodec<T>, opened: (T) -> Bool
    ) throws -> (ComputeOutcome<T>, ComputeMachine?) {
        let seat = ComputeSeat(product)
        let outcome = try seat.invoke(entry, .open, input, limits).decode(codec)
        return try seat.exclusive {
            let made = try seat.instance?.rest() == 5
            var expected = false
            if case .returned(let value) = outcome { expected = opened(value) }
            if made != expected {
                seat.retire()
                throw ComputeEngineFault(message: "invalid open result")
            }
            seat.machine = made
            // An unmade seat drops here and destroys its idle instance.
            return (outcome, made ? ComputeMachine(seat) : nil)
        }
    }

    static func openMachine<M>(
        _ product: ComputeProduct, _ entry: UInt32, _ input: Data, _ limits: ComputeLimits,
        _ codec: HirselCodec<HirselUnit>, _ wrap: (ComputeMachine) -> M
    ) throws -> ComputeOutcome<M> {
        let (outcome, machine) = try open(product, entry, input, limits, codec) { _ in true }
        return outcome.map { _ in wrap(machine!) }
    }

    static func openResult<M, E: Sendable & Equatable>(
        _ product: ComputeProduct, _ entry: UInt32, _ input: Data, _ limits: ComputeLimits,
        _ codec: HirselCodec<HirselResult<HirselUnit, E>>, _ wrap: (ComputeMachine) -> M
    ) throws -> ComputeOutcome<ComputeOpened<M, E>> {
        let (outcome, machine) = try open(product, entry, input, limits, codec) {
            if case .ok = $0 { return true }
            return false
        }
        return outcome.map { (value) -> ComputeOpened<M, E> in
            switch value {
            case .ok: return .ok(wrap(machine!))
            case .error(let failure): return .error(failure)
            }
        }
    }

    /// Discards held state, returns the instance to idle and destroys it. Runs no guest finalizers.
    func close() throws {
        try exclusive {
            guard let live = instance else { return }
            instance = nil
            let status = product.close(live.handle)
            if status == engineFault {
                stopped = true
                throw ComputeEngineFault(message: "close faulted")
            }
            do {
                try abi(status == 0 && live.rest() == 0, "invalid close")
            } catch {
                stopped = true
                throw error
            }
        }
    }
}

/// The state and lifetime shared by every generated machine.
public final class ComputeMachine: @unchecked Sendable {
    let seat: ComputeSeat
    init(_ seat: ComputeSeat) { self.seat = seat }

    /// Bytes the held state retains, debited from each step's and view's byte budget.
    public var held: UInt64 { get throws { try seat.held } }
    /// The machine stopped or failed a step; it can no longer be used.
    public var retired: Bool { seat.retired }
    public func close() throws { try seat.close() }
}

extension ComputeOutcome where Value == Data {
    func decode<T: Sendable & Equatable>(_ codec: HirselCodec<T>) throws -> ComputeOutcome<T> {
        try map { try codec.decode($0) }
    }
}
