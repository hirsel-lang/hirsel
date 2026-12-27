#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint32_t state;
static uint32_t rng(void) {
  state ^= state << 13;
  state ^= state >> 17;
  state ^= state << 5;
  return state;
}
static void random3(int n, int m, uint32_t seed) {
  state = seed;
  printf("p cnf %d %d\n", n, m);
  for (int i = 0; i < m; i++) {
    int a = rng() % n + 1, b, c;
    do {
      b = rng() % n + 1;
    } while (a == b);
    do {
      c = rng() % n + 1;
    } while (a == c || b == c);
    unsigned signs = rng();
    printf("%d %d %d 0\n", signs & 1 ? -a : a, signs & 2 ? -b : b,
           signs & 4 ? -c : c);
  }
}
static bool conflict(int a, int b, int n, bool queens) {
  return a % n == b % n ||
         (queens &&
          (a / n == b / n || abs(a / n - b / n) == abs(a % n - b % n)));
}
static void board(int n, bool queens) {
  int rows = queens ? n : n + 1, vars = n * rows, m = rows;
  for (int i = 0; i < vars; i++)
    for (int j = 0; j < i; j++)
      m += conflict(i, j, n, queens);
  printf("p cnf %d %d\n", vars, m);
  for (int i = 0; i < rows; i++) {
    for (int j = 0; j < n; j++)
      printf("%d ", i * n + j + 1);
    puts("0");
  }
  for (int i = 0; i < vars; i++)
    for (int j = 0; j < i; j++)
      if (conflict(i, j, n, queens))
        printf("-%d -%d 0\n", i + 1, j + 1);
}
static int verify(const char *file) {
  FILE *f = fopen(file, "r");
  int n, m, v;
  char verdict[12];
  unsigned long ns, conflicts, starts;
  if (!f || fscanf(f, "p cnf %d %d", &n, &m) != 2 ||
      scanf("%11s %lu %lu %lu", verdict, &ns, &conflicts, &starts) != 4 || !ns)
    return 1;
  if (!strcmp(verdict, "UNSAT"))
    return scanf("%d", &v) != 1 || v != 0;
  if (strcmp(verdict, "SAT"))
    return 1;
  int values[n + 1];
  for (int i = 1; i <= n; i++) {
    if (scanf("%d", &v) != 1 || (v != i && v != -i))
      return 1;
    values[i] = v;
  }
  if (scanf("%d", &v) != 1 || v)
    return 1;
  for (int i = 0; i < m; i++) {
    bool ok = false;
    do {
      if (fscanf(f, "%d", &v) != 1 || v < -n || v > n)
        return 1;
      if (v && values[abs(v)] == v)
        ok = true;
    } while (v);
    if (!ok)
      return 1;
  }
  return fscanf(f, "%d", &v) != EOF;
}
int main(int argc, char **argv) {
  if (argc == 3 && !strcmp(argv[1], "verify"))
    return verify(argv[2]);
  if (argc != 2)
    return 1;
  if (!strcmp(argv[1], "random-a"))
    random3(180, 768, 4127);
  else if (!strcmp(argv[1], "random-b"))
    random3(180, 768, 19876);
  else if (!strcmp(argv[1], "pigeon"))
    board(7, false);
  else if (!strcmp(argv[1], "queens"))
    board(16, true);
  else
    return 1;
}
