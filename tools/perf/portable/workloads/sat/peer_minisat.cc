// Runs the vendored MiniSat core solver on one instance and reports the work it did, in the same
// form as the Hirsel driver. Parsing, the state digest and the model check stay outside the timer.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <time.h>
#include <unistd.h>

#include <vector>

#include "minisat/core/Solver.h"

using namespace Minisat;

static int perf_toggle(const char *ctl, const char *ack, const char *cmd) {
    int wfd = open(ctl, O_WRONLY);
    if (wfd < 0) return -1;
    size_t len = strlen(cmd);
    bool sent = write(wfd, cmd, len) == (ssize_t)len;
    if (close(wfd) != 0 || !sent) return -1;
    int rfd = open(ack, O_RDONLY);
    if (rfd < 0) return -1;
    char buf[5];
    size_t got = 0;
    while (got < sizeof buf) {
        ssize_t n = read(rfd, buf + got, sizeof buf - got);
        if (n <= 0) break;
        got += (size_t)n;
    }
    close(rfd);
    return got == sizeof buf && memcmp(buf, "ack\n\0", 5) == 0 ? 0 : -1;
}

static uint64_t now_ns() {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ull + (uint64_t)ts.tv_nsec;
}

struct Digest {
    uint64_t h;
    Digest() : h(0xcbf29ce484222325ull) {}
    void add(uint64_t w) {
        h = (h ^ w) * 0x9e3779b97f4a7c15ull;
        h ^= h >> 32;
    }
    void add_double(double d) {
        uint64_t w;
        memcpy(&w, &d, sizeof w);
        add(w);
    }
};

// Reads the solver's protected state, so that two searches agree only when every clause, watch
// list, activity and heap slot ended up the same and in the same order.
class Inspected : public Solver {
public:
    uint64_t state_digest() {
        Digest d;
        d.add(ca.size());
        d.add(ca.wasted());
        for (uint32_t i = 0; i < ca.size(); i++) d.add(*(const uint32_t *)ca.lea(i));
        d.add(clauses.size());
        for (int i = 0; i < clauses.size(); i++) d.add(clauses[i]);
        d.add(learnts.size());
        for (int i = 0; i < learnts.size(); i++) d.add(learnts[i]);
        d.add(trail.size());
        for (int i = 0; i < trail.size(); i++) d.add(toInt(trail[i]));
        for (int v = 0; v < nVars(); v++) {
            for (int s = 0; s < 2; s++) {
                const vec<Watcher> &ws = watches[mkLit(v, s)];
                d.add(ws.size());
                for (int i = 0; i < ws.size(); i++) {
                    d.add(ws[i].cref);
                    d.add(toInt(ws[i].blocker));
                }
            }
            d.add_double(activity[v]);
            d.add(polarity[v]);
        }
        d.add(order_heap.size());
        for (int i = 0; i < order_heap.size(); i++) d.add(order_heap[i]);
        d.add_double(var_inc);
        d.add_double(cla_inc);
        d.add_double(random_seed);
        return d.h;
    }
};

struct Formula {
    int vars;
    std::vector<int> lits;  // DIMACS literals, each clause closed by 0
};

static bool parse(const char *path, Formula &f) {
    FILE *in = fopen(path, "rb");
    if (!in) return false;
    int c;
    f.vars = 0;
    bool ok = true;
    while (ok && (c = getc(in)) != EOF) {
        if (c == '\n' || c == ' ') continue;
        if (c == 'c') {
            while ((c = getc(in)) != EOF && c != '\n') {}
        } else if (c == 'p') {
            int clauses;
            ok = fscanf(in, " cnf %d %d", &f.vars, &clauses) == 2;
        } else {
            int lit;
            ungetc(c, in);
            ok = fscanf(in, "%d", &lit) == 1;
            if (ok) f.lits.push_back(lit);
        }
    }
    fclose(in);
    return ok && f.vars > 0;
}

static bool solve(Inspected &s, const Formula &f, lbool &answer) {
    vec<Lit> lits;
    for (size_t i = 0; i < f.lits.size(); i++) {
        int l = f.lits[i];
        if (l == 0) {
            s.addClause_(lits);
            lits.clear();
            continue;
        }
        int v = abs(l) - 1;
        while (v >= s.nVars()) s.newVar();
        lits.push(mkLit(v, l < 0));
    }
    vec<Lit> none;
    answer = s.simplify() ? s.solveLimited(none) : l_False;
    return true;
}

static bool write_model(const char *path, const Inspected &s, bool sat) {
    FILE *out = fopen(path, "wb");
    if (!out) return false;
    if (sat) {
        for (int v = 0; v < s.nVars(); v++)
            fprintf(out, "%s%d ", s.model[v] == l_True ? "" : "-", v + 1);
        fprintf(out, "0\n");
    } else {
        fprintf(out, "UNSAT\n");
    }
    return fclose(out) == 0;
}

int main(int argc, char **argv) {
    const char *pos[4];
    int npos = 0;
    const char *ctl = NULL, *ack = NULL;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--perf-fifo")) {
            if (i + 2 >= argc) return 2;
            ctl = argv[i + 1];
            ack = argv[i + 2];
            i += 2;
        } else if (npos < 4) {
            pos[npos++] = argv[i];
        } else {
            return 2;
        }
    }
    if (npos < 2) return 2;
    int rounds = atoi(pos[1]);
    Formula f;
    if (rounds < 1 || !parse(pos[0], f)) return 1;
    struct stat st;
    bool gated = ctl && stat(ctl, &st) == 0 && stat(ack, &st) == 0;

    uint64_t starts = 0, conflicts = 0, decisions = 0, propagations = 0;
    uint64_t learnt_lits = 0, max_lits = 0, removed = 0;
    lbool answer = l_Undef;
    Inspected *last = NULL;
    if (gated && perf_toggle(ctl, ack, "enable\n") != 0) return 1;
    uint64_t start = now_ns();
    for (int r = 0; r < rounds; r++) {
        delete last;
        last = new Inspected;
        solve(*last, f, answer);
        starts += last->starts;
        conflicts += last->conflicts;
        decisions += last->decisions;
        propagations += last->propagations;
        learnt_lits += last->tot_literals;
        max_lits += last->max_literals;
        removed += last->removed_clauses;
    }
    uint64_t ns = now_ns() - start;
    if (gated && perf_toggle(ctl, ack, "disable\n") != 0) return 1;

    uint64_t digest = last->state_digest();
    if (npos >= 3 && !write_model(pos[2], *last, answer == l_True)) return 1;
    printf("{\"answer\":\"%s\",\"rounds\":%d,\"restarts\":%llu,\"conflicts\":%llu,\"decisions\":%llu,"
           "\"propagations\":%llu,\"learnt_literals\":%llu,\"unminimized_literals\":%llu,"
           "\"removed_clauses\":%llu,\"live_learnts\":%d,\"state\":\"%016llx\",\"kernel_ns\":%llu}\n",
           answer == l_True ? "SAT" : answer == l_False ? "UNSAT" : "UNKNOWN", rounds,
           (unsigned long long)starts, (unsigned long long)conflicts,
           (unsigned long long)decisions, (unsigned long long)propagations,
           (unsigned long long)learnt_lits, (unsigned long long)max_lits,
           (unsigned long long)removed, last->nLearnts(),
           (unsigned long long)digest, (unsigned long long)ns);
    return 0;
}
