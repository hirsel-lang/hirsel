#define _POSIX_C_SOURCE 200809L
#include "bench.h"
#include <time.h>
#include <unistd.h>

typedef ngtcp2_vec Buffer;
typedef struct { uint64_t operations, checksum; } Result;
typedef struct {
  ngtcp2_frame frame;
  union { ngtcp2_vec data; ngtcp2_ack_range gaps[3]; };
} Item;

static Buffer *load(const char *name, size_t count) {
  FILE *f = fopen(name, "rb");
  uint32_t n;
  CHECK(f && fread(&n, 4, 1, f) == 1 && n == count);
  Buffer *b = calloc(count, sizeof *b);
  CHECK(b);
  for (record = 0; record < count; record++) {
    CHECK(fread(&n, 4, 1, f) == 1 && n && n <= 8192);
    b[record] = (Buffer){malloc(n), n};
    CHECK(b[record].base && fread(b[record].base, 1, n, f) == n);
  }
  CHECK(fgetc(f) == EOF && !ferror(f) && !fclose(f));
  return b;
}

static void field(FILE *f, uint64_t n) {
  bytes(f, &n, sizeof n);
}

static void span(FILE *f, size_t at, size_t len) {
  field(f, at);
  field(f, len);
}

static void data(FILE *f, size_t at, const uint8_t *p, size_t n) {
  span(f, at, n);
  bytes(f, p, n);
}

static void header_fields(FILE *f, const ngtcp2_pkt_hd *h, uint8_t first,
                          size_t start, size_t body, size_t end, uint64_t pn, size_t width) {
  const int last = h->type == NGTCP2_PKT_1RTT;
  const size_t dcid = start + (last ? 1 : 6);
  const size_t scid = last ? start + 1 : dcid + h->dcid.datalen + 1;
  const size_t token = h->type == NGTCP2_PKT_INITIAL
    ? scid + h->scid.datalen + ngtcp2_put_uvarintlen(h->tokenlen) : start + 1;
  field(f, h->type);
  field(f, last ? 1 : h->version);
  field(f, first);
  span(f, start, end - start);
  data(f, dcid, h->dcid.data, h->dcid.datalen);
  data(f, scid, h->scid.data, h->scid.datalen);
  data(f, token, h->token, h->tokenlen);
  span(f, body, end - body);
  field(f, pn);
  field(f, width);
  span(f, start, body + width - start);
  span(f, body + width, end - body - width);
  field(f, last && (first & 0x20));
  field(f, last && (first & 4));
}

static Result headers(const Buffer *groups, FILE *fields, const Buffer *frames) {
  Result r = {0};
  for (size_t i = 0; i < GROUPS; i++) {
    const uint8_t *p = groups[i].base;
    size_t n = groups[i].len, at = 0;
    ngtcp2_cid first_id;
    while (at < n) {
      ngtcp2_pkt_hd h;
      uint8_t first = p[at];
      int long_form = first & 0x80;
      ngtcp2_ssize z = long_form ? ngtcp2_pkt_decode_hd_long(&h, p + at, n - at)
                                 : ngtcp2_pkt_decode_hd_short(&h, p + at, n - at, CID);
      CHECK(z > 0 && !(h.flags & NGTCP2_PKT_FLAG_FIXED_BIT_CLEAR));
      if (!at) first_id = h.dcid;
      else CHECK(ngtcp2_cid_eq(&first_id, &h.dcid));
      size_t body = at + z, width = 1 + (first & 3);
      size_t end = long_form ? body + h.len : n;
      CHECK(end <= n && body + width <= end);
      uint64_t pn = ngtcp2_get_pkt_num(p + body, width);
      if (fields) {
        record = r.operations;
        CHECK(record < PACKETS && frames[record].len == end - body - width);
        CHECK(!memcmp(p + body + width, frames[record].base, frames[record].len));
        header_fields(fields, &h, first, at, body, end, pn, width);
      }
      r.operations++;
      r.checksum += pn + first + end - body - width;
      at = end;
    }
  }
  return r;
}

