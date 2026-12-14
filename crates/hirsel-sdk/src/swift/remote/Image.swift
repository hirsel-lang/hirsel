import Foundation

/// A half-open span of codec keys; `nil` is the infinity on its side.
public struct CodecSpan: Sendable, Equatable {
    public let lo: Data?
    public let hi: Data?

    public init(lo: Data?, hi: Data?) {
        self.lo = lo
        self.hi = hi
    }
}

/// What a slot's rows certify. `.covered` with no span and no tail certifies no key, which is not
/// the same claim as `.opaque`.
public enum SlotBoundary: Sendable, Equatable {
    case opaque
    case covered(spans: [CodecSpan], tail: UInt64)
}

public enum ImageError: Error, Sendable, Equatable {
    case rowKey
    case rowValue
    case duplicateRow(UInt16)
    case duplicateCover(UInt16)
    case deltaBeforeComplete
    case unknownSlot(UInt16)
    case coverOnOpaqueSlot(UInt16)
    case tailOnNonLog(UInt16)
}

private let tablePrefix = 4

private func precedes(_ a: Data, _ b: Data) -> Bool { a.lexicographicallyPrecedes(b) }

private func below(_ a: Data, _ b: Data?) -> Bool { b.map { precedes(a, $0) } ?? true }

private func reaches(_ a: Data?, _ b: Data?) -> Bool {
    guard let a else { return true }
    guard let b else { return false }
    return !precedes(a, b)
}

private func after(_ key: Data) -> Data { key + Data([0]) }

private func normalize(_ spans: [CodecSpan]) -> [CodecSpan] {
    let open = spans.map { CodecSpan(lo: $0.lo?.isEmpty == true ? nil : $0.lo, hi: $0.hi) }
        .filter { below($0.lo ?? Data(), $0.hi) }
        .sorted { precedes($0.lo ?? Data(), $1.lo ?? Data()) }
    var merged: [CodecSpan] = []
    for span in open {
        if let last = merged.last, reaches(last.hi, span.lo ?? Data()) {
            if !reaches(last.hi, span.hi) { merged[merged.count - 1] = CodecSpan(lo: last.lo, hi: span.hi) }
        } else {
            merged.append(span)
        }
    }
    return merged
}

/// A wire boundary in the codec's key space: each span clipped to the slot's collection, with the
/// collection's id removed. A bounded end inside the collection begins with its id: a low end of
/// at least the id's length, or a high end longer than it (a high end of exactly the id's length
/// is where a collection starts, such as the next id closing a whole-table span). A bound below
/// the collection leaves the span open on that side and one above it leaves it unbounded; a span
/// that ends at or before the collection's first key, or starts after its last, certifies none.
public func codecBoundary(_ cover: Coverage) -> SlotBoundary {
    guard case let .covered(spans, tail) = cover else { return .opaque }
    let p = tablePrefix
    let id = (spans.lazy.compactMap { $0.lo }.first(where: { $0.count >= p })
        ?? spans.lazy.compactMap { $0.hi }.first(where: { $0.count > p })).map { Data($0.prefix(p)) }
    func side(_ bound: Data, _ id: Data) -> Int {
        let head = Data(bound.prefix(p))
        return head == id ? 0 : precedes(head, id) ? -1 : 1
    }
    var clipped: [CodecSpan] = []
    for span in spans {
        let low: Int
        switch (span.lo, id) {
        case (nil, _): low = -1
        case (_?, nil): low = 1
        case let (lo?, id?): low = side(lo, id)
        }
        let high: Int
        switch (span.hi, id) {
        case (nil, _): high = 1
        case (_?, nil): high = -1
        case let (hi?, id?) where hi.count == p: high = side(hi, id) > 0 ? 1 : -1
        case let (hi?, id?): high = side(hi, id)
        }
        if low > 0 || high < 0 { continue }
        clipped.append(CodecSpan(lo: low == 0 ? span.lo.map { Data($0.dropFirst(p)) } : nil,
                                 hi: high == 0 ? span.hi.map { Data($0.dropFirst(p)) } : nil))
    }
    return .covered(spans: normalize(clipped), tail: tail ?? 0)
}

private struct SlotImage: Sendable, Equatable {
    var rows: [Data: Data] = [:]
    var keys: [Data] = []
    var boundary: SlotBoundary = .opaque

