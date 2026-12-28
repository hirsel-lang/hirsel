#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#include <fcntl.h>
#include <unistd.h>
#if defined(__x86_64__)
#include <immintrin.h>
#endif

#include "blockingconcurrentqueue.h"
#include "concurrentqueue.h"

namespace {

constexpr uint64_t SEED = 0x6d2b79f5ULL;
constexpr size_t POOL_SIZE = 4096;
constexpr uint64_t POOL_MASK = 4095ULL;
constexpr uint64_t WARM_BIT = 0x8000000000000000ULL;
constexpr uint64_t SEQ_MASK = 0x0000ffffffffffffULL;

inline uint64_t mix64(uint64_t x) noexcept {
    uint64_t a = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ULL;
    uint64_t b = (a ^ (a >> 27)) * 0x94d049bb133111ebULL;
    return b ^ (b >> 31);
}

inline uint64_t next_u64(uint64_t& state) noexcept {
    state += 0x9e3779b97f4a7c15ULL;
    return mix64(state);
}

inline uint64_t fold64(uint64_t h, uint64_t x) noexcept {
    return mix64(h * 0x9e3779b97f4a7c15ULL + x);
}

inline uint64_t producer_seed(uint64_t p, uint64_t cap, uint64_t payload) noexcept {
    uint64_t s = SEED ^ ((p + 1) * 0x9e3779b97f4a7c15ULL) ^ (cap * 0x517cc1b727220a95ULL) ^ payload;
    return mix64(s);
}

inline uint64_t make_tag(uint64_t producer, uint64_t seq) noexcept {
    return (producer << 48) | seq;
}

inline uint64_t item_digest(
    uint64_t producer,
    uint64_t seq,
    uint64_t enqueue_ord,
    uint64_t event_id,
    uint64_t payload_hash) noexcept {
    uint64_t h = fold64(SEED, make_tag(producer, seq));
    h = fold64(h, enqueue_ord);
    h = fold64(h, event_id);
    return fold64(h, payload_hash);
}

inline uint64_t oracle_step(
    uint64_t h,
    uint64_t producer,
    uint64_t seq,
    uint64_t enqueue_ord,
    uint64_t dequeue_ord,
    uint64_t event_id,
    uint64_t payload_hash) noexcept {
    uint64_t x = fold64(h, make_tag(producer, seq));
    x = fold64(x, enqueue_ord);
    x = fold64(x, dequeue_ord);
    x = fold64(x, event_id);
    return fold64(x, payload_hash);
}

inline uint64_t chosen_batch(uint64_t cap, uint64_t consumers) noexcept {
    uint64_t per = cap / consumers;
    return per >= 32ULL ? 32ULL : per;
}

inline void cpu_relax() noexcept {
#if defined(__x86_64__)
    _mm_pause();
#endif
}

template <size_t Bytes>
struct Event;

template <>
struct Event<0> {
    uint64_t tag;
    uint64_t event_id;
};

template <>
struct Event<8> {
    uint64_t tag;
    uint64_t event_id;
    uint64_t body;
};

template <>
struct Event<64> {
    uint64_t tag;
    uint64_t event_id;
    std::array<uint64_t, 8> body;
};

template <>
struct Event<256> {
    uint64_t tag;
    uint64_t event_id;
    std::array<uint64_t, 32> body;
};

template <size_t Bytes>
struct PayloadOps;

template <>
struct PayloadOps<0> {
    using Body = int;
    static Body make(uint64_t) noexcept { return 0; }
    static uint64_t hash_body(const Body&) noexcept { return 0; }
    static Event<0> pack(uint64_t tag, uint64_t eid, const Body&) noexcept { return {tag, eid}; }
    static uint64_t hash_event(const Event<0>&) noexcept { return 0; }
};

template <>
struct PayloadOps<8> {
    using Body = uint64_t;
    static Body make(uint64_t seed) noexcept { return mix64(seed ^ 1ULL); }
    static uint64_t hash_body(const Body& v) noexcept { return v; }
    static Event<8> pack(uint64_t tag, uint64_t eid, const Body& b) noexcept {
        return {tag, eid, b};
    }
    static uint64_t hash_event(const Event<8>& ev) noexcept { return ev.body; }
};

template <>
struct PayloadOps<64> {
    using Body = std::array<uint64_t, 8>;
    static Body make(uint64_t seed) noexcept {
        Body out{};
        for (uint64_t i = 0; i < 8; ++i) out[i] = mix64(seed ^ (i + 1));
        return out;
    }
    static uint64_t hash_body(const Body& v) noexcept {
        uint64_t h = 0;
        for (uint64_t i = 0; i < 8; ++i) h = fold64(h, v[i]);
        return h;
    }
    static Event<64> pack(uint64_t tag, uint64_t eid, const Body& b) noexcept {
        return {tag, eid, b};
    }
    static uint64_t hash_event(const Event<64>& ev) noexcept { return hash_body(ev.body); }
};

template <>
struct PayloadOps<256> {
    using Body = std::array<uint64_t, 32>;
    static Body make(uint64_t seed) noexcept {
        Body out{};
        for (uint64_t i = 0; i < 32; ++i) out[i] = mix64(seed ^ (i + 1));
        return out;
    }
    static uint64_t hash_body(const Body& v) noexcept {
        uint64_t h = 0;
        for (uint64_t i = 0; i < 32; ++i) h = fold64(h, v[i]);
        return h;
    }
    static Event<256> pack(uint64_t tag, uint64_t eid, const Body& b) noexcept {
        return {tag, eid, b};
    }
    static uint64_t hash_event(const Event<256>& ev) noexcept { return hash_body(ev.body); }
};

template <size_t Bytes>
std::vector<typename PayloadOps<Bytes>::Body> build_pool() {
    uint64_t state = mix64(SEED ^ ((uint64_t(Bytes) + 1ULL) * 0x94d049bb133111ebULL));
    std::vector<typename PayloadOps<Bytes>::Body> pool;
    pool.reserve(POOL_SIZE);
    for (size_t i = 0; i < POOL_SIZE; ++i) {
        pool.push_back(PayloadOps<Bytes>::make(next_u64(state)));
    }
    return pool;
}

template <size_t Bytes>
std::vector<uint64_t> build_pool_hashes() {
    auto pool = build_pool<Bytes>();
    std::vector<uint64_t> hashes;
    hashes.reserve(POOL_SIZE);
    for (const auto& item : pool) {
        hashes.push_back(PayloadOps<Bytes>::hash_body(item));
    }
    return hashes;
}

struct Rec {
    uint64_t producer;
    uint64_t seq;
    uint64_t event_id;
    uint64_t payload_hash;
};

struct Shape {
    uint64_t producers;
    uint64_t consumers;
    uint64_t capacity;
    uint64_t payload;
    uint64_t events;
    uint64_t batch;
    bool record;
};

struct Gate {
    std::mutex mu;
    std::condition_variable cv_coord;
    std::condition_variable cv_workers;
    uint64_t total_workers;
    uint64_t arrived = 0;
    uint64_t phase = 0;

