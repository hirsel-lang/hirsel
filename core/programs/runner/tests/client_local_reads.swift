import Foundation
import HirselCore

private struct LocalReadCorpus: Decodable {
    struct Slot: Decodable {
        let name: String
        let kind: String
        let disclosed: Bool
    }

    struct Cover: Decodable {
        let tag: String
        let spans: [[String?]]?
        let tail: UInt64?
    }

    struct Covered: Decodable {
        let slot: UInt16
        let cover: Cover
    }

    struct Written: Decodable {
        let slot: UInt16
        let key: String
        let value: String?
    }

    struct Batch: Decodable {
        let tag: String
        let rows: [Written]
        let covers: [Covered]
    }

    struct Bound: Decodable {
        let tag: String
        let key: UInt64?
    }

    struct Read: Decodable {
        let slot: String
        let op: String
        let key: UInt64?
        let n: UInt64?
        let lo: Bound?
        let hi: Bound?
        let answer: LocalAnswer
    }

    struct Step: Decodable {
        let group: Batch
        let reads: [Read]
    }

    struct Refusal: Decodable {
        let error: String
        let group: Batch
    }

    let slots: [Slot]
    let steps: [Step]
    let refused: [Refusal]
}

private struct LocalAnswer: Decodable, Equatable, CustomStringConvertible {
    enum Value: Decodable, Equatable {
        case one(UInt64)
        case many([UInt64])

        init(from decoder: Decoder) throws {
            let container = try decoder.singleValueContainer()
            if let one = try? container.decode(UInt64.self) {
                self = .one(one)
            } else {
                self = .many(try container.decode([UInt64].self))
            }
        }
    }

    let tag: String
    let value: Value?

    var description: String { "\(tag) \(value.map { "\($0)" } ?? "nil")" }
}

private enum LocalSlots {
    static let cards = QuerySlot<UInt64, UInt64, KeyedSlot>(index: 0, name: "cards")
    static let comments = QuerySlot<UInt64, UInt64, OpaqueSlot>(index: 1, name: "comments")
    static let feed = QuerySlot<UInt64, UInt64, LogSlot>(index: 2, name: "feed")
    static let title = QuerySlot<HirselUnit, UInt64, CellSlot>(index: 3, name: "title")
    static let notes = QuerySlot<UInt64, UInt64, LogSlot>(index: 4, name: "notes")
}

private func localDescriptor(_ slot: LocalReadCorpus.Slot) throws -> SlotDescriptor {
    let kind: SlotKind
    switch slot.kind {
    case "table": kind = .table
    case "log": kind = .log
    case "cell": kind = .cell
    default: throw LawFailure("unknown corpus slot kind \(slot.kind)")
    }
    return SlotDescriptor(name: slot.name, kind: kind, disclosure: slot.disclosed ? .disclosed : .opaque)
}

private func localGroup(_ batch: LocalReadCorpus.Batch) throws -> Group {
    let rows = batch.rows.map { Row(slot: $0.slot, key: Data(hex: $0.key), value: $0.value.map { Data(hex: $0) }) }
    let covers = try batch.covers.map { covered -> SlotCover in
        let cover: Coverage
        switch covered.cover.tag {
        case "Opaque":
            cover = .opaque
        case "Covered":
            let spans = try (covered.cover.spans ?? []).map { span -> KeySpan in
                guard span.count == 2 else { throw LawFailure("a corpus span is not a pair") }
                return KeySpan(lo: span[0].map { Data(hex: $0) }, hi: span[1].map { Data(hex: $0) })
            }
            cover = .covered(spans, covered.cover.tail)
        default:
            throw LawFailure("unknown corpus cover \(covered.cover.tag)")
        }
        return SlotCover(slot: covered.slot, cover: cover)
    }
    switch batch.tag {
    case "Complete": return .complete(1, Data(), rows, covers)
    case "Delta": return .delta(1, nil, rows, [], covers)
    default: throw LawFailure("unknown corpus group \(batch.tag)")
    }
}

private func localBound(_ bound: LocalReadCorpus.Bound?) throws -> ScopeBound<UInt64> {
    guard let bound else { throw LawFailure("a corpus range lacks a bound") }
    switch (bound.tag, bound.key) {
    case let ("Included", key?): return .included(key)
    case let ("Excluded", key?): return .excluded(key)
    case ("Unbounded", nil): return .unbounded
    default: throw LawFailure("malformed corpus bound \(bound.tag)")
    }
}