    func covered(_ lo: Data, _ hi: Data?) -> Bool {
        if !below(lo, hi) { return true }
        guard case let .covered(spans, _) = boundary else { return false }
        return spans.contains { !precedes(lo, $0.lo ?? Data()) && reaches($0.hi, hi) }
    }

    func values(_ keys: ArraySlice<Data>) -> [Data] { keys.map { rows[$0]! } }

    func firstIndex(atOrAbove cut: Data) -> Int {
        var lo = 0, hi = keys.count
        while lo < hi {
            let mid = (lo + hi) / 2
            if precedes(keys[mid], cut) { lo = mid + 1 } else { hi = mid }
        }
        return lo
    }
}

private func codecKey(_ key: Data) throws -> Data {
    guard let decoded = try? RowKeyTableIDCodec.decodePrefix(key) else { throw ImageError.rowKey }
    return Data(key.dropFirst(decoded.1))
}

/// One subscription's committed image at one version. Each Complete or Delta makes a new value.
public struct QueryImage: Sendable, Equatable {
    public let version: UInt64
    public let value: Data
    private var slots: [UInt16: SlotImage]

    public static func complete(version: UInt64, value: Data, rows: [Row], covers: [SlotCover]) throws -> QueryImage {
        var image = QueryImage(version: version, value: value, slots: [:])
        for row in rows {
            guard let bytes = row.value else { throw ImageError.rowValue }
            let key = try codecKey(row.key)
            guard image.slots[row.slot, default: SlotImage()].rows.updateValue(bytes, forKey: key) == nil else {
                throw ImageError.duplicateRow(row.slot)
            }
        }
        try image.replace(covers)
        image.sortKeys()
        return image
    }

    /// The image after a Delta: its rows replace or delete, and each cover it lists replaces that
    /// slot's boundary.
    public func delta(version: UInt64, value: Data?, rows: [Row], covers: [SlotCover]) throws -> QueryImage {
        var image = QueryImage(version: version, value: value ?? self.value, slots: slots)
        for row in rows {
            image.slots[row.slot, default: SlotImage()].rows[try codecKey(row.key)] = row.value
        }
        try image.replace(covers)
        image.sortKeys()
        return image
    }

    /// Applies one group of a Batch at `version` to the image the client holds for its sub.
    public static func apply(_ previous: QueryImage?, version: UInt64, _ group: Group) throws -> QueryImage {
        switch group {
        case let .complete(_, value, rows, covers):
            return try complete(version: version, value: value, rows: rows, covers: covers)
        case let .delta(_, value, rows, _, covers):
            guard let previous else { throw ImageError.deltaBeforeComplete }
            return try previous.delta(version: version, value: value, rows: rows, covers: covers)
        }
    }

    private mutating func replace(_ covers: [SlotCover]) throws {
        var seen = Set<UInt16>()
        for cover in covers {
            guard seen.insert(cover.slot).inserted else { throw ImageError.duplicateCover(cover.slot) }
            slots[cover.slot, default: SlotImage()].boundary = codecBoundary(cover.cover)
        }
    }

    private mutating func sortKeys() {
        for index in slots.keys {
            slots[index]!.keys = slots[index]!.rows.keys.sorted(by: precedes)
        }
    }

    public func boundary(_ slot: UInt16) -> SlotBoundary { slots[slot]?.boundary ?? .opaque }

    /// Each slot's rows by codec key, the collection id removed.
    public var rows: [UInt16: [Data: Data]] { slots.mapValues(\.rows).filter { !$0.value.isEmpty } }

    fileprivate func slot(_ index: UInt16) -> SlotImage { slots[index] ?? SlotImage() }

    /// Reads of this image under the query's declared slots. A slot the query does not declare, a
    /// cover on an opaque slot and a tail on a slot that is not a log are refused.
    public func scope<Arguments>(_ declared: [SlotDescriptor], arguments: Arguments) throws -> ImageScope<Arguments> {
        for (index, slot) in slots {
            guard declared.indices.contains(Int(index)) else { throw ImageError.unknownSlot(index) }
            guard case let .covered(_, tail) = slot.boundary else { continue }
            if declared[Int(index)].disclosure == .opaque { throw ImageError.coverOnOpaqueSlot(index) }
            if tail != 0 && declared[Int(index)].kind != .log { throw ImageError.tailOnNonLog(index) }
        }
        return ImageScope(image: self, arguments: arguments)
    }
}

