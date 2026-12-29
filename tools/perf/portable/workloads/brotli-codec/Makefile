SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := db24a98aed38a16de78cc05ca15cdd8dc2a0d92d
cache := $(HOME)/.cache/hirsel-bench-peers/brotli-codec
CC ?= cc
CFLAGS := -O3 -DNDEBUG -march=x86-64-v3

.PHONY: all binaries inputs verify
all: binaries verify

binaries: peer corpus

peer: $(root)peer.c
	@set -euo pipefail; \
	mkdir -p "$(cache)"; \
	if [[ -f "$(cache)/rev.txt" && -f "$(cache)/peer-source.c" && -f "$(cache)/binaries.sha256" ]] && \
	    [[ "$$(cat "$(cache)/rev.txt")" = "$(rev)" ]] && \
	    cmp -s "$(root)peer.c" "$(cache)/peer-source.c" && \
	    (cd "$(cache)" && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" ./peer; \
	else \
	    build_dir="$(cache)"; \
	    if [[ ! -d "$$build_dir/upstream/.git" ]]; then git init -q "$$build_dir/upstream"; fi; \
	    (cd "$$build_dir/upstream" && \
	        if ! git cat-file -e $(rev) 2>/dev/null; then \
	            git fetch -q --depth=1 https://github.com/google/brotli.git $(rev); \
	        fi && \
	        git checkout -q --detach $(rev) && \
	        test "$$(git rev-parse HEAD)" = "$(rev)"); \
	    rm -rf "$$build_dir/obj"; \
	    mkdir -p "$$build_dir/obj/common" "$$build_dir/obj/dec" "$$build_dir/obj/enc"; \
	    inc="-I$$build_dir/upstream/c/include"; \
	    for grp in common dec enc; do \
	        objs=(); \
	        for f in "$$build_dir/upstream/c/$$grp"/*.c; do \
	            base=$$(basename "$$f" .c); \
	            obj="$$build_dir/obj/$$grp/$$base.o"; \
	            $(CC) $(CFLAGS) $$inc -c "$$f" -o "$$obj"; \
	            objs+=("$$obj"); \
	        done; \
	        ar rcs "$$build_dir/libbrotli$$grp.a" "$${objs[@]}"; \
	    done; \
	    $(CC) $(CFLAGS) -Wall -Wextra -Werror $$inc "$(root)peer.c" \
	        "$$build_dir/libbrotlienc.a" "$$build_dir/libbrotlidec.a" "$$build_dir/libbrotlicommon.a" \
	        -lm -o "$$build_dir/peer"; \
	    cp "$(root)peer.c" "$$build_dir/peer-source.c"; \
	    printf '%s\n' "$(rev)" > "$$build_dir/rev.txt"; \
	    (cd "$$build_dir" && sha256sum peer > binaries.sha256); \
	    cp "$$build_dir/peer" ./peer; \
	fi

corpus: $(root)corpus.c
	$(CC) -O2 -Wall -Wextra -Werror $< -o $@

inputs: binaries
	@set -euo pipefail; \
	./corpus .; \
	./peer encode-file web.bin 1 web.q1.br; \
	./peer encode-file web.bin 4 web.q4.br; \
	./peer encode-file web.bin 6 web.q6.br; \
	./peer encode-file json.bin 6 json.q6.br; \
	./peer encode-file source.bin 6 source.q6.br; \
	./peer encode-file binary.bin 6 binary.q6.br; \
	sha256sum --quiet -c "$(root)corpus.sha256"

verify: inputs
	@set -euo pipefail; \
	for spec in "web.q1.br:web.bin" "web.q4.br:web.bin" "web.q6.br:web.bin" \
	            "json.q6.br:json.bin" "source.q6.br:source.bin" "binary.q6.br:binary.bin"; do \
	    br="$${spec%%:*}"; raw="$${spec##*:}"; \
	    ./hirsel decode-check "$$br" "$$raw"; \
	    ./peer decode-check "$$br" "$$raw"; \
	done; \
	for spec in "web:1" "web:4" "web:6" "json:1" "json:4" "json:6" "source:4" "binary:4"; do \
	    prof="$${spec%%:*}"; q="$${spec##*:}"; \
	    ./hirsel encode-file "$$prof.bin" "$$q" "$$prof.q$$q.ours.br"; \
	    ./peer decode-check "$$prof.q$$q.ours.br" "$$prof.bin"; \
	    ./hirsel decode-check "$$prof.q$$q.ours.br" "$$prof.bin"; \
	    if [[ ! -f "$$prof.q$$q.br" ]]; then \
	        ./peer encode-file "$$prof.bin" "$$q" "$$prof.q$$q.peer_tmp.br"; \
	        p_sz=$$(stat -c%s "$$prof.q$$q.peer_tmp.br"); \
	        rm -f "$$prof.q$$q.peer_tmp.br"; \
	    else \
	        p_sz=$$(stat -c%s "$$prof.q$$q.br"); \
	    fi; \
	    o_sz=$$(stat -c%s "$$prof.q$$q.ours.br"); \
	    if (( o_sz * 100 > p_sz * 103 )); then \
	        echo "size bound exceeded on $$prof q$$q: ours=$$o_sz peer=$$p_sz" >&2; \
	        exit 1; \
	    fi; \
	    rm -f "$$prof.q$$q.ours.br"; \
	done; \
	head -c 65536 web.q6.br > bad-trunc.br; \
	cp web.q6.br bad-trail.br; printf '\x00' >> bad-trail.br; \
	cp web.q6.br bad-flip.br; printf '\xde\xad\xbe\xef' | dd of=bad-flip.br bs=1 seek=32 count=4 conv=notrunc status=none; \
	printf '\x20\x00\x30abc\x03' > bad-pad.br; \
	printf '\x91\x01\x03' > bad-lgwin.br; \
	for bf in bad-trunc.br bad-trail.br bad-flip.br bad-pad.br bad-lgwin.br; do \
	    ./hirsel check-refuse "$$bf"; \
	    ./peer check-refuse "$$bf"; \
	done; \
	rm -f bad-trunc.br bad-trail.br bad-flip.br bad-pad.br bad-lgwin.br
