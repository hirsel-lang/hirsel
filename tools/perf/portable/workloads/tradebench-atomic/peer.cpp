// Adapted from mazshakibaii/modern-systems-benchmark, tradebench/cpp/tradebench_atomic.cpp.
// Copyright (c) 2026 mazshakibaii. MIT license in LICENSE.
#include <cinttypes>
#include <cerrno>
#include <cstdint>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <sys/mman.h>

namespace {

constexpr uint64_t P = 1099511628211ULL;
constexpr uint64_t H0 = 14695981039346656037ULL;

inline uint64_t mix(uint64_t h, uint64_t x) {
    return (h ^ x) * P;
}

inline void step_mod(uint64_t& s, uint64_t add, uint64_t mod) {
    const uint64_t t = s + add;
    s = (t >= mod) ? (t - mod) : t;
}

#if defined(__GNUC__) || defined(__clang__)
#define TB_ALWAYS_INLINE inline __attribute__((always_inline))
#else
#define TB_ALWAYS_INLINE inline
#endif

template <typename T>
class HugeBuf {
public:
    explicit HugeBuf(uint64_t n) {
        const size_t raw = static_cast<size_t>(n) * sizeof(T);
        bytes_ = (raw + 4095U) & ~size_t(4095U);
        if (bytes_ == 0) return;
        void* p = mmap(nullptr, bytes_, PROT_READ | PROT_WRITE,
                       MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        if (p != MAP_FAILED) {
            ptr_ = static_cast<T*>(p);
            mapped_ = true;
#if defined(MADV_HUGEPAGE) && !defined(TB_NO_HUGEPAGE)
            madvise(ptr_, bytes_, MADV_HUGEPAGE);
#endif
        } else {
            ptr_ = static_cast<T*>(std::calloc(bytes_, 1));
            if (!ptr_) {
                std::fprintf(stderr, "allocation failed\n");
                std::exit(1);
            }
        }
    }
    ~HugeBuf() {
        if (!ptr_) return;
        if (mapped_) munmap(ptr_, bytes_);
        else std::free(ptr_);
    }
    HugeBuf(const HugeBuf&) = delete;
    HugeBuf& operator=(const HugeBuf&) = delete;
    T* get() { return ptr_; }
private:
    T* ptr_ = nullptr;
    size_t bytes_ = 0;
    bool mapped_ = false;
};

class AtomicEngine {
public:
    static constexpr uint32_t SYMBOLS = 8;
    static constexpr uint32_t LEVELS = 256;
    static constexpr uint32_t USERS = 255;
    static constexpr uint32_t ACCOUNTS = 256;
    static constexpr uint32_t FEE = 255;
    static constexpr uint32_t MAX_QTY = 1000;
    static constexpr uint64_t FEE_DIV = 1000;
    static constexpr uint32_t TOTAL_LEVELS = SYMBOLS * LEVELS;
    static constexpr uint32_t POS_LEN = ACCOUNTS * SYMBOLS;
    static constexpr int64_t INITIAL_CASH = 1000000000LL;
    static constexpr int64_t INITIAL_POS = 1000000LL;

    // Mandatory per-order arrays.
    uint32_t* __restrict ometa;
    uint32_t* __restrict oqty;
    uint64_t* __restrict ohold;
    int32_t* __restrict oprev;
    int32_t* __restrict onext;
    uint8_t* __restrict oactive;

    // Mandatory book arrays.
    int32_t bid_head[TOTAL_LEVELS], bid_tail[TOTAL_LEVELS];
    int32_t ask_head[TOTAL_LEVELS], ask_tail[TOTAL_LEVELS];
    uint64_t bid_bits[SYMBOLS * 4], ask_bits[SYMBOLS * 4];
    int32_t best_bid[SYMBOLS], best_ask[SYMBOLS];

    // Mandatory ledger arrays.
    int64_t cash[ACCOUNTS], cash_hold[ACCOUNTS];
    int64_t pos[POS_LEN], pos_hold[POS_LEN];

    uint64_t accepted = 0, rejected = 0, fills = 0, cancelled = 0;
    uint64_t replaced = 0, stp = 0, volume = 0, notional = 0, fees = 0;
    uint64_t h = H0, md = H0;
    uint64_t ledger_result = H0, book_result = H0;

