/* Frozen XML 1.0 corpus for xml-pull-dom.
 *
 *   corpus DIR   writes s3.arc, svg.arc, feed.arc and negative.arc
 *
 * An archive is a little-endian u64 document count, one u64 length per document, then the
 * documents. The documents of the first three archives add up to 16 MiB. */
#include <inttypes.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { MIB = 1 << 20, MAX_DOCS = 4096 };

static uint64_t state = UINT64_C(0x584d4c31);

static uint64_t next(void) {
  uint64_t z = (state += UINT64_C(0x9e3779b97f4a7c15));
  z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
  z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
  return z ^ (z >> 31);
}

static unsigned pick(unsigned n) { return (unsigned)(next() % n); }

typedef struct {
  char* data;
  size_t len, cap, start, docs;
  uint64_t sizes[MAX_DOCS];
} Archive;

static void die(const char* why) {
  fprintf(stderr, "corpus: %s\n", why);
  exit(1);
}

static void append(Archive* a, const char* data, size_t n) {
  if (a->len + n > a->cap) die("archive is full");
  memcpy(a->data + a->len, data, n);
  a->len += n;
}

static void put(Archive* a, const char* text) { append(a, text, strlen(text)); }

__attribute__((format(printf, 2, 3))) static void putf(Archive* a, const char* format, ...) {
  char line[1024];
  va_list args;
  va_start(args, format);
  int n = vsnprintf(line, sizeof line, format, args);
  va_end(args);
  if (n < 0 || (size_t)n >= sizeof line) die("line is too long");
  append(a, line, (size_t)n);
}

static void hex(Archive* a, unsigned digits) {
  while (digits--) append(a, &"0123456789abcdef"[pick(16)], 1);
}

static void finish_doc(Archive* a) {
  if (a->docs == MAX_DOCS) die("too many documents");
  a->sizes[a->docs++] = a->len - a->start;
  a->start = a->len;
}

/* The last document of a profile ends in a comment that fills its size exactly. */
static void fill(Archive* a, size_t size) {
  if (a->len + 7 > size) die("no room for the last comment");
  put(a, "<!--");
  while (a->len + 3 < size) append(a, a->len % 64 ? "." : "\n", 1);
  put(a, "-->");
}

static Archive archive(size_t cap) {
  Archive a = {0};
  a.data = malloc(cap);
  a.cap = cap;
  if (!a.data) die("out of memory");
  return a;
}

static void save(Archive* a, const char* dir, const char* name) {
  char path[4096];
  snprintf(path, sizeof path, "%s/%s", dir, name);
  FILE* f = fopen(path, "wb");
  uint64_t count = a->docs;
  if (!f || fwrite(&count, 8, 1, f) != 1 || fwrite(a->sizes, 8, a->docs, f) != a->docs ||
      fwrite(a->data, 1, a->len, f) != a->len || fclose(f) != 0) {
    perror(path);
    exit(1);
  }
  free(a->data);
}

static const char* const WORDS[] = {
    "archive", "ledger", "quarterly", "render", "signal", "harbor", "copper", "meadow",
    "invoice", "sample", "window", "gradient", "winter", "northern", "protocol", "ordinary",
    "the", "of", "and", "with", "between", "under", "a", "to",
    "caf\xc3\xa9", "na\xc3\xafve", "\xe6\x9d\xb1\xe4\xba\xac", "\xd0\xbc\xd0\xb8\xd1\x80",
    "stra\303\237e", "\xf0\x9f\x8c\x8d", "measure", "return"};

static const char* word(void) { return WORDS[pick(32)]; }
static const char* plain_word(void) { return WORDS[pick(24)]; }

