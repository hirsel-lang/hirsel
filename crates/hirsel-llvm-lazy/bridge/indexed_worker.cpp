#include "builder.h"
#include "program.h"
#include <llvm/ADT/ArrayRef.h>
#include <llvm/Support/SHA256.h>
#include <array>
#include <cstdio>
#include <cstring>
#include <vector>

namespace {
using Bytes = llvm::ArrayRef<uint8_t>;
using Digest = std::array<uint8_t, 32>;
constexpr size_t MaxRows = 65536, MaxObject = 1 << 24;

enum Opcode : uint64_t {
    IntegerType = 1, StructType, Integer, Zero, Function, BeginBody, Parameter,
    Block, BeginBlock, Binary, Compare, Cast, Call, Extract, Insert, Branch,
    Conditional, ReturnValue, Unreachable, EndBody, ContextNew, UnitNew
};

struct Row {
    uint64_t op, a, b, c, d;
};

struct Reader {
    Bytes rest;
    bool read(void *dest, size_t n) {
        if (n > rest.size()) return false;
        memcpy(dest, rest.data(), n);
        rest = rest.drop_front(n);
        return true;
    }
    template<typename T> bool get(T &v) { return read(&v, sizeof v); }
    bool text(const char *s) {
        uint64_t n;
        if (!get(n) || n != strlen(s) || n > rest.size() || memcmp(rest.data(), s, n)) return false;
        rest = rest.drop_front(n);
        return true;
    }
};

bool matches(const Digest &actual, const char *expected) {
    constexpr char hex[] = "0123456789abcdef";
    if (strlen(expected) != 64) return false;
    for (auto v : actual)
        if (*expected++ != hex[v >> 4] || *expected++ != hex[v & 15]) return false;
    return true;
}

struct Group {
    uint64_t limit, frame;
    uint8_t profile;
    const char *target = "x86_64-unknown-linux-gnu", *cpu = "x86-64", *features = "+reserve-r15";
    std::vector<Row> rows;