    static TB_ALWAYS_INLINE uint64_t price_of(uint32_t sym, uint32_t level) {
        return 100000ULL + static_cast<uint64_t>(sym) * 10000ULL +
               static_cast<uint64_t>(level);
    }

    static TB_ALWAYS_INLINE uint32_t encode_meta(uint32_t sym, uint32_t side,
                                                 uint32_t level, uint32_t acct) {
        return sym | (side << 3) | (level << 4) | (acct << 12);
    }

    static TB_ALWAYS_INLINE void set_bit(uint64_t* bits, uint32_t sym, uint32_t level) {
        bits[sym * 4 + (level >> 6)] |= (1ULL << (level & 63));
    }

    static TB_ALWAYS_INLINE void clear_bit(uint64_t* bits, uint32_t sym, uint32_t level) {
        bits[sym * 4 + (level >> 6)] &= ~(1ULL << (level & 63));
    }

    TB_ALWAYS_INLINE int32_t next_ask_level(uint32_t sym, int32_t level) const {
        const uint32_t start = static_cast<uint32_t>(level) + 1U;
        if (start >= LEVELS) return static_cast<int32_t>(LEVELS);
        const uint32_t base = sym * 4;
        uint32_t wi = start >> 6;
        const uint32_t bit = start & 63U;
        uint64_t word = ask_bits[base + wi] & ~((1ULL << bit) - 1ULL);
        while (true) {
            if (word) {
                return static_cast<int32_t>((wi << 6) + static_cast<uint32_t>(__builtin_ctzll(word)));
            }
            ++wi;
            if (wi >= 4U) return static_cast<int32_t>(LEVELS);
            word = ask_bits[base + wi];
        }
    }

    TB_ALWAYS_INLINE int32_t next_bid_level(uint32_t sym, int32_t level) const {
        const int32_t start = level - 1;
        if (start < 0) return -1;
        const uint32_t base = sym * 4;
        uint32_t wi = static_cast<uint32_t>(start) >> 6;
        const uint32_t bit = static_cast<uint32_t>(start) & 63U;
        const uint64_t mask = (bit == 63U) ? ~0ULL : ((1ULL << (bit + 1U)) - 1ULL);
        uint64_t word = bid_bits[base + wi] & mask;
        while (true) {
            if (word) {
                return static_cast<int32_t>((wi << 6) +
                       static_cast<uint32_t>(63 - __builtin_clzll(word)));
            }
            if (wi == 0) return -1;
            --wi;
            word = bid_bits[base + wi];
        }
    }

    TB_ALWAYS_INLINE void remove_book(int32_t j) {
        const uint32_t meta = ometa[j];
        const uint32_t sym = meta & 7U;
        const uint32_t side = (meta >> 3) & 1U;
        const uint32_t level = (meta >> 4) & 255U;
        const uint32_t idx = sym * LEVELS + level;
        const int32_t p = oprev[j];
        const int32_t q = onext[j];
        if (side == 0) {
            if (p == -1) bid_head[idx] = q;
            else onext[p] = q;
            if (q == -1) bid_tail[idx] = p;
            else oprev[q] = p;
            if (bid_head[idx] == -1) {
                clear_bit(bid_bits, sym, level);
                const int32_t bb = best_bid[sym];
                if (bb == static_cast<int32_t>(level)) {
                    best_bid[sym] = next_bid_level(sym, bb);
                }
            }
        } else {
            if (p == -1) ask_head[idx] = q;
            else onext[p] = q;
            if (q == -1) ask_tail[idx] = p;
            else oprev[q] = p;
            if (ask_head[idx] == -1) {
                clear_bit(ask_bits, sym, level);
                const int32_t ba = best_ask[sym];
                if (ba == static_cast<int32_t>(level)) {
                    best_ask[sym] = next_ask_level(sym, ba);
                }
            }
        }
        oactive[j] = 0;
    }

