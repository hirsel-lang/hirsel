#include "bench.h"

static uint64_t state = 0x51554943;

static uint64_t splitmix64(void) {
  uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
  z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
  z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
  return z ^ (z >> 31);
}

static void fill(uint8_t *p, size_t n) {
  for (size_t i = 0; i < n; ++i) p[i] = splitmix64();
}

static void append(uint8_t *body, size_t *at, ngtcp2_frame *fr) {
  ngtcp2_ssize n = ngtcp2_pkt_encode_frame(body + *at, MAX_BODY - *at, fr);
  CHECK(n > 0);
  *at += (size_t)n;
}

static size_t payload(uint8_t *body, unsigned kind, size_t i) {
  size_t n = 0;
  uint8_t data[512];
  fill(data, sizeof data);
  ngtcp2_vec v = {data, 24 + splitmix64() % 300};
  int streams = kind == 1 || kind == 3;
  ngtcp2_frame fr = {.stream = {
    .type = streams ? NGTCP2_FRAME_STREAM : NGTCP2_FRAME_CRYPTO,
    .fin = streams && (i / 4) % 2, .stream_id = streams ? 4 * (i % 1024) : 0,
    .offset = (i % 19 == 0) ? 0 : (i * 37) % 262144, .datacnt = 1, .data = &v}};
  append(body, &n, &fr);
  if (kind != 1 && i % 3 == 0) {
    ngtcp2_ack_range gaps[] = {{2, 3}, {4, 5}, {8, 2}};
    fr = (ngtcp2_frame){.ack = {
      .type = (i / 4) % 2 ? NGTCP2_FRAME_ACK_ECN : NGTCP2_FRAME_ACK,
      .largest_ack = 100000 + i, .ack_delay = i % 4096,
      .ecn = {1 + i % 17, 2 + i % 13, i % 11},
      .first_ack_range = 7 + i % 32, .rangecnt = 3, .ranges = gaps}};
    append(body, &n, &fr);
  }
  if (streams) {
    fr = (ngtcp2_frame){.max_data = {NGTCP2_FRAME_MAX_DATA, i * UINT64_C(100003)}};
    append(body, &n, &fr);
    fr = (ngtcp2_frame){.max_stream_data = {NGTCP2_FRAME_MAX_STREAM_DATA,
                                           4 * (i % 1024), i * 1000}};
    append(body, &n, &fr);
    if (i % 5 == 0) {
      v.len = v.len / 2 + 1;
      fr = (ngtcp2_frame){.datagram = {.type = NGTCP2_FRAME_DATAGRAM_LEN,
                                       .datacnt = 1, .data = &v}};
      append(body, &n, &fr);
    }
  } else {
    fr = (ngtcp2_frame){.ping = {NGTCP2_FRAME_PING}};
    append(body, &n, &fr);
  }
  if (kind == 3) {
    switch (i % 3) {
    case 0:
      fr = (ngtcp2_frame){.new_connection_id = {
        .type = NGTCP2_FRAME_NEW_CONNECTION_ID, .seq = i, .retire_prior_to = i % 32}};
      fr.new_connection_id.cid.datalen = CID;
      fill(fr.new_connection_id.cid.data, CID);
      fill(fr.new_connection_id.token.data, 16);
      break;
    case 1:
      fr = (ngtcp2_frame){.path_challenge = {NGTCP2_FRAME_PATH_CHALLENGE}};
      fill(fr.path_challenge.data.data, 8);
      break;
    default:
      fr = (ngtcp2_frame){.path_response = {NGTCP2_FRAME_PATH_RESPONSE}};
      fill(fr.path_response.data.data, 8);
    }
    append(body, &n, &fr);
  }
  size_t target = 570 + splitmix64() % 340;
  CHECK(n < target);
  fr = (ngtcp2_frame){.padding = {NGTCP2_FRAME_PADDING, target - n}};
  append(body, &n, &fr);
  return n;
}

static void controls(FILE *f, const uint8_t *short_header, size_t size) {
  static const struct { size_t len; uint8_t data[8]; } cases[] = {
    {1, {0x01}}, {1, {0x10}}, {2, {0x10,0x40}}, {4, {0x10,0x80,1,2}},
    {8, {0x10,0xc0,1,2,3,4,5,6}}, {7, {2,3,0,1,1,2,0}},
    {1, {0x21}}, {4, {0x0a,0,5,1}}
  };
  uint8_t packet[32];
  CHECK(size + 8 <= sizeof packet);
  for (size_t j = 0; j < 8; j++) {
    memcpy(packet, short_header, size);
    if (j == 0) packet[0] &= ~0x40;
    memcpy(packet + size, cases[j].data, cases[j].len);
    block(f, packet, size + cases[j].len);
  }
}

int main(void) {
  FILE *wire = fopen("corpus.bin", "wb"), *frames = fopen("frame-batch.bin", "wb");
  FILE *bad = fopen("negative.bin", "wb");
  CHECK(wire && frames && bad);
  put32(wire, GROUPS);
  put32(frames, PACKETS);
  put32(bad, CONTROLS);
  size_t total = 0, bodies = 0;
  uint8_t types[] = {NGTCP2_PKT_INITIAL, NGTCP2_PKT_0RTT,
                     NGTCP2_PKT_HANDSHAKE, NGTCP2_PKT_1RTT};
  for (record = 0; record < GROUPS; record++) {
    uint8_t dg[4 * (MAX_BODY + 64)], body[MAX_BODY], token[16], id[CID];
    ngtcp2_cid dcid, scid;
    fill(id, CID);
    ngtcp2_cid_init(&dcid, id, CID);
    fill(id, CID);
    ngtcp2_cid_init(&scid, id, CID);
    fill(token, sizeof token);
    size_t at = 0;
    for (unsigned k = 0; k < 4; ++k) {
      size_t i = 4 * record + k;
      size_t n = payload(body, k, i);
      block(frames, body, n);
      bodies += n;
      ngtcp2_pkt_hd h;
      uint8_t flags = k == 3 && (record & 1) ? NGTCP2_PKT_FLAG_KEY_PHASE : 0;
      ngtcp2_pkt_hd_init(&h, flags, types[k], &dcid, &scid, i * 17,
                         1 + (record + k) % 4, 1);
      if (k == 0) { h.token = token; h.tokenlen = 8 * (record % 3); }
      h.len = h.pkt_numlen + n;
      ngtcp2_ssize z = k == 3 ? ngtcp2_pkt_encode_hd_short(dg + at, sizeof dg - at, &h)
                              : ngtcp2_pkt_encode_hd_long(dg + at, sizeof dg - at, &h);
      CHECK(z > 0 && at + z + n <= sizeof dg);
      if (k == 3 && record & 2) dg[at] |= 0x20;
      if (k == 3 && record < CONTROLS / 8) controls(bad, dg + at, z);
      at += z;
      memcpy(dg + at, body, n);
      at += n;
    }
    block(wire, dg, at);
    total += at;
  }
  CHECK(!fclose(wire) && !fclose(frames) && !fclose(bad));
  printf("packets=%d datagrams=%d wire=%zu frame_bytes=%zu controls=%d\n",
         PACKETS, GROUPS, total, bodies, CONTROLS);
}