static int ack(const ngtcp2_frame *fr) {
  return fr->hd.type == NGTCP2_FRAME_ACK || fr->hd.type == NGTCP2_FRAME_ACK_ECN;
}

static void frame_fields(FILE *f, const ngtcp2_frame *fr, const uint8_t *base,
                         size_t at, size_t n) {
  field(f, fr->hd.type);
  switch (fr->hd.type) {
  case NGTCP2_FRAME_PADDING: field(f, fr->padding.len); break;
  case NGTCP2_FRAME_PING: break;
  case NGTCP2_FRAME_ACK:
  case NGTCP2_FRAME_ACK_ECN: {
    const ngtcp2_ack *a = &fr->ack;
    field(f, a->ack_delay);
    field(f, a->rangecnt + 1);
    uint64_t high = a->largest_ack, low = high - a->first_ack_range;
    field(f, low);
    field(f, high);
    for (size_t i = 0; i < a->rangecnt; i++) {
      high = low - a->ranges[i].gap - 2;
      low = high - a->ranges[i].len;
      field(f, low);
      field(f, high);
    }
    if (a->type == NGTCP2_FRAME_ACK_ECN) {
      field(f, a->ecn.ect0);
      field(f, a->ecn.ect1);
      field(f, a->ecn.ce);
    }
    break;
  }
  case NGTCP2_FRAME_STREAM:
  case NGTCP2_FRAME_CRYPTO: {
    const ngtcp2_stream *s = &fr->stream;
    if (s->type == NGTCP2_FRAME_STREAM) {
      field(f, s->stream_id);
      field(f, !!s->fin);
      field(f, !!(s->flags & NGTCP2_STREAM_LEN_BIT));
    }
    field(f, s->offset);
    CHECK(s->datacnt == 1);
    data(f, s->data->base - base, s->data->base, s->data->len);
    break;
  }
  case NGTCP2_FRAME_MAX_DATA: field(f, fr->max_data.max_data); break;
  case NGTCP2_FRAME_MAX_STREAM_DATA:
    field(f, fr->max_stream_data.stream_id);
    field(f, fr->max_stream_data.max_stream_data);
    break;
  case NGTCP2_FRAME_NEW_CONNECTION_ID: {
    const ngtcp2_new_connection_id *id = &fr->new_connection_id;
    field(f, id->seq);
    field(f, id->retire_prior_to);
    data(f, at + n - 16 - id->cid.datalen, id->cid.data, id->cid.datalen);
    data(f, at + n - 16, id->token.data, 16);
    break;
  }
  case NGTCP2_FRAME_PATH_CHALLENGE: data(f, at + 1, fr->path_challenge.data.data, 8); break;
  case NGTCP2_FRAME_PATH_RESPONSE: data(f, at + 1, fr->path_response.data.data, 8); break;
  case NGTCP2_FRAME_DATAGRAM_LEN:
    CHECK(fr->datagram.datacnt == 1);
    data(f, fr->datagram.data->base - base, fr->datagram.data->base, fr->datagram.data->len);
    break;
  default: CHECK(0);
  }
}

static void keep(Item *item, const ngtcp2_frame *fr) {
  item->frame = *fr;
  if (ack(fr)) {
    CHECK(fr->ack.rangecnt == 3);
    memcpy(item->gaps, fr->ack.ranges, sizeof item->gaps);
    item->frame.ack.ranges = item->gaps;
  } else if (fr->hd.type == NGTCP2_FRAME_STREAM || fr->hd.type == NGTCP2_FRAME_CRYPTO) {
    CHECK(fr->stream.datacnt == 1);
    item->data = *fr->stream.data;
    item->frame.stream.data = &item->data;
  } else if (fr->hd.type == NGTCP2_FRAME_DATAGRAM_LEN) {
    CHECK(fr->datagram.datacnt == 1);
    item->data = *fr->datagram.data;
    item->frame.datagram.data = &item->data;
  }
}