    bool decode(Bytes bytes, const char *expected) {
        static_assert(sizeof(Row) == 40);
        uint32_t builder, program;
        uint64_t count, maxRows;
        Reader r{bytes};
        // The private launcher supplies the request commitment separately.
        if (bytes.size() < 104 || memcmp(bytes.data(), "HLLVM001", 8)) return false;
        r.rest = bytes.drop_front(24);
        if (!r.get(maxRows) || maxRows > MaxRows || !r.get(limit) || !limit || limit > MaxObject) return false;
        r.rest = bytes.drop_front(104);
        if (!r.get(builder) || builder != 2 || !r.get(program) || program != 16 ||
            !r.get(profile) || profile != HIRSEL_CODEGEN_DEV || !r.get(frame) || frame != 1048576 ||
            !r.text(target) || !r.text(cpu) || !r.text(features) ||
            !matches(llvm::SHA256::hash(bytes.drop_back(r.rest.size())), expected) ||
            !r.get(count) || count < 3 || count > maxRows || r.rest.size() != count * sizeof(Row)) return false;
        rows.resize(count);
        return r.read(rows.data(), count * sizeof(Row));
    }
};

bool name(uint64_t bits, uint64_t n) {
    if (!n || n > 8) return false;
    for (size_t i = 0; i < n; ++i, bits >>= 8) {
        uint8_t c = bits;
        if (!(c >= 'a' && c <= 'z') && !(i && c >= '0' && c <= '9')) return false;
    }
    return !bits;
}

enum Kind { None, WordType, PairType, Word, Pair, Bit, Decl, Label };
struct Slot {
    Kind kind = None;
    size_t owner = 0;
    bool placed = false;
};

// Validate all operand kinds and scopes before the first NoFolder operation.
// LLVM's verifier then checks dominance on the finished module.
bool validate(const std::vector<Row> &rows) {
    std::vector<Slot> slots(rows.size());
    std::vector<uint64_t> symbols;
    size_t fn = 0, pending = 0, unplaced = 0;
    bool open = false;
    for (size_t i = 0; i < rows.size(); ++i) {
        auto [op, a, b, c, d] = rows[i];
        auto is = [&](uint64_t id, Kind k) {
            return id < i && slots[id].kind == k && (!slots[id].owner || slots[id].owner == fn);
        };
        auto &out = slots[i];
        if ((i == 0) != (op == ContextNew) || (i == 1) != (op == UnitNew) ||
            (pending && op != BeginBody)) return false;
        switch (op) {
        case ContextNew:
            if (a || b || c || d) return false;
            break;
        case UnitNew:
            if (a || !name(b, c) || d) return false;
            break;
        case IntegerType:
            if (fn || a != 64 || b || c || d) return false;
            out.kind = WordType;
            break;
        case StructType:
            if (fn || !is(a, WordType) || !is(b, WordType) || c || d) return false;
            out.kind = PairType;
            break;
        case Integer:
            if (!is(a, WordType) || c || d) return false;
            out = {Word, fn};
            break;
        case Zero:
            if ((!is(a, WordType) && !is(a, PairType)) || b || c || d) return false;
            out = {is(a, WordType) ? Word : Pair, fn};
            break;
        case Function:
            if (fn || !is(a, PairType) || !is(b, WordType) || !name(c, d) || symbols.size() == 64) return false;
            for (auto symbol : symbols) if (symbol == c) return false;
            symbols.push_back(c);
            pending = i;
            out.kind = Decl;
            break;
        case BeginBody:
            if (!pending || a != pending || b || c || d) return false;
            fn = pending;
            pending = 0;
            open = true;
            break;
        case Parameter:
            if (!fn || a != fn || b || c || d) return false;
            out = {Word, fn};
            break;
        case Block:
            if (!fn || a || b || c || d) return false;
            out = {Label, fn};
            ++unplaced;
            break;
        case BeginBlock:
            if (open || !is(a, Label) || slots[a].placed || b || c || d) return false;
            slots[a].placed = true;
            --unplaced;
            open = true;
            break;
        case EndBody:
            if (!fn || open || unplaced || a || b || c || d) return false;
            fn = 0;
            break;
        default:
            if (!open) return false;
            out.owner = fn;
            switch (op) {
            case Binary:
            case Compare:
                if ((op == Binary ? a > 1 : a < 32 || a > 37) || !is(b, Word) || !is(c, Word) || d) return false;
                out.kind = op == Binary ? Word : Bit;
                break;
            case Cast:
                if (a != 1 || !is(b, Bit) || !is(c, WordType) || d) return false;
                out.kind = Word;
                break;
            case Call:
                if (!is(a, PairType) || !is(b, WordType) || !is(c, Decl) || c >= fn || !is(d, Word)) return false;
                out.kind = Pair;
                break;
            case Extract:
                if (!is(a, Pair) || b > 1 || c || d) return false;
                out.kind = Word;
                break;
            case Insert:
                if (!is(a, Pair) || !is(b, Word) || c > 1 || d) return false;
                out.kind = Pair;
                break;
            case Branch:
                if (!is(a, Label) || b || c || d) return false;
                open = false;
                break;
            case Conditional:
                if (!is(a, Bit) || !is(b, Label) || !is(c, Label) || d) return false;
                open = false;
                break;
            case ReturnValue:
                if (!is(a, Pair) || b || c || d) return false;
                open = false;
                break;
            case Unreachable:
                if (a || b || c || d) return false;
                open = false;
                break;
            default: return false;
            }
        }
    }
    return !symbols.empty() && !pending && !fn;
}

LLVMModuleRef construct(const HirselLlvmBuilderApi &api, LLVMContextRef ctx, const std::vector<Row> &rows) {
    auto unit = api.unit_new(ctx, reinterpret_cast<const char *>(&rows[1].b), rows[1].c);
    std::vector<LLVMTypeRef> t(rows.size());
    std::vector<LLVMValueRef> v(rows.size());
    std::vector<LLVMBasicBlockRef> block(rows.size());
    for (size_t i = 2; i < rows.size(); ++i) {
        const auto &[op, a, b, c, d] = rows[i];
        switch (op) {
        case IntegerType: t[i] = api.integer_type(unit, a); break;
        case StructType: {
            LLVMTypeRef fields[] = {t[a], t[b]};
            t[i] = api.struct_type(unit, fields, 2, 0);
            break;
        }
        case Integer: v[i] = api.integer(t[a], b, 0); break;
        case Zero: v[i] = api.zero(t[a]); break;
        case Function:
            v[i] = api.function(unit, reinterpret_cast<const char *>(&c), d, t[a], &t[b], 1, 0);
            break;
        case BeginBody: api.begin_body(unit, v[a]); break;
        case Parameter: v[i] = api.parameter(v[a], b); break;
        case Block: block[i] = api.block(unit, "", 0); break;
        case BeginBlock: api.begin_block(unit, block[a]); break;
        case Binary: v[i] = api.binary(unit, a, v[b], v[c]); break;
        case Compare: v[i] = api.compare(unit, a, v[b], v[c]); break;
        case Cast: v[i] = api.cast(unit, a, v[b], t[c]); break;
        case Call: v[i] = api.call(unit, t[a], &t[b], 1, v[c], &v[d], 1, 0); break;
        case Extract: v[i] = api.extract(unit, v[a], b); break;
        case Insert: v[i] = api.insert(unit, v[a], v[b], c); break;
        case Branch: api.branch(unit, block[a]); break;
        case Conditional: api.conditional(unit, v[a], block[b], block[c]); break;
        case ReturnValue: api.return_value(unit, v[a]); break;
        case Unreachable: api.unreachable(unit); break;
        case EndBody: api.end_body(unit); break;
        default: api.unit_drop(unit); return nullptr;
        }
    }
    HirselBuilderOutput status{};
    auto module = api.unit_take(unit, &status);
    hirsel_llvm_output_free_v1(status.data);
    return module;
}

bool deliver(const Digest &key, HirselLlvmOutput out, uint64_t limit) {
    if (out.failed || !out.len || out.len > limit) return false;
    auto digest = llvm::SHA256::hash({out.data, out.len});
    uint64_t n = out.len;
    return fwrite(key.data(), 1, key.size(), stdout) == key.size() &&
           fwrite(&n, sizeof(n), 1, stdout) == 1 &&
           fwrite(digest.data(), 1, digest.size(), stdout) == digest.size() &&
           fwrite(out.data, 1, n, stdout) == n && fflush(stdout) == 0;
}
} // namespace

