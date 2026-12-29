#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t rng_state = UINT64_C(0x50534c31);

static uint64_t next_u64(void) {
    uint64_t z = (rng_state += UINT64_C(0x9e3779b97f4a7c15));
    z = (z ^ (z >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)) * UINT64_C(0x94d049bb133111eb);
    return z ^ (z >> 31);
}

static size_t pick(size_t n) {
    return (size_t)(next_u64() % (uint64_t)n);
}

static void require(int ok, const char *why) {
    if (!ok) {
        fprintf(stderr, "corpus: %s\n", why);
        exit(1);
    }
}

static const char *LABELS[] = {
    "www", "api", "app", "cdn", "mail", "auth", "edge", "shop",
    "blog", "docs", "img", "static", "login", "portal", "media", "dev",
    "staging", "prod", "alpha", "beta", "node1", "node2", "srv01", "cache",
    "example", "acme", "contoso", "northwind", "fabrikam", "widgets", "rocket", "hirsel",
    "foo", "bar", "baz", "qux", "test", "demo", "client", "server",
    "us-east-1", "eu-west-2", "ap-south-1", "ingress", "proxy", "worker", "queue", "db01",
};
static const size_t N_LABELS = sizeof(LABELS) / sizeof(LABELS[0]);

static const char *PLAIN_SUFFIXES[] = {
    "com", "org", "net", "io", "de", "jp", "us", "fr", "nl", "ch", "se", "au",
    "xyz", "dev", "app", "cloud", "tech", "example", "invalid", "biz",
    "co.uk", "org.uk", "gov.uk", "ac.uk", "com.au", "gov.au", "edu.au",
    "co.jp", "ac.jp", "ne.jp", "or.jp", "go.jp", "kyoto.jp", "ide.kyoto.jp",
    "com.br", "edu.br", "gov.br", "org.br", "com.cn", "net.cn", "org.cn",
    "uk.com", "eu.com", "us.com", "de.com", "jpn.com",
    "k12.ak.us", "k12.ca.us", "k12.ma.us", "pvt.k12.ma.us",
    "appspot.com", "github.io", "gitlab.io", "pages.dev", "workers.dev",
    "herokuapp.com", "cloudfront.net", "azurewebsites.net", "web.app",
    "s3.amazonaws.com", "s3.us-east-1.amazonaws.com", "s3.eu-west-1.amazonaws.com",
    "execute-api.us-east-1.amazonaws.com", "execute-api.eu-central-1.amazonaws.com",
    "blob.core.windows.net", "app.os.fedoraproject.org", "a.prod.fastly.net",
};
static const size_t N_PLAIN = sizeof(PLAIN_SUFFIXES) / sizeof(PLAIN_SUFFIXES[0]);

static const char *WILD_BASES[] = {
    "ck", "er", "fk", "jm", "mm", "np", "pg",
    "nom.br", "sch.uk",
    "kobe.jp", "kawasaki.jp", "kitakyushu.jp", "nagoya.jp", "sapporo.jp", "sendai.jp", "yokohama.jp",
    "0emm.com", "advisor.ws", "alces.network", "aivencloud.com", "awsapprunner.com",
    "compute.amazonaws.com", "compute-1.amazonaws.com", "compute.amazonaws.com.cn",
    "r.cloud.int.apple", "ap-south-1.r.cloud.int.apple",
    "us-east-1.r.cloud.int.apple", "eu-central-1.r.cloud.int.apple",
    "001.test.code-builder-stg.platform.salesforce.com",
};
static const size_t N_WILD = sizeof(WILD_BASES) / sizeof(WILD_BASES[0]);

static const char *EXCL_RULES[] = {
    "www.ck",
    "city.kawasaki.jp",
    "city.kitakyushu.jp",
    "city.kobe.jp",
    "city.nagoya.jp",
    "city.sapporo.jp",
    "city.sendai.jp",
    "city.yokohama.jp",
};
static const size_t N_EXCL = sizeof(EXCL_RULES) / sizeof(EXCL_RULES[0]);

static const char *IDN_UTF8_LABELS[] = {
    "食狮", "bücher", "münchen", "東京", "пример", "مثال", "उदाहरण",
    "café", "naïve", "über", "straße", "rêve", "kraków", "zürich",
    "shishi", "www", "api", "shop", "mail", "app",
};
static const size_t N_IDN_UTF8_LABELS = sizeof(IDN_UTF8_LABELS) / sizeof(IDN_UTF8_LABELS[0]);