    explicit Gate(uint64_t n) : total_workers(n) {}

    void worker_wait(uint64_t want_phase) {
        std::unique_lock<std::mutex> lk(mu);
        arrived += 1;
        if (arrived == total_workers) {
            cv_coord.notify_one();
        }
        cv_workers.wait(lk, [&] { return phase >= want_phase; });
    }

    void coord_wait_all() {
        std::unique_lock<std::mutex> lk(mu);
        cv_coord.wait(lk, [&] { return arrived == total_workers; });
        arrived = 0;
    }

    void coord_release(uint64_t next_phase) {
        {
            std::lock_guard<std::mutex> lk(mu);
            phase = next_phase;
        }
        cv_workers.notify_all();
    }
};

void toggle_perf(const char* ctl, const char* ack, const char* command) {
    char got[5];
    const int out = open(ctl, O_WRONLY);
    const int in = open(ack, O_RDONLY);
    const ssize_t size = ssize_t(strlen(command));
    if (out < 0 || in < 0 || write(out, command, size) != size) abort();
    for (ssize_t at = 0, n = 0; at < 5; at += n) {
        n = read(in, got + at, 5 - at);
        if (n <= 0) abort();
    }
    if (memcmp(got, "ack\n", 5) != 0) abort();
    close(out);
    close(in);
}

struct Summary {
    uint64_t sched;
    uint64_t digest;
    uint64_t oracle;
};

template <size_t Bytes>
Summary expected_summary(const Shape& shape) {
    const uint64_t each = shape.events / shape.producers;
    const auto hashes = build_pool_hashes<Bytes>();
    uint64_t sched = SEED;
    uint64_t digest = 0;
    uint64_t oracle = SEED;
    for (uint64_t p = 0; p < shape.producers; ++p) {
        uint64_t state = producer_seed(p, shape.capacity, shape.payload);
        for (uint64_t seq = 0; seq < each; ++seq) {
            const uint64_t eid = next_u64(state);
            const uint64_t ph = hashes[eid & POOL_MASK];
            const uint64_t ord = p * each + seq;
            sched = fold64(fold64(sched, eid), ph);
            digest += item_digest(p, seq, ord, eid, ph);
            oracle = oracle_step(oracle, p, seq, ord, seq, eid, ph);
        }
    }
    return {sched, digest, oracle};
}

template <size_t Bytes>
uint64_t verify_records(const Shape& shape, std::vector<Rec>& all) {
    if (all.size() != shape.events) {
        fprintf(stderr, "record count mismatch: %zu != %llu\n", all.size(),
                (unsigned long long)shape.events);
        std::exit(1);
    }
    std::sort(all.begin(), all.end(), [](const Rec& a, const Rec& b) {
        if (a.producer != b.producer) return a.producer < b.producer;
        return a.seq < b.seq;
    });
    const uint64_t each = shape.events / shape.producers;
    const auto hashes = build_pool_hashes<Bytes>();
    uint64_t oracle = SEED;
    size_t idx = 0;
    for (uint64_t p = 0; p < shape.producers; ++p) {
        uint64_t state = producer_seed(p, shape.capacity, shape.payload);
        for (uint64_t seq = 0; seq < each; ++seq) {
            const uint64_t eid = next_u64(state);
            const uint64_t ph = hashes[eid & POOL_MASK];
            const Rec& rec = all[idx++];
            if (rec.producer != p || rec.seq != seq || rec.event_id != eid ||
                rec.payload_hash != ph) {
                fprintf(stderr, "record mismatch at p=%llu seq=%llu\n", (unsigned long long)p,
                        (unsigned long long)seq);
                std::exit(1);
            }
            const uint64_t ord = p * each + seq;
            oracle = oracle_step(oracle, p, seq, ord, seq, eid, ph);
        }
    }
    return oracle;
}

struct RunOutcome {
    uint64_t completed;
    uint64_t digest;
    uint64_t oracle;
    bool fifo_ok;
    bool empty;
    long long kernel_ns;
};

template <size_t Bytes>
RunOutcome run_shape(const Shape& shape, bool timed, const char* ctl, const char* ack) {
    using Ev = Event<Bytes>;
    using Queue = moodycamel::ConcurrentQueue<Ev>;

    Queue q(shape.capacity, shape.producers, 0);
    Gate gate(shape.producers + shape.consumers);
    std::atomic<uint64_t> warm_done_producers{0};
    std::atomic<uint64_t> warm_done_consumers{0};
    std::atomic<uint64_t> timed_done_producers{0};
    std::atomic<uint64_t> timed_done_consumers{0};

    const uint64_t each = shape.events / shape.producers;
    const uint64_t warm_each = shape.batch * shape.consumers;

    struct ConsumerResult {
        uint64_t completed = 0;
        uint64_t digest = 0;
        bool fifo_ok = true;
        std::vector<Rec> records;
    };

    std::vector<ConsumerResult> results(shape.consumers);
    std::vector<std::thread> producers;
    std::vector<std::thread> consumers;
    producers.reserve(shape.producers);
    consumers.reserve(shape.consumers);

    for (uint64_t me = 0; me < shape.producers; ++me) {
        producers.emplace_back([&, me]() {
            moodycamel::ProducerToken ptok(q);
            const auto pool = build_pool<Bytes>();
            uint64_t state = producer_seed(me, shape.capacity, shape.payload);
            std::vector<uint64_t> ids;
            ids.reserve(each);
            for (uint64_t i = 0; i < each; ++i) {
                ids.push_back(next_u64(state));
            }

            gate.worker_wait(1);

            for (uint64_t seq = 0; seq < warm_each; ++seq) {
                Ev ev = PayloadOps<Bytes>::pack(WARM_BIT | make_tag(me, seq), seq,
                                                pool[seq & POOL_MASK]);
                unsigned spin = 0;
                while (!q.try_enqueue(ptok, ev)) {
                    if (++spin < 32) {
                        cpu_relax();
                    } else {
                        std::this_thread::yield();
                        spin = 0;
                    }
                }
            }
            warm_done_producers.fetch_add(1, std::memory_order_release);

            gate.worker_wait(2);

            const uint64_t base_tag = me << 48;
            for (uint64_t seq = 0; seq < each; ++seq) {
                const uint64_t eid = ids[seq];
                Ev ev = PayloadOps<Bytes>::pack(base_tag | seq, eid, pool[eid & POOL_MASK]);
                unsigned spin = 0;
                while (!q.try_enqueue(ptok, ev)) {
                    if (++spin < 32) {
                        cpu_relax();
                    } else {
                        std::this_thread::yield();
                        spin = 0;
                    }
                }
            }
            timed_done_producers.fetch_add(1, std::memory_order_release);

            gate.worker_wait(3);
        });
    }

    for (uint64_t me = 0; me < shape.consumers; ++me) {
        consumers.emplace_back([&, me]() {
            moodycamel::ConsumerToken ctok(q);
            std::vector<uint64_t> last_seq(shape.producers, 0);
            ConsumerResult& out = results[me];
            if (shape.record) {
                out.records.reserve(shape.events / shape.consumers + 1024);
            }

            gate.worker_wait(1);

            Ev ev{};
            bool items_left = true;
            unsigned spin = 0;
            do {
                items_left = warm_done_producers.load(std::memory_order_acquire) != shape.producers;
                bool got_any = false;
                while (q.try_dequeue(ctok, ev)) {
                    items_left = true;
                    got_any = true;
                    if ((ev.tag & WARM_BIT) == 0) abort();
                    (void)PayloadOps<Bytes>::hash_event(ev);
                }
                if (got_any) {
                    spin = 0;
                } else if (items_left) {
                    if (++spin < 32) {
                        cpu_relax();
                    } else {
                        std::this_thread::yield();
                        spin = 0;
                    }
                }
            } while (items_left ||
                     warm_done_consumers.fetch_add(1, std::memory_order_acq_rel) + 1 ==
                         shape.consumers);

            gate.worker_wait(2);

            uint64_t completed = 0;
            uint64_t digest = 0;
            bool fifo_ok = true;
            spin = 0;
            do {
                items_left =
                    timed_done_producers.load(std::memory_order_acquire) != shape.producers;
                bool got_any = false;
                while (q.try_dequeue(ctok, ev)) {
                    items_left = true;
                    got_any = true;
                    const uint64_t p = ev.tag >> 48;
                    const uint64_t seq = ev.tag & SEQ_MASK;
                    const uint64_t next_s = seq + 1;
                    if (next_s <= last_seq[p]) {
                        fifo_ok = false;
                    }
                    last_seq[p] = next_s;
                    const uint64_t ph = PayloadOps<Bytes>::hash_event(ev);
                    const uint64_t ord = p * each + seq;
                    digest += item_digest(p, seq, ord, ev.event_id, ph);
                    if (shape.record) {
                        out.records.push_back({p, seq, ev.event_id, ph});
                    }
                    completed += 1;
                }
                if (got_any) {
                    spin = 0;
                } else if (items_left) {
                    if (++spin < 32) {
                        cpu_relax();
                    } else {
                        std::this_thread::yield();
                        spin = 0;
                    }
                }
            } while (items_left ||
                     timed_done_consumers.fetch_add(1, std::memory_order_acq_rel) + 1 ==
                         shape.consumers);

            out.completed = completed;
            out.digest = digest;
            out.fifo_ok = fifo_ok;

            gate.worker_wait(3);
        });
    }

    gate.coord_wait_all();
    gate.coord_release(1);
    gate.coord_wait_all();

    const bool use_perf = timed && ctl != nullptr && ack != nullptr && access(ctl, F_OK) == 0;
    if (use_perf) toggle_perf(ctl, ack, "enable\n");
    const auto t0 = std::chrono::steady_clock::now();
    gate.coord_release(2);
    gate.coord_wait_all();
    const auto t1 = std::chrono::steady_clock::now();
    if (use_perf) toggle_perf(ctl, ack, "disable\n");

    const long long kernel_ns =
        timed ? std::chrono::duration_cast<std::chrono::nanoseconds>(t1 - t0).count() : 0;

    gate.coord_release(3);
    for (auto& th : producers) th.join();
    for (auto& th : consumers) th.join();

    Ev leftover{};
    const bool empty = !q.try_dequeue(leftover);

    uint64_t completed = 0;
    uint64_t digest = 0;
    bool fifo_ok = true;
    std::vector<Rec> all_recs;
    if (shape.record) all_recs.reserve(shape.events);
    for (const auto& r : results) {
        completed += r.completed;
        digest += r.digest;
        fifo_ok = fifo_ok && r.fifo_ok;
        if (shape.record) {
            all_recs.insert(all_recs.end(), r.records.begin(), r.records.end());
        }
    }
    if (completed != shape.events) {
        fprintf(stderr, "completed %llu != expected %llu\n", (unsigned long long)completed,
                (unsigned long long)shape.events);
        std::exit(1);
    }
    if (!fifo_ok) {
        fprintf(stderr, "per-producer FIFO order violation\n");
        std::exit(1);
    }
    if (!empty) {
        fprintf(stderr, "queue not empty at completion\n");
        std::exit(1);
    }
    uint64_t oracle = shape.record ? verify_records<Bytes>(shape, all_recs) : 0;
    return {completed, digest, oracle, fifo_ok, empty, kernel_ns};
}

template <size_t Bytes>
void run_refuse(uint64_t cap) {
    using Ev = Event<Bytes>;
    const auto pool = build_pool<Bytes>();
    const auto hashes = build_pool_hashes<Bytes>();
    uint64_t state = producer_seed(0, cap, Bytes);

    moodycamel::ConcurrentQueue<Ev> q(cap);
    moodycamel::ProducerToken ptok(q);
    moodycamel::ConsumerToken ctok(q);

    std::vector<uint64_t> expected_ids;
    expected_ids.reserve(cap + 48);
    uint64_t enqueued = 0;
    uint64_t refused = 0;

    for (uint64_t seq = 0; seq < cap; ++seq) {
        const uint64_t eid = next_u64(state);
        expected_ids.push_back(eid);
        Ev ev = PayloadOps<Bytes>::pack(seq, eid, pool[eid & POOL_MASK]);
        if (!q.try_enqueue(ptok, ev)) {
            fprintf(stderr, "unexpected refusal before capacity at %llu\n",
                    (unsigned long long)seq);
            std::exit(1);
        }
        enqueued += 1;
    }
    for (uint64_t extra = 0; extra < 32; ++extra) {
        Ev ev = PayloadOps<Bytes>::pack(cap + extra, extra, pool[extra & POOL_MASK]);
        if (q.try_enqueue(ptok, ev)) {
            fprintf(stderr, "admitted past capacity at extra=%llu\n", (unsigned long long)extra);
            std::exit(1);
        }
        refused += 1;
    }

    uint64_t oracle = SEED;
    uint64_t completed = 0;
    for (uint64_t seq = 0; seq < 32; ++seq) {
        Ev ev{};
        if (!q.try_dequeue(ctok, ev)) {
            fprintf(stderr, "missing item during partial drain\n");
            std::exit(1);
        }
        const uint64_t eid = expected_ids[seq];
        const uint64_t ph = PayloadOps<Bytes>::hash_event(ev);
        if (ev.tag != seq || ev.event_id != eid || ph != hashes[eid & POOL_MASK]) {
            fprintf(stderr, "payload or order mismatch in refuse partial drain\n");
            std::exit(1);
        }
        oracle = oracle_step(oracle, 0, seq, seq, completed, eid, ph);
        completed += 1;
    }

    for (uint64_t k = 0; k < 32; ++k) {
        const uint64_t seq = cap + k;
        const uint64_t eid = next_u64(state);
        expected_ids.push_back(eid);
        Ev ev = PayloadOps<Bytes>::pack(seq, eid, pool[eid & POOL_MASK]);
        if (!q.try_enqueue(ptok, ev)) {
            fprintf(stderr, "refused after draining 32 slots at k=%llu\n", (unsigned long long)k);
            std::exit(1);
        }
        enqueued += 1;
    }
    for (uint64_t extra = 0; extra < 16; ++extra) {
        Ev ev = PayloadOps<Bytes>::pack(cap + 32 + extra, extra, pool[extra & POOL_MASK]);
        if (q.try_enqueue(ptok, ev)) {
            fprintf(stderr, "admitted past capacity on second fill\n");
            std::exit(1);
        }
        refused += 1;
    }

    for (uint64_t seq = 32; seq < cap + 32; ++seq) {
        Ev ev{};
        if (!q.try_dequeue(ctok, ev)) {
            fprintf(stderr, "missing item during full drain\n");
            std::exit(1);
        }
        const uint64_t eid = expected_ids[seq];
        const uint64_t ph = PayloadOps<Bytes>::hash_event(ev);
        if (ev.tag != seq || ev.event_id != eid || ph != hashes[eid & POOL_MASK]) {
            fprintf(stderr, "payload or order mismatch in refuse drain\n");
            std::exit(1);
        }
        oracle = oracle_step(oracle, 0, seq, seq, completed, eid, ph);
        completed += 1;
    }
    Ev probe{};
    if (q.try_dequeue(ctok, probe)) {
        fprintf(stderr, "queue not empty after full drain\n");
        std::exit(1);
    }

    moodycamel::BlockingConcurrentQueue<Ev> bq(64);
    moodycamel::ProducerToken bptok(bq);
    moodycamel::ConsumerToken bctok(bq);
    for (uint64_t k = 0; k < 16; ++k) {
        const uint64_t seq = cap + 32 + k;
        const uint64_t eid = next_u64(state);
        expected_ids.push_back(eid);
        Ev ev = PayloadOps<Bytes>::pack(seq, eid, pool[eid & POOL_MASK]);
        if (!bq.enqueue(bptok, ev)) {
            fprintf(stderr, "enqueue failed in blocking burst\n");
            std::exit(1);
        }
        enqueued += 1;
    }
    for (uint64_t k = 0; k < 16; ++k) {
        const uint64_t seq = cap + 32 + k;
        Ev ev{};
        bq.wait_dequeue(bctok, ev);
        const uint64_t eid = expected_ids[seq];
        const uint64_t ph = PayloadOps<Bytes>::hash_event(ev);
        if (ev.tag != seq || ev.event_id != eid || ph != hashes[eid & POOL_MASK]) {
            fprintf(stderr, "payload or order mismatch in blocking burst\n");
            std::exit(1);
        }
        oracle = oracle_step(oracle, 0, seq, seq, completed, eid, ph);
        completed += 1;
    }
    const bool end_empty = !bq.try_dequeue(bctok, probe);
    if (enqueued != completed) {
        fprintf(stderr, "enqueued != completed\n");
        std::exit(1);
    }
    printf("{\"mode\":\"refuse\",\"cap\":%llu,\"payload\":%zu,\"completed\":%llu,\"refused\":%llu,"
           "\"empty\":%d,\"oracle\":\"%016llx\"}\n",
           (unsigned long long)cap, Bytes, (unsigned long long)completed,
           (unsigned long long)refused, end_empty ? 1 : 0, (unsigned long long)oracle);
}

bool parse_u64(const char* s, uint64_t& out) {
    if (!s || *s == '\0') return false;
    char* end = nullptr;
    unsigned long long v = strtoull(s, &end, 10);
    if (!end || *end != '\0') return false;
    out = uint64_t(v);
    return true;
}

template <size_t Bytes>
int dispatch_mode(const std::string& mode, Shape shape, const char* ctl, const char* ack) {
    if (mode == "inputs") {
        const Summary s = expected_summary<Bytes>(shape);
        printf("{\"mode\":\"inputs\",\"p\":%llu,\"c\":%llu,\"cap\":%llu,\"payload\":%llu,"
               "\"events\":%llu,\"schedule\":\"%016llx\",\"digest\":\"%016llx\","
               "\"oracle\":\"%016llx\"}\n",
               (unsigned long long)shape.producers, (unsigned long long)shape.consumers,
               (unsigned long long)shape.capacity, (unsigned long long)shape.payload,
               (unsigned long long)shape.events, (unsigned long long)s.sched,
               (unsigned long long)s.digest, (unsigned long long)s.oracle);
        return 0;
    }
    if (mode == "check") {
        shape.record = true;
        const RunOutcome res = run_shape<Bytes>(shape, false, nullptr, nullptr);
        const Summary exp = expected_summary<Bytes>(shape);
        if (res.digest != exp.digest || res.oracle != exp.oracle) {
            fprintf(stderr, "oracle digest drift\n");
            return 1;
        }
        printf("{\"shape\":\"%llup%lluc-cap%llu-%llub\",\"events\":%llu,\"completed\":%llu,"
               "\"dropped\":0,\"empty\":%d,\"fifo_ok\":%d,\"oracle\":\"%016llx\","
               "\"digest\":\"%016llx\"}\n",
               (unsigned long long)shape.producers, (unsigned long long)shape.consumers,
               (unsigned long long)shape.capacity, (unsigned long long)shape.payload,
               (unsigned long long)shape.events, (unsigned long long)res.completed,
               res.empty ? 1 : 0, res.fifo_ok ? 1 : 0, (unsigned long long)res.oracle,
               (unsigned long long)res.digest);
        return 0;
    }
    if (mode == "time") {
        const RunOutcome res = run_shape<Bytes>(shape, true, ctl, ack);
        printf("{\"ops\":%llu,\"completed\":%llu,\"dropped\":0,\"empty\":%d,"
               "\"digest\":\"%016llx\",\"kernel_ns\":%lld}\n",
               (unsigned long long)shape.events, (unsigned long long)res.completed,
               res.empty ? 1 : 0, (unsigned long long)res.digest, res.kernel_ns);
        return 0;
    }
    fprintf(stderr, "unknown mode: %s\n", mode.c_str());
    return 1;
}

}  // namespace

