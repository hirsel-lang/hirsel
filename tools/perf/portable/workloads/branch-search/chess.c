#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
typedef uint64_t U;
typedef struct {
  U all, pawns, knights, diagonal, straight, king, rights;
} Side;
static const U A = 0x0101010101010101ULL, H = 0x8080808080808080ULL,
               edges = 0xff000000000000ffULL;
static Side position(const char *s, bool white) {
  Side p = {.rights = white ? 129ULL : 129ULL << 56};
  unsigned i = 0;
  for (; *s; s++) {
    if (*s == '/')
      continue;
    if (*s <= '8') {
      i += *s - '0';
      continue;
    }
    U b = 1ULL << (i++ ^ 56);
    if ((*s < 'a') != white)
      continue;
    p.all |= b;
    switch (*s & 223) {
    case 'P':
      p.pawns |= b;
      break;
    case 'N':
      p.knights |= b;
      break;
    case 'K':
      p.king = b;
      break;
    case 'R':
      p.straight |= b;
      break;
    case 'B':
      p.diagonal |= b;
      break;
    case 'Q':
      p.straight |= b;
      p.diagonal |= b;
      break;
    }
  }
  return p;
}
static U east(U b) { return (b & ~H) << 1; }
static U west(U b) { return (b & ~A) >> 1; }
static U adjacent(U b) {
  U h = east(b) | west(b);
  return h | ((b | h) << 8) | ((b | h) >> 8);
}
static U knight(U b) {
  U one = east(b) | west(b), two = east(east(b)) | west(west(b));
  return (one << 16) | (one >> 16) | (two << 8) | (two >> 8);
}
static U forward(U b, bool white) { return white ? b << 8 : b >> 8; }
static U straight(U b, U empty) {
  U n = b << 8, s = b >> 8, e = east(b), w = west(b);
  for (int i = 0; i < 6; i++) {
    n |= (n & empty) << 8;
    s |= (s & empty) >> 8;
    e |= east(e & empty);
    w |= west(w & empty);
  }
  return n | s | e | w;
}
static U diagonal(U b, U empty) {
  U ne = east(b) << 8, nw = west(b) << 8, se = east(b) >> 8, sw = west(b) >> 8;
  for (int i = 0; i < 6; i++) {
    ne |= east(ne & empty) << 8;
    nw |= west(nw & empty) << 8;
    se |= east(se & empty) >> 8;
    sw |= west(sw & empty) >> 8;
  }
  return ne | nw | se | sw;
}
static bool attacked(U k, Side them, U empty, bool white) {
  return (knight(k) & them.knights) || (adjacent(k) & them.king) ||
         (forward(east(k) | west(k), white) & them.pawns) ||
         (straight(k, empty) & them.straight) ||
         (diagonal(k, empty) & them.diagonal);
}
static Side remove_at(Side p, U b) {
  p.all &= ~b;
  p.pawns &= ~b;
  p.knights &= ~b;
  p.straight &= ~b;
  p.diagonal &= ~b;
  p.king &= ~b;
  p.rights &= ~b;
  return p;
}
static U perft(Side us, Side them, bool white, U ep, U depth) {
  if (!depth)
    return 1;
  U empty = ~(us.all | them.all), k = us.king;
  bool check = attacked(k, them, empty, white);
  U orth = straight(k, ~them.all), diag = diagonal(k, ~them.all);
  U sensitive = check ? us.all
                      : k | ((orth & them.straight) ? orth : 0) |
                            ((diag & them.diagonal) ? diag : 0),
    count = 0;
  for (U pieces = us.all; pieces; pieces &= pieces - 1) {
    U src = pieces & -pieces, moves = 0, dbl = 0, castle = 0;
    bool pawn = src & us.pawns;
    if (pawn) {
      U one = forward(src, white) & empty;
      dbl = forward(one & (white ? 0xff0000ULL : 0xff0000000000ULL), white) &
            empty;
      moves =
          one | dbl | (forward(east(src) | west(src), white) & (them.all | ep));
    } else if (src == k) {
      moves = adjacent(k);
      if (!check && us.rights) {
        if ((us.rights & (k << 3)) && (empty & (k * 6)) == k * 6 &&
            !attacked(k << 1, them, empty | k, white))
          castle = k << 2;
        if ((us.rights & (k >> 4)) &&
            (empty & ((k >> 3) * 7)) == (k >> 3) * 7 &&
            !attacked(k >> 1, them, empty | k, white))
          castle |= k >> 2;
        moves |= castle;
      }
    } else if (src & us.knights)
      moves = knight(src);
    else {
      if (src & us.straight)
        moves = straight(src, empty);
      if (src & us.diagonal)
        moves |= diagonal(src, empty);
    }
    moves &= ~us.all;
    if (depth == 1 && !(src & sensitive) &&
        (!pawn || !(moves & (ep | edges)))) {
      count += __builtin_popcountll(moves);
      continue;
    }
    for (; moves; moves &= moves - 1) {
      U dst = moves & -moves,
        cap = pawn && dst == ep ? forward(dst, !white) : dst, target = 0;
      Side opp = remove_at(them, cap), next = remove_at(us, src);
      next.all |= dst;
      if (pawn) {
        if (dst == dbl)
          target = forward(src, white);
        if (!(dst & edges))
          next.pawns |= dst;
      } else if (src == k) {
        next.king = dst;
        next.rights = 0;
        if (dst & castle) {
          U rook = dst > src ? (k << 3) | (k << 1) : (k >> 4) | (k >> 1);
          next.straight ^= rook;
          next.all ^= rook;
        }
      } else {
        if (src & us.knights)
          next.knights |= dst;
        if (src & us.diagonal)
          next.diagonal |= dst;
        if (src & us.straight)
          next.straight |= dst;
      }
      if (((src & sensitive) || cap != dst) &&
          attacked(next.king, opp, ~(next.all | opp.all), white))
        continue;
      if (pawn && (dst & edges)) {
        for (int kind = 0; kind < 4; kind++) {
          Side promoted = next;
          if (!kind)
            promoted.knights |= dst;
          if (kind & 1)
            promoted.straight |= dst;
          if (kind & 2)
            promoted.diagonal |= dst;
          count += perft(opp, promoted, !white, 0, depth - 1);
        }
      } else if (depth == 1)
        count++;
      else
        count += perft(opp, next, !white, target, depth - 1);
    }
  }
  return count;
}
static U now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1000000000ULL + t.tv_nsec;
}
int main(int argc, char **argv) {
  bool json = argc == 2 && !strcmp(argv[1], "json");
  U nodes = 0, cases = 0, ns = 0;
  const char *boards[] = {
      "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR",
      "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R"};
  for (int i = 0; i < 2; i++) {
    Side us = position(boards[i], true), them = position(boards[i], false);
    for (int d = 5 - i; d <= 6 - i; d++) {
      U start = now(), n = perft(us, them, true, 0, d), elapsed = now() - start;
      nodes += n, cases++, ns += elapsed;
      if (!json)
        printf("%s%d %lu %lu\n", i ? "kiwi" : "start", d, n, elapsed);
    }
  }
  if (json)
    printf("{\"nodes\":%lu,\"cases\":%lu,\"ns\":%lu}\n", nodes, cases, ns);
}