static uint64_t consume(const ngtcp2_frame *fr) {
  switch (fr->hd.type) {
  case NGTCP2_FRAME_PADDING: return fr->padding.len;
  case NGTCP2_FRAME_PING: return 1;
  case NGTCP2_FRAME_STREAM:
  case NGTCP2_FRAME_CRYPTO: return fr->stream.offset + fr->stream.data->len;
  case NGTCP2_FRAME_ACK:
  case NGTCP2_FRAME_ACK_ECN: {
    const ngtcp2_ack *a = &fr->ack;
    uint64_t high = a->largest_ack, low = high - a->first_ack_range;
    uint64_t sum = low + high + a->ack_delay;
    for (size_t i = 0; i < a->rangecnt; i++) {
      high = low - a->ranges[i].gap - 2;
      low = high - a->ranges[i].len;
      sum += low + high;
    }
    return sum;
  }
  case NGTCP2_FRAME_MAX_DATA: return fr->max_data.max_data;
  case NGTCP2_FRAME_MAX_STREAM_DATA: return fr->max_stream_data.max_stream_data;
  case NGTCP2_FRAME_NEW_CONNECTION_ID: return fr->new_connection_id.seq;
  case NGTCP2_FRAME_PATH_CHALLENGE:
  case NGTCP2_FRAME_PATH_RESPONSE: return 8;
  case NGTCP2_FRAME_DATAGRAM_LEN: return fr->datagram.data->len;
  default: CHECK(0);
  }
}

static Result decode(const Buffer *frames, FILE *fields, Item *items) {
  ngtcp2_frame_decoder reader;
  Result r = {0};
  for (size_t i = 0; i < PACKETS; i++) {
    Buffer b = frames[i];
    for (size_t at = 0; at < b.len;) {
      ngtcp2_frame fr;
      ngtcp2_ssize n = ngtcp2_frame_decoder_decode(&reader, &fr, b.base + at, b.len - at);
      CHECK(n > 0);
      if (ack(&fr)) CHECK(!ngtcp2_pkt_validate_ack(&fr.ack, 0));
      if (fields) frame_fields(fields, &fr, b.base, at, n);
      if (items) {
        CHECK(r.operations < 8 * PACKETS);
        keep(&items[r.operations], &fr);
      }
      r.checksum += consume(&fr);
      r.operations++;
      at += n;
    }
    if (fields) field(fields, UINT64_MAX);
  }
  return r;
}

static Result encode(Item *items, size_t count, Buffer out) {
  size_t used = 0;
  for (size_t i = 0; i < count; i++) {
    ngtcp2_ssize n = ngtcp2_pkt_encode_frame(out.base + used, out.len - used, &items[i].frame);
    CHECK(n > 0);
    used += n;
  }
  return (Result){count, used};
}

static uint8_t refusal(Buffer packet) {
  ngtcp2_pkt_hd h;
  ngtcp2_ssize z = ngtcp2_pkt_decode_hd_short(&h, packet.base, packet.len, CID);
  CHECK(z > 0);
  if (h.flags & NGTCP2_PKT_FLAG_FIXED_BIT_CLEAR) return 1;
  size_t at = z + 1 + (packet.base[0] & 3);
  CHECK(at < packet.len);
  ngtcp2_frame_decoder reader;
  ngtcp2_frame fr;
  ngtcp2_ssize n = ngtcp2_frame_decoder_decode(&reader, &fr, packet.base + at, packet.len - at);
  if (n == NGTCP2_ERR_FRAME_ENCODING) return 2;
  if (n > 0 && ack(&fr) && ngtcp2_pkt_validate_ack(&fr.ack, 0) == NGTCP2_ERR_ACK_FRAME) return 2;
  return 0;
}

static Result reject(const Buffer *bad, FILE *errors) {
  Result r = {0};
  for (size_t i = 0; i < CONTROLS; i++) {
    uint8_t code = refusal(bad[i]);
    if (errors) {
      CHECK(code == (i % 8 == 0 ? 1 : 2));
      bytes(errors, &code, 1);
    }
    r.operations++;
    r.checksum += code;
  }
  return r;
}

