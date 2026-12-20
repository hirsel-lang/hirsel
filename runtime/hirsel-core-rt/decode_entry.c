// The program archive binds the table, object and companion archive by hash.
__attribute__((used)) static const unsigned char seal[8 + 3 * 32] = "HDWseal1";

typedef __UINT64_TYPE__ Word;
typedef unsigned char Status;
typedef void Component(const void *, void *);

__attribute__((visibility("hidden"))) extern Component hirsel_data_decode_component;
__attribute__((visibility("hidden"))) extern Status
__hirsel_decode_bound(void *, const void *, const void *, const Word *, void *,
                      Word, Component *);

Status hirsel_core_data_decode(void *cx, const void *witness, const void *bytes,
                               Word input, Word depth, Word nodes, Word collection,
                               Word decoded, Word comparison, Word diagnostics,
                               Word validation_steps, Word validation_bytes,
                               void *output, Word site) {
    const Word limits[] = {input, depth, nodes, collection, decoded, comparison,
                           diagnostics, validation_steps, validation_bytes};
    return __hirsel_decode_bound(cx, witness, bytes, limits, output, site,
                                 hirsel_data_decode_component);
}

#if defined(__linux__) || (defined(__APPLE__) && !__ENVIRONMENT_IPHONE_OS_VERSION_MIN_REQUIRED__)
__attribute__((visibility("hidden"))) extern void
__hirsel_settings_install(Component *const *);

__attribute__((visibility("hidden"))) void __hirsel_settings_bind(void) {
    static Component *const entry = hirsel_data_decode_component;
    __hirsel_settings_install(&entry);
}
#endif