/* Prose with a share of references. */
static void prose(Archive* a, unsigned words) {
  static const char* const references[] = {"&amp;", "&lt;", "&gt;", "&quot;", "&apos;",
                                           "&#8217;", "&#x2014;", "&#160;", "&#x1F600;", "&#38;"};
  for (unsigned i = 0; i < words; i++) {
    if (i) put(a, pick(14) ? " " : "\n        ");
    if (pick(16) == 0) put(a, references[pick(10)]);
    put(a, word());
    if (pick(12) == 0) put(a, pick(2) ? "," : ".");
  }
}

/* ListObjectsV2 responses, written as S3 does: one line and no spaces between elements. */
static void s3(Archive* a, size_t size) {
  while (a->len < size) {
    char bucket[64];
    {
      unsigned v2 = pick(1000);
      const char* v1 = plain_word();
      const char* v0 = plain_word();
      snprintf(bucket, sizeof bucket, "%s-%s-%u", v0, v1, v2);
    }
    putf(a,
         "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
         "<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><Name>%s</Name>"
         "<Prefix>data/</Prefix><NextContinuationToken>1",
         bucket);
    hex(a, 64);
    put(a, "==</NextContinuationToken><KeyCount>1000</KeyCount><MaxKeys>1000</MaxKeys>"
           "<IsTruncated>true</IsTruncated>");
    int last = 0;
    for (unsigned key = 0; key < 1000; key++) {
      if (size - a->len < 1024) {
        last = 1;
        break;
      }
      {
        const char* v2 = plain_word();
        unsigned v1 = 1 + pick(12);
        unsigned v0 = 20 + pick(7);
        putf(a, "<Contents><Key>data/year=20%02u/month=%02u/%s", v0, v1,
             v2);
      }
      if (pick(20) == 0) put(a, pick(2) ? " &amp; " : "/\xc3\xa9t\xc3\xa9 ");
      put(a, "/part-");
      hex(a, 24);
      {
        unsigned v4 = pick(60);
        unsigned v3 = pick(60);
        unsigned v2 = pick(24);
        unsigned v1 = 1 + pick(28);
        unsigned v0 = 1 + pick(12);
        putf(a, ".parquet</Key><LastModified>2026-%02u-%02uT%02u:%02u:%02u.000Z</LastModified>",
             v0, v1, v2, v3, v4);
      }
      put(a, "<ETag>&quot;");
      hex(a, 32);
      if (pick(4) == 0) putf(a, "-%u", 1 + pick(400));
      {
        const char* v1 = pick(5) ? "STANDARD" : "INTELLIGENT_TIERING";
        unsigned v0 = 4 + pick(27);
        putf(a, "&quot;</ETag><Size>%u</Size><StorageClass>%s</StorageClass></Contents>",
             pick(1u << v0), v1);
      }
    }
    put(a, "</ListBucketResult>");
    if (last) fill(a, size);
    finish_doc(a);
  }
}

static void number(Archive* a) {
  unsigned v1 = pick(100);
  unsigned v0 = pick(2048);
  putf(a, "%u.%02u", v0, v1);
}

static void path_data(Archive* a) {
  put(a, "M");
  number(a);
  put(a, ",");
  number(a);
  for (unsigned i = 1 + pick(12); i; i--) {
    if (pick(3)) {
      put(a, " C");
      for (unsigned j = 0; j < 6; j++) {
        if (j) put(a, j % 2 ? "," : " ");
        number(a);
      }
    } else {
      put(a, " L");
      number(a);
      put(a, ",");
      number(a);
    }
  }
  put(a, " Z");
}

static void indent(Archive* a, unsigned depth) {
  put(a, "\n");
  while (depth--) put(a, "  ");
}