    TB_ALWAYS_INLINE void rest_order(int32_t j, uint32_t sym, uint32_t side,
                                     uint32_t level, uint32_t qty) {
        const uint32_t idx = sym * LEVELS + level;
        oqty[j] = qty;
        oactive[j] = 1;
        if (side == 0) {
            const int32_t prev = bid_tail[idx];
            oprev[j] = prev;
            onext[j] = -1;
            if (prev == -1) bid_head[idx] = j;
            else onext[prev] = j;
            bid_tail[idx] = j;
            set_bit(bid_bits, sym, level);
            if (static_cast<int32_t>(level) > best_bid[sym]) {
                best_bid[sym] = static_cast<int32_t>(level);
            }
        } else {
            const int32_t prev = ask_tail[idx];
            oprev[j] = prev;
            onext[j] = -1;
            if (prev == -1) ask_head[idx] = j;
            else onext[prev] = j;
            ask_tail[idx] = j;
            set_bit(ask_bits, sym, level);
            if (static_cast<int32_t>(level) < best_ask[sym]) {
                best_ask[sym] = static_cast<int32_t>(level);
            }
        }
    }

    TB_ALWAYS_INLINE void release_hold(int32_t j) {
        const uint32_t meta = ometa[j];
        const uint32_t sym = meta & 7U;
        const uint32_t side = (meta >> 3) & 1U;
        const uint32_t acct = meta >> 12;
        const uint32_t q = oqty[j];
        if (side == 0) {
            const uint64_t hd = ohold[j];
            if (hd) {
                cash[acct] += static_cast<int64_t>(hd);
                cash_hold[acct] -= static_cast<int64_t>(hd);
                ohold[j] = 0;
            }
        } else {
            if (q) {
                const uint32_t k = acct * SYMBOLS + sym;
                pos[k] += static_cast<int64_t>(q);
                pos_hold[k] -= static_cast<int64_t>(q);
            }
        }
        oqty[j] = 0;
    }

    TB_ALWAYS_INLINE void reject(uint64_t reason) {
        ++rejected;
        h = mix(h, 1);
        h = mix(h, reason);
    }