static const char *IDN_UTF8_SUFFIXES[] = {
    "公司.cn", "网络.cn", "公司.hk", "教育.hk", "中国", "中國", "рф", "みんな",
    "संगठन", "موقع", "भारत", "გე", "ελ", "ไทย", "বাংলা",
    "香港", "台灣", "한국", "срб", "укр",
    "السعودية", "مصر", "ایران", "சிங்கப்பூர்", "இலங்கை",
    "com.cn", "de", "jp", "fr", "no", "se", "com", "org",
};
static const size_t N_IDN_UTF8_SUFFIXES = sizeof(IDN_UTF8_SUFFIXES) / sizeof(IDN_UTF8_SUFFIXES[0]);

static const char *IDN_ACE_LABELS[] = {
    "xn--85x722f", "xn--bcher-kva", "xn--mnchen-3ya", "xn--1lqs71d",
    "xn--e1afmkfd", "xn--mgbh0fb", "xn--p1b6ci4b4b3a", "xn--caf-dma",
    "xn--nave-6pa", "xn--ber-goa", "xn--strae-oqa", "xn--rve-bma",
    "shishi", "www", "api", "shop", "mail", "app",
};
static const size_t N_IDN_ACE_LABELS = sizeof(IDN_ACE_LABELS) / sizeof(IDN_ACE_LABELS[0]);

static const char *IDN_ACE_SUFFIXES[] = {
    "xn--55qx5d.cn", "xn--io0a7i.cn", "xn--55qx5d.hk", "xn--wcvs22d.hk", "xn--fiqs8s", "xn--fiqz9s",
    "xn--p1ai", "xn--q9jyb4c", "xn--i1b6b1a6a2e",
    "xn--4gbrim", "xn--h2brj9c", "xn--node", "xn--qxam",
    "xn--o3cw4h", "xn--54b7fta0cc", "xn--j6w193g", "xn--kprw13d",
    "xn--3e0b707e", "xn--90a3ac", "xn--j1amh", "xn--mgberp4a5d4ar",
    "xn--wgbh1c", "xn--mgba3a4f16a", "xn--clchc0ea0b2g2a9gcd", "xn--xkc2al3hye2a",
    "com.cn", "de", "jp", "fr", "no", "se", "com", "org",
};
static const size_t N_IDN_ACE_SUFFIXES = sizeof(IDN_ACE_SUFFIXES) / sizeof(IDN_ACE_SUFFIXES[0]);

static void write_mixed_case(FILE *f, const char *s) {
    for (size_t i = 0; s[i]; ++i) {
        unsigned char c = (unsigned char)s[i];
        if (c >= 'a' && c <= 'z' && (next_u64() & 1)) {
            c = (unsigned char)(c - ('a' - 'A'));
        }
        fputc((int)c, f);
    }
}

typedef struct {
    char *body;
    int kind; /* 0 = plain, 1 = wild, 2 = excl */
} psl_rule_t;

static psl_rule_t *load_psl_rules(const char *path, size_t *out_n) {
    FILE *f = fopen(path, "rb");
    require(f != NULL, "open public_suffix_list.dat");
    size_t cap = 16384, n = 0;
    psl_rule_t *rules = malloc(cap * sizeof(*rules));
    require(rules != NULL, "oom rules");
    char line[512];
    while (fgets(line, sizeof(line), f)) {
        size_t len = strlen(line);
        while (len > 0 && (line[len - 1] == '\n' || line[len - 1] == '\r' || line[len - 1] == ' ' || line[len - 1] == '\t'))
            line[--len] = '\0';
        char *p = line;
        while (*p == ' ' || *p == '\t') p++;
        if (!*p || (p[0] == '/' && p[1] == '/')) continue;
        int kind = 0;
        if (*p == '!') {
            kind = 2;
            p++;
        } else if (p[0] == '*' && p[1] == '.') {
            kind = 1;
            p += 2;
        }
        if (n == cap) {
            cap *= 2;
            rules = realloc(rules, cap * sizeof(*rules));
            require(rules != NULL, "oom rules grow");
        }
        rules[n].body = strdup(p);
        require(rules[n].body != NULL, "oom rule body");
        rules[n].kind = kind;
        n++;
    }
    fclose(f);
    *out_n = n;
    return rules;
}

enum { ROW_COUNT = 32768 };