private func localAnswer(_ index: UInt16, _ read: ScopedRead<UInt64?>) throws -> LocalAnswer {
    switch read {
    case let .known(value): return LocalAnswer(tag: "Known", value: value.map { .one($0) })
    case let .needsData(demand): return try localDemand(index, demand)
    }
}

private func localAnswer(_ index: UInt16, _ read: ScopedRead<[UInt64]>) throws -> LocalAnswer {
    switch read {
    case let .known(values): return LocalAnswer(tag: "Known", value: .many(values))
    case let .needsData(demand): return try localDemand(index, demand)
    }
}

private func localDemand(_ index: UInt16, _ demand: ScopeDemand) throws -> LocalAnswer {
    try require(demand == ScopeDemand(slot: index), "a read on slot \(index) demanded slot \(demand.slot)")
    return LocalAnswer(tag: "NeedsData", value: nil)
}

private func localRead(_ scope: ImageScope<Void>, _ read: LocalReadCorpus.Read) throws -> LocalAnswer {
    func key() throws -> UInt64 {
        guard let key = read.key else { throw LawFailure("a corpus \(read.op) lacks its key") }
        return key
    }
    func count() throws -> UInt64 {
        guard let n = read.n else { throw LawFailure("a corpus tail lacks its count") }
        return n
    }
    switch (read.op, read.slot) {
    case ("rows", "cards"): return try localAnswer(0, scope.rows(LocalSlots.cards))
    case ("rows", "comments"): return try localAnswer(1, scope.rows(LocalSlots.comments))
    case ("rows", "notes"): return try localAnswer(4, scope.rows(LocalSlots.notes))
    case ("point", "cards"): return try localAnswer(0, scope.point(LocalSlots.cards, key()))
    case ("point", "feed"): return try localAnswer(2, scope.point(LocalSlots.feed, key()))
    case ("range", "cards"):
        return try localAnswer(0, scope.range(LocalSlots.cards, localBound(read.lo), localBound(read.hi)))
    case ("range", "notes"):
        return try localAnswer(4, scope.range(LocalSlots.notes, localBound(read.lo), localBound(read.hi)))
    case ("tail", "feed"): return try localAnswer(2, scope.tail(LocalSlots.feed, count()))
    case ("tail", "notes"): return try localAnswer(4, scope.tail(LocalSlots.notes, count()))
    case ("cell", "title"): return try localAnswer(3, scope.cell(LocalSlots.title))
    default: throw LawFailure("no typed read \(read.op) on \(read.slot)")
    }
}

func localReadLaws(_ path: URL) throws {
    let corpus = try JSONDecoder().decode(LocalReadCorpus.self, from: Data(contentsOf: path))
    let slots = try corpus.slots.map(localDescriptor)
    var image: QueryImage?
    var reads = 0
    for (index, step) in corpus.steps.enumerated() {
        let version = UInt64(index + 1)
        let next = try QueryImage.apply(image, version: version, localGroup(step.group))
        let scope = try next.scope(slots, arguments: ())
        for read in step.reads {
            let answer = try localRead(scope, read)
            try require(answer == read.answer,
                        "version \(version): \(read.op) on \(read.slot) answered \(answer), expected \(read.answer)")
            reads += 1
        }
        image = next
    }
    for refusal in corpus.refused {
        let refused = try QueryImage.apply(nil, version: 1, localGroup(refusal.group))
        let outcome: String
        do {
            _ = try refused.scope(slots, arguments: ())
            outcome = "accepted"
        } catch ImageError.coverOnOpaqueSlot {
            outcome = "CoverOnOpaqueSlot"
        } catch ImageError.tailOnNonLog {
            outcome = "TailOnNonLog"
        } catch ImageError.unknownSlot {
            outcome = "UnknownSlot"
        }
        try require(outcome == refusal.error, "a scope expected to refuse with \(refusal.error) gave \(outcome)")
    }
    print("PASS local_read_corpus: \(reads) reads over \(corpus.steps.count) images, \(corpus.refused.count) refusals")
}
