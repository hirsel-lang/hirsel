import Foundation

public enum HirselCodecError: Error, Equatable, Sendable {
    case truncated, trailingBytes, invalidTag, invalidScalar, invalidUTF8
    case invalidEscape, noncanonicalNaN, duplicateMapKey, countOverflow
}

public struct HirselCodec<Value: Sendable & Equatable>: Sendable {
    private let read: @Sendable (inout WireReader) throws -> Value
    private let write: @Sendable (Value, inout WireWriter) throws -> Void
    private let key: Bool

    public init(_ type: Value.Type, key: Bool = false) where Value: WireValue {
        self.read = { try Value.read(&$0) }
        self.write = { try $0.write(&$1) }
        self.key = key
    }

    public func decode(_ bytes: Data) throws -> Value {
        let (value, consumed) = try decodePrefix(bytes)
        guard consumed == bytes.count else { throw HirselCodecError.trailingBytes }
        return value
    }

    public func decodePrefix(_ bytes: Data) throws -> (value: Value, consumed: Int) {
        var reader = WireReader(data: bytes, key: key)
        let value = try read(&reader)
        return (value, reader.at)
    }

    public func encode(_ value: Value) throws -> Data {
        var writer = WireWriter(key: key, capacity: 64)
        try write(value, &writer)
        return writer.data
    }

    public func encodedSize(_ value: Value) throws -> Int {
        var writer = WireWriter(key: key, counting: true)
        try write(value, &writer)
        return writer.byteCount
    }
}

public protocol WireValue: Sendable, Equatable {
    static func read(_ reader: inout WireReader) throws -> Self
    func write(_ writer: inout WireWriter) throws
}

public struct WireReader {
    let data: Data
    let key: Bool
    var at = 0
    var inverted = false

    var remaining: Int { data.count - at }

    mutating func take(_ count: Int) throws -> Data.SubSequence {
        guard count <= data.count - at else { throw HirselCodecError.truncated }
        let start = data.startIndex + at
        at += count
        return data[start..<(start + count)]
    }

    mutating func word<T: FixedWidthInteger>(_ type: T.Type, ordered: Bool = false) throws -> T {
        let width = MemoryLayout<T>.size
        guard width <= data.count - at else { throw HirselCodecError.truncated }
        let offset = at
        at += width
        var raw = data.withUnsafeBytes { buf -> T in
            var value: T = 0
            withUnsafeMutableBytes(of: &value) { dst in
                dst.copyMemory(from: UnsafeRawBufferPointer(rebasing: buf[offset..<(offset + width)]))
            }
            return value
        }
        if inverted { raw = ~raw }
        var value = ordered ? T(bigEndian: raw) : T(littleEndian: raw)
        if ordered && T.isSigned { value ^= T.min }
        return value
    }

    public mutating func count() throws -> Int {
        return Int(try word(UInt32.self))
    }
}

public struct WireWriter {
    let key: Bool
    let counting: Bool
    var data: Data
    var byteCount = 0
    var inverted = false

    init(key: Bool, inverted: Bool = false, capacity: Int = 64, counting: Bool = false) {
        self.key = key
        self.counting = counting
        self.inverted = inverted
        self.data = counting || capacity <= 0 ? Data() : Data(capacity: capacity)
    }

    public mutating func word<T: FixedWidthInteger>(_ word: T, ordered: Bool = false) {
        let width = MemoryLayout<T>.size
        if counting {
            byteCount += width
            return
        }
        let adjusted = ordered && T.isSigned ? word ^ T.min : word
        let raw = inverted ? ~adjusted : adjusted
        let encoded = ordered ? raw.bigEndian : raw.littleEndian
        withUnsafeBytes(of: encoded) { buf in
            if let base = buf.baseAddress {
                data.append(base.assumingMemoryBound(to: UInt8.self), count: width)
            }
        }
    }

    mutating func appendBytes(_ bytes: Data) {
        if counting {
            byteCount += bytes.count
        } else {
            data.append(bytes)
        }
    }

    mutating func appendEscaped<S: Sequence>(_ bytes: S) where S.Element == UInt8 {
        if counting {
            var total = 2
            for byte in bytes { total += byte == 0 ? 2 : 1 }
            byteCount += total
            return
        }
        for byte in bytes {
            word(byte)
            if byte == 0 { word(UInt8(255)) }
        }
        word(UInt16(0))
    }

    mutating func count(_ count: Int) throws {
        guard let value = UInt32(exactly: count) else { throw HirselCodecError.countOverflow }
        word(value)
    }
}

extension WireValue where Self: FixedWidthInteger {
    public static func read(_ reader: inout WireReader) throws -> Self {
        return try reader.word(Self.self, ordered: reader.key)
    }

    public func write(_ writer: inout WireWriter) {
        writer.word(self, ordered: writer.key)
    }
}

extension Int8: WireValue {}
extension Int16: WireValue {}
extension Int32: WireValue {}
extension Int64: WireValue {}
extension UInt8: WireValue {}
extension UInt16: WireValue {}
extension UInt32: WireValue {}
extension UInt64: WireValue {}