static void shape(Archive* a, unsigned depth, unsigned* id) {
  static const char* const fills[] = {"none", "#1f77b4", "#ff7f0e", "url(#fade)", "currentColor"};
  indent(a, depth);
  (*id)++;
  switch (pick(6)) {
    case 0:
      putf(a, "<rect id=\"r%u\" class=\"node %s\" x=\"", *id, plain_word());
      number(a);
      put(a, "\" y=\"");
      number(a);
      {
        const char* v2 = fills[pick(5)];
        unsigned v1 = pick(400);
        unsigned v0 = pick(400);
        putf(a, "\" width=\"%u\" height=\"%u\" rx=\"4\" fill=\"%s\" stroke=\"#333\" "
                "stroke-width=\"1.5\"/>",
             v0, v1, v2);
      }
      break;
    case 1:
      putf(a, "<circle id='c%u' cx='", *id);
      number(a);
      put(a, "' cy='");
      number(a);
      {
        unsigned v2 = 1 + pick(9);
        const char* v1 = fills[pick(5)];
        unsigned v0 = 1 + pick(90);
        putf(a, "' r='%u' fill='%s' opacity='0.%u'/>", v0, v1, v2);
      }
      break;
    case 2:
      putf(a, "<use id=\"u%u\" xlink:href=\"#r%u\" transform=\"translate(", *id, 1 + pick(*id));
      number(a);
      put(a, " ");
      number(a);
      putf(a, ") rotate(%u)\"/>", pick(360));
      break;
    case 3:
      putf(a, "<text id=\"t%u\" x=\"", *id);
      number(a);
      put(a, "\" y=\"");
      number(a);
      putf(a, "\" font-family=\"Inter, &quot;Helvetica Neue&quot;, sans-serif\" "
              "font-size=\"%u\" xml:space=\"preserve\">", 8 + pick(24));
      prose(a, 1 + pick(4));
      put(a, "</text>");
      break;
    default:
      putf(a, "<path id=\"p%u\" class=\"edge\" d=\"", *id);
      path_data(a);
      {
        unsigned v2 = 1 + pick(6);
        unsigned v1 = pick(1 << 24);
        const char* v0 = fills[pick(5)];
        putf(a, "\" style=\"fill:%s;stroke:#%06x;stroke-width:%u;stroke-linejoin:round\"/>",
             v0, v1, v2);
      }
  }
}