int main(int argc, char **argv) {
#if defined(__linux__) && defined(__x86_64__)
    if (argc != 3) return 64;
    std::vector<uint8_t> bytes(MaxRows * sizeof(Row) + 256);
    size_t n = fread(bytes.data(), 1, bytes.size(), stdin);
    if (!feof(stdin) || ferror(stdin)) return 65;
    bytes.resize(n);
    auto key = llvm::SHA256::hash(bytes);
    Group group;
    if (!matches(key, argv[2]) || !group.decode(bytes, argv[1]) || !validate(group.rows)) return 65;

    const auto &api = *hirsel_llvm_builder_v2();
    auto ctx = api.context_new(group.rows[0].a);
    auto module = construct(api, ctx, group.rows);
    HirselLlvmOutput out{};
    if (module) {
        HirselLlvmUnit unit{nullptr, 0, module};
        hirsel_llvm_program_v16(&unit, 1, nullptr, 0, group.profile, 1, group.frame,
                               group.target, group.cpu, group.features, 0, nullptr, nullptr, nullptr,
                               nullptr, nullptr, nullptr, nullptr, nullptr, nullptr, 0, 0, nullptr,
                               nullptr, nullptr, &out);
    }
    api.context_drop(ctx);
    bool ok = deliver(key, out, group.limit);
    hirsel_llvm_output_free_v1(out.data);
    return ok ? 0 : 74;
#else
    return 64;
#endif
}