int main(int argc, char **argv) {
    require(argc == 2, "usage: corpus <public_suffix_list.dat>");
    size_t n_rules = 0;
    psl_rule_t *rules = load_psl_rules(argv[1], &n_rules);
    require(n_rules == 10534, "unexpected PSL rule count");

    /* 1. plain.txt */
    {
        FILE *f = fopen("plain.txt", "wb");
        require(f != NULL, "plain.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            const char *suf = PLAIN_SUFFIXES[pick(N_PLAIN)];
            int extra = 1 + (int)pick(3); /* 1..3 labels before suffix */
            for (int j = 0; j < extra; ++j) {
                fprintf(f, "%s.", LABELS[pick(N_LABELS)]);
            }
            fprintf(f, "%s%s\n", suf, (pick(10) == 0) ? "." : "");
        }
        fclose(f);
    }

    /* 2. capitals.txt */
    {
        FILE *f = fopen("capitals.txt", "wb");
        require(f != NULL, "capitals.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            char buf[256];
            size_t pos = 0;
            const char *suf = PLAIN_SUFFIXES[pick(N_PLAIN)];
            int extra = 1 + (int)pick(3);
            for (int j = 0; j < extra; ++j) {
                const char *l = LABELS[pick(N_LABELS)];
                int w = snprintf(buf + pos, sizeof(buf) - pos, "%s.", l);
                require(w > 0 && pos + (size_t)w < sizeof(buf), "capitals overflow");
                pos += (size_t)w;
            }
            int w = snprintf(buf + pos, sizeof(buf) - pos, "%s%s", suf, (pick(10) == 0) ? "." : "");
            require(w > 0 && pos + (size_t)w < sizeof(buf), "capitals overflow 2");
            write_mixed_case(f, buf);
            fputc('\n', f);
        }
        fclose(f);
    }

    /* 3. deep.txt (6..10 labels total, <= 5 label suffix so eTLD+1 always within last 8 dots) */
    {
        FILE *f = fopen("deep.txt", "wb");
        require(f != NULL, "deep.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            const char *suf = PLAIN_SUFFIXES[pick(N_PLAIN)];
            int suf_labels = 1;
            for (const char *p = suf; *p; ++p) if (*p == '.') suf_labels++;
            int target_labels = 6 + (int)pick(5); /* 6..10 */
            int extra = target_labels - suf_labels;
            if (extra < 2) extra = 2;
            for (int j = 0; j < extra; ++j) {
                fprintf(f, "%s.", LABELS[pick(N_LABELS)]);
            }
            fprintf(f, "%s%s\n", suf, (pick(16) == 0) ? "." : "");
        }
        fclose(f);
    }

    /* 4. wild-excl.txt */
    {
        FILE *f = fopen("wild-excl.txt", "wb");
        require(f != NULL, "wild-excl.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            if (pick(3) == 0) {
                const char *ex = EXCL_RULES[pick(N_EXCL)];
                int extra = (int)pick(3); /* 0..2 labels before exception */
                for (int j = 0; j < extra; ++j) {
                    fprintf(f, "%s.", LABELS[pick(N_LABELS)]);
                }
                fprintf(f, "%s%s\n", ex, (pick(12) == 0) ? "." : "");
            } else {
                const char *wb = WILD_BASES[pick(N_WILD)];
                int extra = 2 + (int)pick(3); /* 2..4 labels: at least reg + wild */
                for (int j = 0; j < extra; ++j) {
                    fprintf(f, "%s.", LABELS[pick(N_LABELS)]);
                }
                fprintf(f, "%s\n", wb);
            }
        }
        fclose(f);
    }

    /* 5. idn-utf8.txt */
    {
        FILE *f = fopen("idn-utf8.txt", "wb");
        require(f != NULL, "idn-utf8.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            const char *suf = IDN_UTF8_SUFFIXES[pick(N_IDN_UTF8_SUFFIXES)];
            int extra = 1 + (int)pick(3);
            for (int j = 0; j < extra; ++j) {
                fprintf(f, "%s.", IDN_UTF8_LABELS[pick(N_IDN_UTF8_LABELS)]);
            }
            fprintf(f, "%s%s\n", suf, (pick(12) == 0) ? "." : "");
        }
        fclose(f);
    }

    /* 6. idn-punycode.txt */
    {
        FILE *f = fopen("idn-punycode.txt", "wb");
        require(f != NULL, "idn-punycode.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            const char *suf = IDN_ACE_SUFFIXES[pick(N_IDN_ACE_SUFFIXES)];
            int extra = 1 + (int)pick(3);
            for (int j = 0; j < extra; ++j) {
                fprintf(f, "%s.", IDN_ACE_LABELS[pick(N_IDN_ACE_LABELS)]);
            }
            fprintf(f, "%s%s\n", suf, (pick(12) == 0) ? "." : "");
        }
        fclose(f);
    }

    /* 7. unregistrable.txt (both Hirsel and libpsl return None/NULL) */
    {
        FILE *f = fopen("unregistrable.txt", "wb");
        require(f != NULL, "unregistrable.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            size_t kind = pick(6);
            if (kind == 0) {
                /* bare plain suffix */
                fprintf(f, "%s\n", PLAIN_SUFFIXES[pick(N_PLAIN)]);
            } else if (kind == 1) {
                /* single label (TLD or unlisted) */
                fprintf(f, "%s\n", LABELS[pick(N_LABELS)]);
            } else if (kind == 2) {
                /* wildcard-matched suffix: <lbl>.<wild_base> (avoiding exception labels) */
                const char *wb = WILD_BASES[pick(N_WILD)];
                const char *l = LABELS[pick(N_LABELS)];
                if (strcmp(l, "www") == 0) l = "node1";
                fprintf(f, "%s.%s\n", l, wb);
            } else if (kind == 3) {
                /* leading dot */
                const char *l = LABELS[pick(N_LABELS)];
                const char *suf = PLAIN_SUFFIXES[pick(N_PLAIN)];
                fprintf(f, ".%s.%s\n", l, suf);
            } else if (kind == 4) {
                /* bare IDN UTF-8 suffix */
                fprintf(f, "%s\n", IDN_UTF8_SUFFIXES[pick(N_IDN_UTF8_SUFFIXES)]);
            } else {
                /* bare IDN ACE suffix */
                fprintf(f, "%s\n", IDN_ACE_SUFFIXES[pick(N_IDN_ACE_SUFFIXES)]);
            }
        }
        fclose(f);
    }

    /* 8. random-cold.txt (shuffled uniformly across all 10,534 rules of the snapshot) */
    {
        size_t *order = malloc(ROW_COUNT * sizeof(size_t));
        require(order != NULL, "oom order");
        for (size_t i = 0; i < ROW_COUNT; ++i) order[i] = i % n_rules;
        for (size_t i = ROW_COUNT - 1; i > 0; --i) {
            size_t j = pick(i + 1);
            size_t tmp = order[i]; order[i] = order[j]; order[j] = tmp;
        }
        FILE *f = fopen("random-cold.txt", "wb");
        require(f != NULL, "random-cold.txt");
        for (size_t i = 0; i < ROW_COUNT; ++i) {
            const psl_rule_t *r = &rules[order[i]];
            if (r->kind == 0) {
                /* plain rule: 1 or 2 labels in front */
                if (pick(2) == 0) fprintf(f, "%s.", LABELS[pick(N_LABELS)]);
                fprintf(f, "%s.%s\n", LABELS[pick(N_LABELS)], r->body);
            } else if (r->kind == 1) {
                /* wildcard rule: always 2 labels in front (avoiding exception matches & bare base) */
                const char *l1 = LABELS[pick(N_LABELS)];
                const char *l2 = LABELS[pick(N_LABELS)];
                if (strcmp(l2, "www") == 0) l2 = "node1";
                fprintf(f, "%s.%s.%s\n", l1, l2, r->body);
            } else {
                /* exception rule: 0 or 1 label in front */
                if (pick(2) == 0) fprintf(f, "%s.", LABELS[pick(N_LABELS)]);
                fprintf(f, "%s\n", r->body);
            }
        }
        fclose(f);
        free(order);
    }

    /* 9. domain-bucket.txt (ASCII hostnames with wildcards, capitals, trailing dots, bare suffixes) */
    {
        FILE *f = fopen("domain-bucket.txt", "wb");
        require(f != NULL, "domain-bucket.txt");
        for (int i = 0; i < ROW_COUNT; ++i) {
            char buf[256];
            size_t pos = 0;
            int has_wild = (pick(3) == 0);
            int has_dot = (pick(3) == 0);
            int is_bare = (pick(10) == 0);
            int has_caps = (pick(2) == 0);
            if (has_wild) {
                memcpy(buf, "*.", 2);
                pos = 2;
            }
            const char *suf = PLAIN_SUFFIXES[pick(N_PLAIN)];
            if (!is_bare) {
                int extra = 1 + (int)pick(3);
                for (int j = 0; j < extra; ++j) {
                    int w = snprintf(buf + pos, sizeof(buf) - pos, "%s.", LABELS[pick(N_LABELS)]);
                    require(w > 0 && pos + (size_t)w < sizeof(buf), "bucket overflow");
                    pos += (size_t)w;
                }
            }
            int w = snprintf(buf + pos, sizeof(buf) - pos, "%s%s", suf, has_dot ? "." : "");
            require(w > 0 && pos + (size_t)w < sizeof(buf), "bucket overflow 2");
            if (has_caps) {
                write_mixed_case(f, buf);
            } else {
                fputs(buf, f);
            }
            fputc('\n', f);
        }
        fclose(f);
    }

    for (size_t i = 0; i < n_rules; ++i) free(rules[i].body);
    free(rules);
    return 0;
}