int main(int argc, char** argv) {
    if (argc < 2) {
        fprintf(stderr,
                "usage: inputs|check|time P C CAP PAYLOAD EVENTS [CTL ACK] | refuse CAP PAYLOAD\n");
        return 1;
    }
    const std::string mode = argv[1];
    if (mode == "refuse") {
        uint64_t cap = 0, payload = 0;
        if (argc != 4 || !parse_u64(argv[2], cap) || !parse_u64(argv[3], payload)) return 1;
        if (cap != 64 && cap != 1024 && cap != 65536) return 1;
        switch (payload) {
            case 0: run_refuse<0>(cap); return 0;
            case 8: run_refuse<8>(cap); return 0;
            case 64: run_refuse<64>(cap); return 0;
            case 256: run_refuse<256>(cap); return 0;
            default: return 1;
        }
    }

    uint64_t p = 0, c = 0, cap = 0, payload = 0, events = 0;
    if (argc < 7 || !parse_u64(argv[2], p) || !parse_u64(argv[3], c) ||
        !parse_u64(argv[4], cap) || !parse_u64(argv[5], payload) ||
        !parse_u64(argv[6], events)) {
        return 1;
    }
    if ((p != 1 && p != 2 && p != 4 && p != 8) || (c != 1 && c != 2 && c != 4 && c != 8) ||
        (cap != 64 && cap != 1024 && cap != 65536) ||
        (payload != 0 && payload != 8 && payload != 64 && payload != 256) || events == 0 ||
        events % p != 0) {
        return 1;
    }
    const char* ctl = argc >= 9 ? argv[7] : nullptr;
    const char* ack = argc >= 9 ? argv[8] : nullptr;
    Shape shape{p, c, cap, payload, events, chosen_batch(cap, c), false};
    switch (payload) {
        case 0: return dispatch_mode<0>(mode, shape, ctl, ack);
        case 8: return dispatch_mode<8>(mode, shape, ctl, ack);
        case 64: return dispatch_mode<64>(mode, shape, ctl, ack);
        case 256: return dispatch_mode<256>(mode, shape, ctl, ack);
        default: return 1;
    }
}