public struct HirselUnit: WireValue {
    public init() {}
    public static func read(_ reader: inout WireReader) -> Self { Self() }
    public func write(_ writer: inout WireWriter) {}
}

extension Never: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        throw HirselCodecError.invalidTag
    }

    public func write(_ writer: inout WireWriter) {}
}

extension Bool: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        switch try reader.word(UInt8.self) {
        case 0: return false
        case 1: return true
        default: throw HirselCodecError.invalidTag
        }
    }

    public func write(_ writer: inout WireWriter) { writer.word(self ? UInt8(1) : UInt8(0)) }
}

extension Unicode.Scalar: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        guard let scalar = Self(try reader.word(UInt32.self)) else { throw HirselCodecError.invalidScalar }
        return scalar
    }

    public func write(_ writer: inout WireWriter) { writer.word(value) }
}

public struct HirselBF16: WireValue {
    public let bitPattern: UInt16

    public init(bitPattern: UInt16) {
        self.bitPattern = bitPattern & 0x7fff > 0x7f80 ? 0x7fc0 : bitPattern
    }

    public static func read(_ reader: inout WireReader) throws -> Self {
        let bits = try reader.word(UInt16.self)
        let value = Self(bitPattern: bits)
        guard value.bitPattern == bits else { throw HirselCodecError.noncanonicalNaN }
        return value
    }

    public func write(_ writer: inout WireWriter) { writer.word(bitPattern) }
}

public struct HirselF8E4M3: WireValue {
    public let bitPattern: UInt8

    public init(bitPattern: UInt8) {
        self.bitPattern = bitPattern & 0x7f > 0x7e ? 0x7f : bitPattern
    }

    public static func read(_ reader: inout WireReader) throws -> Self {
        let bits = try reader.word(UInt8.self)
        let value = Self(bitPattern: bits)
        guard value.bitPattern == bits else { throw HirselCodecError.noncanonicalNaN }
        return value
    }

    public func write(_ writer: inout WireWriter) { writer.word(bitPattern) }
}

public struct HirselF8E5M2: WireValue {
    public let bitPattern: UInt8

    public init(bitPattern: UInt8) {
        self.bitPattern = bitPattern & 0x7f > 0x7c ? 0x7e : bitPattern
    }

    public static func read(_ reader: inout WireReader) throws -> Self {
        let bits = try reader.word(UInt8.self)
        let value = Self(bitPattern: bits)
        guard value.bitPattern == bits else { throw HirselCodecError.noncanonicalNaN }
        return value
    }

    public func write(_ writer: inout WireWriter) { writer.word(bitPattern) }
}

extension Float16: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        let bits = try reader.word(UInt16.self)
        let value = Self(bitPattern: bits)
        guard !value.isNaN || bits == 0x7e00 else { throw HirselCodecError.noncanonicalNaN }
        return value
    }

    public func write(_ writer: inout WireWriter) { writer.word(isNaN ? 0x7e00 : bitPattern) }
}

extension Float: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        let bits = try reader.word(UInt32.self)
        let value = Self(bitPattern: bits)
        guard !value.isNaN || bits == 0x7fc00000 else { throw HirselCodecError.noncanonicalNaN }
        return value
    }

    public func write(_ writer: inout WireWriter) { writer.word(isNaN ? 0x7fc00000 : bitPattern) }
}

extension Double: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        let bits = try reader.word(UInt64.self)
        let value = Self(bitPattern: bits)
        guard !value.isNaN || bits == 0x7ff8000000000000 else { throw HirselCodecError.noncanonicalNaN }
        return value
    }

    public func write(_ writer: inout WireWriter) { writer.word(isNaN ? 0x7ff8000000000000 : bitPattern) }
}

extension Data: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        if !reader.key {
            let count = try reader.count()
            return Data(try reader.take(count))
        }
        var bytes = Data()
        while true {
            let byte = try reader.word(UInt8.self)
            if byte != 0 { bytes.append(byte); continue }
            switch try reader.word(UInt8.self) {
            case 0: return bytes
            case 255: bytes.append(0)
            default: throw HirselCodecError.invalidEscape
            }
        }
    }

    public func write(_ writer: inout WireWriter) throws {
        if !writer.key {
            try writer.count(count)
            writer.appendBytes(self)
            return
        }
        writer.appendEscaped(self)
    }
}

extension String: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        if !reader.key {
            let count = try reader.count()
            let slice = try reader.take(count)
            guard let string = Self(data: slice, encoding: .utf8) else {
                throw HirselCodecError.invalidUTF8
            }
            return string
        }
        guard let string = Self(data: try Data.read(&reader), encoding: .utf8) else {
            throw HirselCodecError.invalidUTF8
        }
        return string
    }

    public func write(_ writer: inout WireWriter) throws {
        if !writer.key {
            let utf8 = self.utf8
            try writer.count(utf8.count)
            if writer.counting {
                writer.byteCount += utf8.count
            } else {
                let wrote = utf8.withContiguousStorageIfAvailable { buf -> Bool in
                    if let base = buf.baseAddress {
                        writer.data.append(base, count: buf.count)
                    }
                    return true
                } ?? false
                if !wrote { writer.data.append(contentsOf: utf8) }
            }
            return
        }
        writer.appendEscaped(utf8)
    }
}