/* Attribute-heavy scenes of nested groups. */
static void svg(Archive* a, size_t size) {
  while (a->len < size) {
    size_t begin = a->len, target = 131072 + pick(262144);
    int last = size - begin < target + 131072;
    size_t end = last ? size : begin + target;
    unsigned id = 0, depth = 1;
    put(a, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<!-- Scene of ");
    put(a, plain_word());
    put(a, " -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" "
           "xmlns:xlink=\"http://www.w3.org/1999/xlink\" version=\"1.1\" width=\"2048\" "
           "height=\"2048\" viewBox=\"0 0 2048 2048\">\n  <defs>\n    <linearGradient id=\"fade\">\n"
           "      <stop offset=\"0%\" stop-color=\"#fff\"/>\n      <stop offset=\"100%\" "
           "stop-color=\"#000\"/>\n    </linearGradient>\n  </defs>");
    while (end - a->len > 4096) {
      unsigned step = pick(12);
      if (step == 0 && depth < 24) {
        indent(a, depth);
        {
          const char* v2 = plain_word();
          unsigned v1 = pick(100);
          unsigned v0 = pick(100);
          putf(a, "<g id=\"g%u\" transform=\"matrix(1 0 0 1 %u %u)\" class=\"layer\n %s\">", ++id,
               v0, v1, v2);
        }
        depth++;
      } else if (step == 1 && depth > 1) {
        indent(a, --depth);
        put(a, "</g>");
      } else if (step == 2 && pick(4) == 0) {
        indent(a, depth);
        {
          const char* v1 = word();
          const char* v0 = word();
          putf(a, "<!-- %s %s -->", v0, v1);
        }
      } else {
        shape(a, depth, &id);
      }
    }
    while (depth > 1) {
      indent(a, --depth);
      put(a, "</g>");
    }
    put(a, "\n</svg>\n");
    if (last) fill(a, size);
    finish_doc(a);
  }
}

static void markup(Archive* a, unsigned depth) {
  static const char* const tags[] = {"div", "p", "blockquote", "ul", "li", "em", "strong", "span"};
  const char* tag = tags[pick(8)];
  putf(a, "<xhtml:%s", tag);
  if (pick(3) == 0) putf(a, " class=\"%s\"", plain_word());
  if (pick(8) == 0) {
    const char* v1 = word();
    const char* v0 = word();
    putf(a, " title='%s &amp; %s'", v0, v1);
  }
  put(a, ">");
  prose(a, 2 + pick(24));
  if (depth && pick(10)) markup(a, depth - 1);
  if (pick(3) == 0) put(a, "<xhtml:br/>");
  if (pick(2)) prose(a, 1 + pick(12));
  putf(a, "</xhtml:%s>", tag);
}

/* Atom and RSS documents whose entries hold nested XHTML, CDATA, comments and instructions. */
static void feed(Archive* a, size_t size) {
  while (a->len < size) {
    size_t begin = a->len, target = 65536 + pick(262144);
    int last = size - begin < target + 131072, atom = pick(2);
    size_t end = last ? size : begin + target;
    unsigned n = 0;
    put(a, "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
           "<?xml-stylesheet type=\"text/xsl\" href=\"/feed.xsl\"?>\n");
    put(a, atom ? "<feed xmlns=\"http://www.w3.org/2005/Atom\"" : "<rss version=\"2.0\"");
    put(a, " xmlns:dc=\"http://purl.org/dc/elements/1.1/\" "
           "xmlns:content=\"http://purl.org/rss/1.0/modules/content/\" "
           "xmlns:xhtml=\"http://www.w3.org/1999/xhtml\" "
           "xmlns:media=\"http://search.yahoo.com/mrss/\">");
    if (!atom) put(a, "\n  <channel>");
    put(a, "\n  <title>");
    prose(a, 4);
    put(a, "</title>");
    while (end - a->len > 16384) {
      const char* item = atom ? "entry" : "item";
      n++;
      if (pick(6) == 0) {
        const char* v1 = word();
        const char* v0 = word();
        putf(a, "\n  <!-- %s: %s\n       %s -->", item, v0, v1);
      }
      if (pick(9) == 0) {
        unsigned v1 = pick(3600);
        const char* v0 = plain_word();
        putf(a, "\n  <?cache key=\"%s\" ttl=\"%u\"?>", v0, v1);
      }
      putf(a, "\n  <%s>\n    <title>", item);
      prose(a, 3 + pick(9));
      put(a, "</title>");
      if (atom) {
        {
          unsigned v1 = 1 + pick(28);
          unsigned v0 = 1 + pick(12);
          putf(a, "\n    <id>tag:example.org,2026:%u</id>\n    <link rel=\"alternate\" "
                  "href=\"https://example.org/p?id=%u&amp;ref=feed\"/>\n    <updated>"
                  "2026-%02u-%02uT08:00:00Z</updated>",
               n, n, v0, v1);
        }
      } else {
        putf(a, "\n    <guid isPermaLink=\"false\">%u</guid>\n    <link>"
                "https://example.org/p?id=%u&amp;ref=rss</link>\n    <pubDate>"
                "Tue, %02u Dec 2026 08:00:00 GMT</pubDate>",
             n, n, 1 + pick(28));
      }
      {
        const char* v1 = word();
        const char* v0 = word();
        putf(a, "\n    <dc:creator>%s %s</dc:creator>\n    <media:thumbnail "
                "url=\"https://cdn.example.org/%u.jpg\" width=\"320\" height=\"180\"/>",
             v0, v1, n);
      }
      if (pick(3) == 0) {
        put(a, "\n    <content:encoded><![CDATA[<p>");
        for (unsigned i = 4 + pick(8); i; i--) {
          {
            const char* v2 = word();
            const char* v1 = plain_word();
            const char* v0 = word();
            putf(a, "%s <a href=\"/%s?a=1&b=2\">%s</a> ]] ", v0, v1, v2);
          }
          for (unsigned j = pick(16); j; j--) putf(a, "%s ", word());
        }
        put(a, "</p>]]></content:encoded>");
      } else {
        put(a, atom ? "\n    <content type=\"xhtml\">" : "\n    <description>");
        markup(a, pick(8) ? pick(8) : 40);
        put(a, atom ? "</content>" : "</description>");
      }
      putf(a, "\n  </%s>", item);
    }
    put(a, atom ? "\n</feed>\n" : "\n  </channel>\n</rss>\n");
    if (last) fill(a, size);
    finish_doc(a);
  }
}

/* The first end tag from a position, past any CDATA section with markup of its own. */
static const char* end_tag(const char* doc, size_t from, size_t size) {
  for (const char* at = doc; (at = memchr(at, '<', size - (size_t)(at - doc)));) {
    if (strncmp(at, "<![CDATA[", 9) == 0) {
      at = strstr(at, "]]>");
      if (!at) die("a CDATA section has no end");
    } else if (at[1] == '/' && at >= doc + from) {
      return at;
    } else {
      at++;
    }
  }
  die("no end tag after the cut");
  return NULL;
}

/* Malformed for every XML 1.0 processor, and within what pugixml checks. */
static void negative(Archive* a, const Archive* const* sources) {
  static const char* const cases[] = {
      "",
      "   \n",
      "text only",
      "<!-- only a comment -->",
      "<a>",
      "</a>",
      "<a></b>",
      "<a><b></a></b>",
      "<a><b/></a",
      "<a/><b",
      "<a",
      "<a b",
      "<a b=",
      "<a b=c/>",
      "<a b=\"c/>",
      "<a b='c\"/>",
      "<a b\"c\"/>",
      "<a =\"c\"/>",
      "<a b=\"c\"d=\"e\"/>",
      "<a b=\"c\"/ >",
      "< a/>",
      "<1/>",
      "<a><></a>",
      "<a><!-- never closed</a>",
      "<a><!- x --></a>",
      "<a><![CDATA[never closed</a>",
      "<a><![CDAT[x]]></a>",
      "<a><?never closed</a>",
      "<a><? x?></a>",
      "<a><!WRONG></a>",
      "<a></a b>",
      "<a>x</a><b>",
  };
  for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
    put(a, cases[i]);
    finish_doc(a);
  }
  /* A document cut before its root ends, and one whose first end tag names another element. */
  for (unsigned i = 0; i < 48; i++) {
    const Archive* source = sources[i % 3];
    const char* doc = source->data;
    size_t size = source->sizes[0];
    size_t cut = 1024 + next() % 65536;
    if (cut >= size) die("the cut is outside the document");
    if (i < 24) {
      append(a, doc, cut);
    } else {
      const char* tag = end_tag(doc, cut, size);
      append(a, doc, (size_t)(tag - doc) + 2);
      put(a, "x");
      append(a, tag + 2, size - (size_t)(tag - doc) - 2);
    }
    finish_doc(a);
  }
}

int main(int argc, char** argv) {
  if (argc != 2) {
    fprintf(stderr, "usage: corpus DIR\n");
    return 2;
  }
  Archive list = archive(6 * MIB), scene = archive(5 * MIB), news = archive(5 * MIB);
  Archive bad = archive(16 * MIB);
  s3(&list, 6 * MIB);
  svg(&scene, 5 * MIB);
  feed(&news, 5 * MIB);
  negative(&bad, (const Archive* const[]){&list, &scene, &news});
  save(&list, argv[1], "s3.arc");
  save(&scene, argv[1], "svg.arc");
  save(&news, argv[1], "feed.arc");
  save(&bad, argv[1], "negative.arc");
  return 0;
}
