#include <pcre2.h>
#include <stdlib.h>

typedef struct {
    pcre2_code *code;
    pcre2_match_data *data;
} Pattern;

Pattern *prepare(const uint8_t *pat, size_t len, int jit, int start) {
    int error;
    size_t off;
    Pattern *p = malloc(sizeof(*p));
    p->code = pcre2_compile(pat, len, PCRE2_UTF | (start ? 0 : PCRE2_NO_START_OPTIMIZE),
                            &error, &off, NULL);
    if (!p->code || (jit && pcre2_jit_compile(p->code, PCRE2_JIT_COMPLETE)))
        abort();
    p->data = pcre2_match_data_create_from_pattern(p->code, NULL);
    return p;
}

const size_t *search(Pattern *p, const uint8_t *s, size_t len, size_t at,
                     size_t *slots) {
    int rc = pcre2_match(p->code, s, len, at, PCRE2_NO_UTF_CHECK, p->data, NULL);
    if (rc == PCRE2_ERROR_NOMATCH) return NULL;
    if (rc <= 0) abort();
    *slots = 2 * pcre2_get_ovector_count(p->data);
    return pcre2_get_ovector_pointer(p->data);
}

void release(Pattern *p) {
    pcre2_match_data_free(p->data);
    pcre2_code_free(p->code);
    free(p);
}