/// The scoped reads of one image. A row present is known; a missing row is a known absence only
/// inside a covered span, and a log's last rows are known when its tail or an upper span holds them.
public struct ImageScope<Arguments>: QueryScope {
    public let image: QueryImage
    public let arguments: Arguments

    private func decode<Row: WireValue>(_ bytes: Data) throws -> Row { try HirselCodec(Row.self).decode(bytes) }
    private func encode<Key: WireValue>(_ key: Key) throws -> Data { try HirselCodec(Key.self, key: true).encode(key) }

    private func low<Key: WireValue>(_ bound: ScopeBound<Key>) throws -> Data {
        switch bound {
        case .unbounded: return Data()
        case let .included(key): return try encode(key)
        case let .excluded(key): return after(try encode(key))
        }
    }

    private func high<Key: WireValue>(_ bound: ScopeBound<Key>) throws -> Data? {
        switch bound {
        case .unbounded: return nil
        case let .included(key): return after(try encode(key))
        case let .excluded(key): return try encode(key)
        }
    }

    public func rows<Key, Row, Access>(_ slot: QuerySlot<Key, Row, Access>) throws -> ScopedRead<[Row]> {
        let held = self.image.slot(slot.index)
        return .known(try held.values(held.keys[...]).map { try decode($0) })
    }

    public func point<Key, Row, Access: OrderedSlotAccess>(_ slot: QuerySlot<Key, Row, Access>, _ key: Key) throws -> ScopedRead<Row?> {
        let held = self.image.slot(slot.index)
        let bytes = try encode(key)
        if let row = held.rows[bytes] {
            let value: Row = try decode(row)
            return .known(value)
        }
        if held.covered(bytes, after(bytes)) { return .known(nil) }
        return .needsData(ScopeDemand(slot: slot.index))
    }

    public func range<Key, Row, Access: OrderedSlotAccess>(
        _ slot: QuerySlot<Key, Row, Access>, _ lo: ScopeBound<Key>, _ hi: ScopeBound<Key>
    ) throws -> ScopedRead<[Row]> {
        let held = self.image.slot(slot.index)
        var at = try low(lo)
        let end = try high(hi)
        var out: [Row] = []
        if !below(at, end) { return .known(out) }
        for key in held.keys[held.firstIndex(atOrAbove: at)...] {
            if !below(key, end) { break }
            if !held.covered(at, key) { return .needsData(ScopeDemand(slot: slot.index)) }
            out.append(try decode(held.rows[key]!))
            at = after(key)
        }
        if !held.covered(at, end) { return .needsData(ScopeDemand(slot: slot.index)) }
        return .known(out)
    }

    public func tail<Key, Row, Access: SuffixSlotAccess>(_ slot: QuerySlot<Key, Row, Access>, _ n: UInt64) throws -> ScopedRead<[Row]> {
        let held = self.image.slot(slot.index)
        let count = n > UInt64(Int.max) ? Int.max : Int(n)
        func take() throws -> ScopedRead<[Row]> {
            .known(try held.values(held.keys.suffix(count)).map { try decode($0) })
        }
        guard case let .covered(spans, tail) = held.boundary else {
            return n == 0 ? try take() : .needsData(ScopeDemand(slot: slot.index))
        }
        if n == 0 || tail >= n { return try take() }
        if let top = spans.first(where: { $0.hi == nil }),
           top.lo.map({ held.keys.count - held.firstIndex(atOrAbove: $0) >= count }) ?? true {
            return try take()
        }
        return .needsData(ScopeDemand(slot: slot.index))
    }

    public func cell<Key, Row, Access: UnitSlotAccess>(_ slot: QuerySlot<Key, Row, Access>) throws -> ScopedRead<Row?> {
        let held = self.image.slot(slot.index)
        if let first = held.keys.first {
            let value: Row = try decode(held.rows[first]!)
            return .known(value)
        }
        if case let .covered(spans, _) = held.boundary, !spans.isEmpty { return .known(nil) }
        return .needsData(ScopeDemand(slot: slot.index))
    }
}
