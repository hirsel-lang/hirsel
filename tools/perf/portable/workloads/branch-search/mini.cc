#include "minisat/core/Solver.h"
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <ctime>

static uint64_t now() {
  timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1000000000ULL + t.tv_nsec;
}
int main() {
  using namespace Minisat;
  int n, m;
  if (scanf("p cnf %d %d", &n, &m) != 2)
    return 1;
  Solver solver;
  for (int i = 0; i < n; i++)
    solver.newVar();
  vec<Lit> clause;
  for (int i = 0; i < m; i++) {
    clause.clear();
    int x;
    do {
      if (scanf("%d", &x) != 1 || abs(x) > n)
        return 1;
      if (x)
        clause.push(mkLit(abs(x) - 1, x < 0));
    } while (x);
    solver.addClause(clause);
  }
  uint64_t t = now();
  bool answer = solver.solve();
  uint64_t elapsed = now() - t;
  printf("%s %lu %lu %lu\n", answer ? "SAT" : "UNSAT", elapsed,
         solver.conflicts, solver.starts);
  if (answer)
    for (int i = 0; i < n; i++)
      printf("%d ", solver.modelValue(i) == l_True ? i + 1 : -i - 1);
  puts("0");
}