static uint64_t now(void) {
  struct timespec t;
  CHECK(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
  return t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

static void toggle(char **fifo, const char *command) {
  if (!fifo) return;
  FILE *ctl = fopen(fifo[0], "w");
  CHECK(ctl && fputs(command, ctl) >= 0 && !fclose(ctl));
  FILE *acknowledged = fopen(fifo[1], "r");
  char buf[5];
  CHECK(acknowledged && fread(buf, 1, 5, acknowledged) == 5 && !memcmp(buf, "ack\n", 5));
  CHECK(!fclose(acknowledged));
}

int main(int argc, char **argv) {
  CHECK(argc >= 2);
  const char *op = argv[1];
  if (!strcmp(op, "verify") || !strcmp(op, "cross")) {
    int cross = !strcmp(op, "cross");
    Buffer *frames = load(cross ? "hirsel-frames.bin" : "frame-batch.bin", PACKETS);
    FILE *fields = fopen(cross ? "cross-fields.bin" : "peer-fields.bin", "wb");
    CHECK(fields);
    Result h = headers(load("corpus.bin", GROUPS), fields, frames);
    Result d = decode(frames, fields, NULL);
    CHECK(h.operations == PACKETS && !fclose(fields));
    if (!cross) {
      FILE *errors = fopen("peer-errors.bin", "wb");
      CHECK(errors);
      Result r = reject(load("negative.bin", CONTROLS), errors);
      CHECK(!fclose(errors));
      printf("controls=%" PRIu64 " refusal_sum=%" PRIu64 "\n", r.operations, r.checksum);
    }
    printf("%s headers=%" PRIu64 " sum=%" PRIu64 " frames=%" PRIu64 " sum=%" PRIu64 "\n",
           op, h.operations, h.checksum, d.operations, d.checksum);
    return 0;
  }
  CHECK(argc == 4 || (argc == 7 && !strcmp(argv[4], "--perf-fifo")));
  CHECK(!chdir(argv[2]));
  size_t passes = strtoul(argv[3], NULL, 10);
  CHECK(passes > 0);
  char **fifo = argc == 7 ? argv + 5 : NULL;
  int hd = !strcmp(op, "header_decode"), enc = !strcmp(op, "frame_encode");
  int bad = !strcmp(op, "malformed_reject");
  CHECK(hd || enc || bad || !strcmp(op, "frame_decode"));
  Buffer *inputs = hd ? load("corpus.bin", GROUPS) :
                   bad ? load("negative.bin", CONTROLS) : load("frame-batch.bin", PACKETS);
  Buffer output = {0};
  Item *items = NULL;
  size_t count = 0;
  if (enc) {
    items = calloc(8 * PACKETS, sizeof *items);
    CHECK(items);
    count = decode(inputs, NULL, items).operations;
    for (size_t i = 0; i < PACKETS; i++) output.len += inputs[i].len;
    output.base = malloc(output.len);
    CHECK(output.base);
    memset(output.base, 0, output.len);
  }
  Result sum = {0};
  toggle(fifo, "enable\n");
  uint64_t start = now();
  for (size_t i = 0; i < passes; i++) {
    Result r = hd ? headers(inputs, NULL, NULL) : bad ? reject(inputs, NULL) :
               enc ? encode(items, count, output) : decode(inputs, NULL, NULL);
    sum.operations += r.operations;
    sum.checksum += r.checksum;
  }
  uint64_t ns = now() - start;
  toggle(fifo, "disable\n");
  if (enc) {
    CHECK(sum.checksum == passes * output.len);
    size_t at = 0;
    for (size_t i = 0; i < PACKETS; i++) {
      CHECK(!memcmp(output.base + at, inputs[i].base, inputs[i].len));
      at += inputs[i].len;
    }
  }
  printf("{\"operations\":%" PRIu64 ",\"checksum\":%" PRIu64 ",\"kernel_ns\":%" PRIu64 "}\n",
         sum.operations, sum.checksum, ns);
}