    TB_ALWAYS_INLINE uint32_t match_order(int32_t in_id, uint32_t sym, uint32_t side,
                                          uint32_t acct, int32_t limit_level,
                                          uint32_t qty) {
        const uint32_t base = sym * LEVELS;
        if (side == 0) {
            // Incoming buy matches resting asks.
            while (qty > 0) {
                const int32_t lvl = best_ask[sym];
                if (lvl >= static_cast<int32_t>(LEVELS) || lvl > limit_level) break;
                const uint32_t idx = base + static_cast<uint32_t>(lvl);
                const int32_t k = ask_head[idx];
                const uint32_t kmeta = ometa[k];
                const uint32_t kside = (kmeta >> 3) & 1U;
                const uint32_t kacct = kmeta >> 12;
                if (kacct == acct) {
                    const uint32_t remk = oqty[k];
                    release_hold(k);
                    remove_book(k);
                    ++stp;
                    h = mix(h, 7);
                    h = mix(h, static_cast<uint64_t>(k));
                    h = mix(h, static_cast<uint64_t>(remk));
                    continue;
                }
                const uint32_t kq = oqty[k];
                const uint32_t fill = qty < kq ? qty : kq;
                const uint64_t tp = price_of(sym, static_cast<uint32_t>(lvl));
                const uint64_t nt = static_cast<uint64_t>(fill) * tp;
                const uint64_t fee = nt / FEE_DIV;
                const uint64_t total = nt + fee;
                const uint32_t buyer = acct;
                const uint32_t seller = kacct;
                ohold[in_id] -= total;
                cash_hold[buyer] -= static_cast<int64_t>(total);
                cash[seller] += static_cast<int64_t>(nt);
                cash[FEE] += static_cast<int64_t>(fee);
                fees += fee;
                const uint32_t pidx_seller = seller * SYMBOLS + sym;
                const uint32_t pidx_buyer = buyer * SYMBOLS + sym;
                pos_hold[pidx_seller] -= static_cast<int64_t>(fill);
                pos[pidx_buyer] += static_cast<int64_t>(fill);
                ++fills;
                volume += fill;
                notional += nt;
                h = mix(h, 8);
                h = mix(h, static_cast<uint64_t>(k));
                h = mix(h, tp);
                h = mix(h, static_cast<uint64_t>(fill));
                h = mix(h, nt);
                h = mix(h, fee);
                h = mix(h, static_cast<uint64_t>(buyer));
                h = mix(h, static_cast<uint64_t>(seller));
                qty -= fill;
                const uint32_t nkq = kq - fill;
                oqty[k] = nkq;
                if (nkq == 0) {
                    if (kside == 0 && ohold[k] != 0) {
                        const uint64_t hd = ohold[k];
                        cash[kacct] += static_cast<int64_t>(hd);
                        cash_hold[kacct] -= static_cast<int64_t>(hd);
                        ohold[k] = 0;
                    }
                    remove_book(k);
                }
            }
        } else {
            // Incoming sell matches resting bids.
            while (qty > 0) {
                const int32_t lvl = best_bid[sym];
                if (lvl < 0 || lvl < limit_level) break;
                const uint32_t idx = base + static_cast<uint32_t>(lvl);
                const int32_t k = bid_head[idx];
                const uint32_t kmeta = ometa[k];
                const uint32_t kside = (kmeta >> 3) & 1U;
                const uint32_t kacct = kmeta >> 12;
                if (kacct == acct) {
                    const uint32_t remk = oqty[k];
                    release_hold(k);
                    remove_book(k);
                    ++stp;
                    h = mix(h, 7);
                    h = mix(h, static_cast<uint64_t>(k));
                    h = mix(h, static_cast<uint64_t>(remk));
                    continue;
                }
                const uint32_t kq = oqty[k];
                const uint32_t fill = qty < kq ? qty : kq;
                const uint64_t tp = price_of(sym, static_cast<uint32_t>(lvl));
                const uint64_t nt = static_cast<uint64_t>(fill) * tp;
                const uint64_t fee = nt / FEE_DIV;
                const uint64_t total = nt + fee;
                const uint32_t buyer = kacct;
                const uint32_t seller = acct;
                ohold[k] -= total;
                cash_hold[buyer] -= static_cast<int64_t>(total);
                cash[seller] += static_cast<int64_t>(nt);
                cash[FEE] += static_cast<int64_t>(fee);
                fees += fee;
                const uint32_t pidx_seller = seller * SYMBOLS + sym;
                const uint32_t pidx_buyer = buyer * SYMBOLS + sym;
                pos_hold[pidx_seller] -= static_cast<int64_t>(fill);
                pos[pidx_buyer] += static_cast<int64_t>(fill);
                ++fills;
                volume += fill;
                notional += nt;
                h = mix(h, 8);
                h = mix(h, static_cast<uint64_t>(k));
                h = mix(h, tp);
                h = mix(h, static_cast<uint64_t>(fill));
                h = mix(h, nt);
                h = mix(h, fee);
                h = mix(h, static_cast<uint64_t>(buyer));
                h = mix(h, static_cast<uint64_t>(seller));
                qty -= fill;
                const uint32_t nkq = kq - fill;
                oqty[k] = nkq;
                if (nkq == 0) {
                    if (kside == 0 && ohold[k] != 0) {
                        const uint64_t hd = ohold[k];
                        cash[kacct] += static_cast<int64_t>(hd);
                        cash_hold[kacct] -= static_cast<int64_t>(hd);
                        ohold[k] = 0;
                    }
                    remove_book(k);
                }
            }
        }
        oqty[in_id] = qty;
        return qty;
    }

    static TB_ALWAYS_INLINE int64_t gen_target(uint64_t i) {
        if (i == 0) return -1;
        if (i < (1ULL << 40)) {
            const uint64_t extra = (i * 26125ULL + 1013904223ULL) >> 16;
            if (extra < i) return static_cast<int64_t>(extra);
            if (i <= 0xFFFFFFFFULL && extra <= 0xFFFFFFFFULL) {
                return static_cast<int64_t>(
                    static_cast<uint32_t>(extra) % static_cast<uint32_t>(i));
            }
            return static_cast<int64_t>(extra % i);
        }
        const uint64_t num = i * 1664525ULL + 1013904223ULL;
        return static_cast<int64_t>((num >> 16) % i);
    }