extension Array: WireValue where Element: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        let count = try reader.count()
        var values = Self()
        values.reserveCapacity(min(count, reader.remaining))
        for _ in 0..<count { values.append(try Element.read(&reader)) }
        return values
    }

    public func write(_ writer: inout WireWriter) throws {
        try writer.count(count)
        for value in self { try value.write(&writer) }
    }
}

extension Optional: WireValue where Wrapped: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        switch try reader.count() {
        case 0: return .none
        case 1: return .some(try Wrapped.read(&reader))
        default: throw HirselCodecError.invalidTag
        }
    }

    public func write(_ writer: inout WireWriter) throws {
        switch self {
        case .none: writer.word(UInt32(0))
        case .some(let value):
            writer.word(UInt32(1))
            try value.write(&writer)
        }
    }
}

public enum HirselNestedOption<Value: Equatable & Sendable>: Equatable, Sendable {
    case none
    case some(Value)
}

extension HirselNestedOption: WireValue where Value: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        switch try Optional<Value>.read(&reader) {
        case .none: return .none
        case .some(let value): return .some(value)
        }
    }

    public func write(_ writer: inout WireWriter) throws {
        switch self {
        case .none: try Optional<Value>.none.write(&writer)
        case .some(let value): try Optional<Value>.some(value).write(&writer)
        }
    }
}

public enum HirselResult<Value: Equatable & Sendable, Failure: Equatable & Sendable>: Equatable, Sendable {
    case ok(Value)
    case error(Failure)
}

extension HirselResult: WireValue where Value: WireValue, Failure: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        switch try reader.count() {
        case 0: return .ok(try Value.read(&reader))
        case 1: return .error(try Failure.read(&reader))
        default: throw HirselCodecError.invalidTag
        }
    }

    public func write(_ writer: inout WireWriter) throws {
        switch self {
        case .ok(let value):
            writer.word(UInt32(0))
            try value.write(&writer)
        case .error(let error):
            writer.word(UInt32(1))
            try error.write(&writer)
        }
    }
}

public struct HirselMap<Key: Equatable & Sendable, Value: Equatable & Sendable>: Equatable, Sendable {
    public struct Entry: Equatable, Sendable {
        public let key: Key
        public let value: Value
        public init(key: Key, value: Value) { self.key = key; self.value = value }
    }

    public let entries: [Entry]
    public init(_ entries: [Entry]) { self.entries = entries }
}

extension HirselMap: WireValue where Key: WireValue, Value: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        let count = try reader.count()
        let hint = min(count, reader.remaining)
        var entries: [Entry] = []
        entries.reserveCapacity(hint)
        var seen: Set<Data> = []
        seen.reserveCapacity(hint)
        for _ in 0..<count {
            let start = reader.data.startIndex + reader.at
            let key = try Key.read(&reader)
            let end = reader.data.startIndex + reader.at
            guard seen.insert(Data(reader.data[start..<end])).inserted else {
                throw HirselCodecError.duplicateMapKey
            }
            entries.append(Entry(key: key, value: try Value.read(&reader)))
        }
        return Self(entries)
    }

    public func write(_ writer: inout WireWriter) throws {
        try writer.count(entries.count)
        var seen: Set<Data> = []
        seen.reserveCapacity(entries.count)
        var scratch = WireWriter(key: writer.key, inverted: writer.inverted, capacity: 32)
        for entry in entries {
            scratch.data.removeAll(keepingCapacity: true)
            try entry.key.write(&scratch)
            guard seen.insert(scratch.data).inserted else { throw HirselCodecError.duplicateMapKey }
            writer.appendBytes(scratch.data)
            try entry.value.write(&writer)
        }
    }
}

public struct HirselDescending<Value: Equatable & Sendable>: Equatable, Sendable {
    public let value: Value
    public init(_ value: Value) { self.value = value }
}

extension HirselDescending: WireValue where Value: WireValue {
    public static func read(_ reader: inout WireReader) throws -> Self {
        reader.inverted.toggle()
        defer { reader.inverted.toggle() }
        return Self(try Value.read(&reader))
    }

    public func write(_ writer: inout WireWriter) throws {
        writer.inverted.toggle()
        defer { writer.inverted.toggle() }
        try value.write(&writer)
    }
}

// The generic calls also cover zero-byte types with non-throwing implementations.
public func readWire<T: WireValue>(_ type: T.Type, _ reader: inout WireReader) throws -> T {
    return try T.read(&reader)
}

public func writeWire<T: WireValue>(_ value: T, _ writer: inout WireWriter) throws {
    try value.write(&writer)
}