    void run(uint64_t n) {
        HugeBuf<uint32_t> ometa_buf(n);
        HugeBuf<uint32_t> oqty_buf(n);
        HugeBuf<uint64_t> ohold_buf(n);
        HugeBuf<int32_t> oprev_buf(n);
        HugeBuf<int32_t> onext_buf(n);
        HugeBuf<uint8_t> oactive_buf(n);
        ometa = ometa_buf.get();
        oqty = oqty_buf.get();
        ohold = ohold_buf.get();
        oprev = oprev_buf.get();
        onext = onext_buf.get();
        oactive = oactive_buf.get();

#ifdef TB_FILL_LINKS
        for (uint64_t j = 0; j < n; ++j) {
            oprev[j] = -1;
            onext[j] = -1;
        }
#endif

        for (uint32_t idx = 0; idx < TOTAL_LEVELS; ++idx) {
            bid_head[idx] = bid_tail[idx] = -1;
            ask_head[idx] = ask_tail[idx] = -1;
        }
        for (uint32_t w = 0; w < SYMBOLS * 4; ++w) {
            bid_bits[w] = 0;
            ask_bits[w] = 0;
        }
        for (uint32_t s = 0; s < SYMBOLS; ++s) {
            best_bid[s] = -1;
            best_ask[s] = static_cast<int32_t>(LEVELS);
        }
        for (uint32_t a = 0; a < ACCOUNTS; ++a) {
            cash[a] = 0;
            cash_hold[a] = 0;
            const uint32_t base = a * SYMBOLS;
            for (uint32_t s = 0; s < SYMBOLS; ++s) {
                pos[base + s] = 0;
                pos_hold[base + s] = 0;
            }
        }
        for (uint32_t a = 0; a < USERS; ++a) {
            cash[a] = INITIAL_CASH;
            const uint32_t base = a * SYMBOLS;
            for (uint32_t s = 0; s < SYMBOLS; ++s) {
                pos[base + s] = INITIAL_POS;
            }
        }

        constexpr uint64_t KIND_MOD = 100ULL * 65536ULL;
        constexpr uint64_t KIND_ADD = 2654435761ULL % KIND_MOD;
        constexpr uint64_t KIND_INIT = 1013904223ULL % KIND_MOD;
        constexpr uint64_t QTY_ADD = 2654435761ULL % 1000ULL;
        constexpr uint64_t QTY_INIT = 1013904223ULL % 1000ULL;
        constexpr uint64_t SYM_MASK = (1ULL << 19) - 1ULL;
        constexpr uint64_t SYM_ADD = 2246822519ULL & SYM_MASK;
        constexpr uint64_t SYM_INIT = 37ULL & SYM_MASK;
        constexpr uint64_t LVL_MASK = (1ULL << 24) - 1ULL;
        constexpr uint64_t LVL_ADD = 1103515245ULL & LVL_MASK;
        constexpr uint64_t LVL_INIT = 12345ULL & LVL_MASK;
        constexpr uint64_t ACCT_MOD = static_cast<uint64_t>(USERS) * 65536ULL;
        constexpr uint64_t ACCT_ADD = 3266489917ULL % ACCT_MOD;

        uint64_t s_kind = KIND_INIT;
        uint64_t s_qty = QTY_INIT;
        uint64_t s_sym = SYM_INIT;
        uint64_t s_level = LVL_INIT;
        uint64_t s_acct = 17ULL;

        for (uint64_t i = 0; i < n; ++i) {
            const uint64_t kind = s_kind >> 16;
            const uint32_t sym = static_cast<uint32_t>(s_sym >> 16);
            const uint32_t side = static_cast<uint32_t>(i & 1ULL);
            const uint32_t qty = static_cast<uint32_t>(1ULL + s_qty);
            const uint32_t level = static_cast<uint32_t>(s_level >> 16);
            const uint32_t acct = static_cast<uint32_t>(s_acct >> 16);
            const uint64_t symside = static_cast<uint64_t>(sym) * 2ULL + side;
            const int32_t oi = static_cast<int32_t>(i);

            if (kind < 55) {
                // NEW_LIMIT
                const uint64_t price = price_of(sym, level);
                if (side == 0) {
                    const uint64_t gross = static_cast<uint64_t>(qty) * price;
                    const uint64_t req = gross + gross / FEE_DIV;
                    if (cash[acct] < static_cast<int64_t>(req)) {
                        reject(5);
                    } else {
                        cash[acct] -= static_cast<int64_t>(req);
                        cash_hold[acct] += static_cast<int64_t>(req);
                        ohold[i] = req;
                        ometa[i] = encode_meta(sym, side, level, acct);
                        oqty[i] = qty;
                        ++accepted;
                        h = mix(h, 2);
                        h = mix(h, i);
                        h = mix(h, price);
                        h = mix(h, static_cast<uint64_t>(qty));
                        h = mix(h, static_cast<uint64_t>(acct));
                        h = mix(h, symside);
                        const uint32_t rem = match_order(oi, sym, side, acct,
                                                         static_cast<int32_t>(level), qty);
                        if (rem > 0) rest_order(oi, sym, side, level, rem);
                        else release_hold(oi);
                    }
                } else {
                    const uint32_t pidx = acct * SYMBOLS + sym;
                    if (pos[pidx] < static_cast<int64_t>(qty)) {
                        reject(5);
                    } else {
                        pos[pidx] -= static_cast<int64_t>(qty);
                        pos_hold[pidx] += static_cast<int64_t>(qty);
                        ohold[i] = 0;
                        ometa[i] = encode_meta(sym, side, level, acct);
                        oqty[i] = qty;
                        ++accepted;
                        h = mix(h, 2);
                        h = mix(h, i);
                        h = mix(h, price);
                        h = mix(h, static_cast<uint64_t>(qty));
                        h = mix(h, static_cast<uint64_t>(acct));
                        h = mix(h, symside);
                        const uint32_t rem = match_order(oi, sym, side, acct,
                                                         static_cast<int32_t>(level), qty);
                        if (rem > 0) rest_order(oi, sym, side, level, rem);
                        else release_hold(oi);
                    }
                }
            } else if (kind < 65) {
                // MARKET
                if (side == 0) {
                    const uint64_t maxp = price_of(sym, LEVELS - 1);
                    const uint64_t gross = static_cast<uint64_t>(qty) * maxp;
                    const uint64_t req = gross + gross / FEE_DIV;
                    if (cash[acct] < static_cast<int64_t>(req)) {
                        reject(5);
                    } else {
                        cash[acct] -= static_cast<int64_t>(req);
                        cash_hold[acct] += static_cast<int64_t>(req);
                        ohold[i] = req;
                        ometa[i] = encode_meta(sym, side, level, acct);
                        oqty[i] = qty;
                        ++accepted;
                        h = mix(h, 3);
                        h = mix(h, i);
                        h = mix(h, static_cast<uint64_t>(qty));
                        h = mix(h, symside);
                        const uint32_t rem = match_order(oi, sym, side, acct,
                                                         static_cast<int32_t>(LEVELS), qty);
                        if (rem > 0) {
                            h = mix(h, 9);
                            h = mix(h, i);
                            h = mix(h, static_cast<uint64_t>(rem));
                        }
                        release_hold(oi);
                    }
                } else {
                    const uint32_t pidx = acct * SYMBOLS + sym;
                    if (pos[pidx] < static_cast<int64_t>(qty)) {
                        reject(5);
                    } else {
                        pos[pidx] -= static_cast<int64_t>(qty);
                        pos_hold[pidx] += static_cast<int64_t>(qty);
                        ohold[i] = 0;
                        ometa[i] = encode_meta(sym, side, level, acct);
                        oqty[i] = qty;
                        ++accepted;
                        h = mix(h, 3);
                        h = mix(h, i);
                        h = mix(h, static_cast<uint64_t>(qty));
                        h = mix(h, symside);
                        const uint32_t rem = match_order(oi, sym, side, acct, -1, qty);
                        if (rem > 0) {
                            h = mix(h, 9);
                            h = mix(h, i);
                            h = mix(h, static_cast<uint64_t>(rem));
                        }
                        release_hold(oi);
                    }
                }
            } else if (kind < 80) {
                // CANCEL
                const int64_t target = gen_target(i);
                if (target < 0 || oactive[static_cast<uint32_t>(target)] == 0) {
                    reject(2);
                } else {
                    const int32_t t = static_cast<int32_t>(target);
                    const uint32_t oldq = oqty[t];
                    const uint32_t tmeta = ometa[t];
                    const uint32_t tsym = tmeta & 7U;
                    const uint32_t tlevel = (tmeta >> 4) & 255U;
                    const uint64_t olp = price_of(tsym, tlevel);
                    release_hold(t);
                    remove_book(t);
                    ++cancelled;
                    h = mix(h, 6);
                    h = mix(h, static_cast<uint64_t>(t));
                    h = mix(h, static_cast<uint64_t>(oldq));
                    h = mix(h, olp);
                }
            } else if (kind < 90) {
                // REPLACE
                const int64_t target = gen_target(i);
                if (target < 0 || oactive[static_cast<uint32_t>(target)] == 0) {
                    reject(3);
                } else {
                    const int32_t t = static_cast<int32_t>(target);
                    const uint32_t tmeta = ometa[t];
                    const uint32_t tsym = tmeta & 7U;
                    const uint32_t tside = (tmeta >> 3) & 1U;
                    const uint32_t tacct = tmeta >> 12;
                    const uint32_t oldq = oqty[t];
                    const uint64_t oldhold = (tside == 0) ? ohold[t] : 0ULL;
                    const uint64_t newp = price_of(tsym, level);
                    const uint64_t gross = static_cast<uint64_t>(qty) * newp;
                    const uint64_t req = gross + gross / FEE_DIV;
                    bool ok = true;
                    if (tside == 0) {
                        if (cash[tacct] + static_cast<int64_t>(oldhold) <
                            static_cast<int64_t>(req)) {
                            ok = false;
                        }
                    } else {
                        const uint32_t pidx = tacct * SYMBOLS + tsym;
                        if (pos[pidx] + static_cast<int64_t>(oldq) <
                            static_cast<int64_t>(qty)) {
                            ok = false;
                        }
                    }
                    if (!ok) {
                        reject(4);
                    } else {
                        release_hold(t);
                        remove_book(t);
                        if (tside == 0) {
                            cash[tacct] -= static_cast<int64_t>(req);
                            cash_hold[tacct] += static_cast<int64_t>(req);
                            ohold[t] = req;
                        } else {
                            const uint32_t pidx = tacct * SYMBOLS + tsym;
                            pos[pidx] -= static_cast<int64_t>(qty);
                            pos_hold[pidx] += static_cast<int64_t>(qty);
                            ohold[t] = 0;
                        }
                        ometa[t] = encode_meta(tsym, tside, level, tacct);
                        oqty[t] = qty;
                        ++replaced;
                        h = mix(h, 5);
                        h = mix(h, static_cast<uint64_t>(t));
                        h = mix(h, newp);
                        h = mix(h, static_cast<uint64_t>(qty));
                        const uint32_t rem = match_order(t, tsym, tside, tacct,
                                                         static_cast<int32_t>(level), qty);
                        if (rem > 0) rest_order(t, tsym, tside, level, rem);
                        else release_hold(t);
                    }
                }
            } else if (kind < 95) {
                // IOC_LIMIT
                const uint64_t price = price_of(sym, level);
                if (side == 0) {
                    const uint64_t gross = static_cast<uint64_t>(qty) * price;
                    const uint64_t req = gross + gross / FEE_DIV;
                    if (cash[acct] < static_cast<int64_t>(req)) {
                        reject(5);
                    } else {
                        cash[acct] -= static_cast<int64_t>(req);
                        cash_hold[acct] += static_cast<int64_t>(req);
                        ohold[i] = req;
                        ometa[i] = encode_meta(sym, side, level, acct);
                        oqty[i] = qty;
                        ++accepted;
                        h = mix(h, 4);
                        h = mix(h, i);
                        h = mix(h, price);
                        h = mix(h, static_cast<uint64_t>(qty));
                        h = mix(h, static_cast<uint64_t>(acct));
                        h = mix(h, symside);
                        const uint32_t rem = match_order(oi, sym, side, acct,
                                                         static_cast<int32_t>(level), qty);
                        if (rem > 0) {
                            h = mix(h, 9);
                            h = mix(h, i);
                            h = mix(h, static_cast<uint64_t>(rem));
                        }
                        release_hold(oi);
                    }
                } else {
                    const uint32_t pidx = acct * SYMBOLS + sym;
                    if (pos[pidx] < static_cast<int64_t>(qty)) {
                        reject(5);
                    } else {
                        pos[pidx] -= static_cast<int64_t>(qty);
                        pos_hold[pidx] += static_cast<int64_t>(qty);
                        ohold[i] = 0;
                        ometa[i] = encode_meta(sym, side, level, acct);
                        oqty[i] = qty;
                        ++accepted;
                        h = mix(h, 4);
                        h = mix(h, i);
                        h = mix(h, price);
                        h = mix(h, static_cast<uint64_t>(qty));
                        h = mix(h, static_cast<uint64_t>(acct));
                        h = mix(h, symside);
                        const uint32_t rem = match_order(oi, sym, side, acct,
                                                         static_cast<int32_t>(level), qty);
                        if (rem > 0) {
                            h = mix(h, 9);
                            h = mix(h, i);
                            h = mix(h, static_cast<uint64_t>(rem));
                        }
                        release_hold(oi);
                    }
                }
            } else {
                // INVALID_NEW
                reject(1);
            }

            step_mod(s_kind, KIND_ADD, KIND_MOD);
            s_qty += QTY_ADD;
            if (s_qty >= 1000ULL) s_qty -= 1000ULL;
            s_sym = (s_sym + SYM_ADD) & SYM_MASK;
            s_level = (s_level + LVL_ADD) & LVL_MASK;
            step_mod(s_acct, ACCT_ADD, ACCT_MOD);

            md = mix(md, static_cast<uint64_t>(sym) + 1ULL);
            md = mix(md, static_cast<uint64_t>(best_bid[sym] + 1));
            md = mix(md, static_cast<uint64_t>(best_ask[sym]));
        }

        uint64_t ledger = H0;
        for (uint32_t a = 0; a < ACCOUNTS; ++a) {
            ledger = mix(ledger, static_cast<uint64_t>(cash[a]));
            ledger = mix(ledger, static_cast<uint64_t>(cash_hold[a]));
            const uint32_t base = a * SYMBOLS;
            for (uint32_t s = 0; s < SYMBOLS; ++s) {
                ledger = mix(ledger, static_cast<uint64_t>(pos[base + s]));
                ledger = mix(ledger, static_cast<uint64_t>(pos_hold[base + s]));
            }
        }
        uint64_t book = H0;
        for (uint64_t j = 0; j < n; ++j) {
            if (oactive[j]) {
                book = mix(book, j);
                book = mix(book, static_cast<uint64_t>(ometa[j]));
                book = mix(book, static_cast<uint64_t>(oqty[j]));
                book = mix(book, ohold[j]);
            }
        }
        ledger_result = ledger;
        book_result = book;

    }
};

bool parse_u64(const char* s, uint64_t& out) {
    if (!s || !*s) return false;
    char* end = nullptr;
    errno = 0;
    unsigned long long v = std::strtoull(s, &end, 10);
    if (errno != 0 || !end || *end != '\0') return false;
    out = static_cast<uint64_t>(v);
    return true;
}

} // namespace

int main(int argc, char** argv) {
    uint64_t n = 1000000ULL;
    if (argc >= 2) {
        if (std::strcmp(argv[1], "atomic") != 0) {
            std::fprintf(stderr, "unknown command: %s\n", argv[1]);
            return 2;
        }
        if (argc >= 3 && !parse_u64(argv[2], n)) {
            std::fprintf(stderr, "invalid N: %s\n", argv[2]);
            return 2;
        }
    }
    AtomicEngine eng;
    const auto start = std::chrono::steady_clock::now();
    eng.run(n);
    const auto elapsed = std::chrono::steady_clock::now() - start;
    const auto kernel_ns = static_cast<uint64_t>(
        std::chrono::duration_cast<std::chrono::nanoseconds>(elapsed).count());
    std::printf("{\"op\":\"atomic\",\"messages\":%" PRIu64
                ",\"accepted\":%" PRIu64 ",\"rejected\":%" PRIu64
                ",\"fills\":%" PRIu64 ",\"cancelled\":%" PRIu64
                ",\"replaced\":%" PRIu64 ",\"stp\":%" PRIu64
                ",\"volume\":%" PRIu64 ",\"notional\":%" PRIu64
                ",\"fees\":%" PRIu64 ",\"md\":%" PRIu64
                ",\"ledger\":%" PRIu64 ",\"book\":%" PRIu64
                ",\"checksum\":%" PRIu64 ",\"work\":%" PRIu64
                ",\"kernel_ns\":%" PRIu64 "}\n",
                n, eng.accepted, eng.rejected, eng.fills, eng.cancelled,
                eng.replaced, eng.stp, eng.volume, eng.notional, eng.fees,
                eng.md, eng.ledger_result, eng.book_result, eng.h, n, kernel_ns);
    return 0;
}
