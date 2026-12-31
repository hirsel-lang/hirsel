root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/clickbench/inputs
duckdb := duckdb-shared-libs-linux-amd64.tar.gz
sql := https://raw.githubusercontent.com/ClickHouse/ClickBench/6a24dbfc49a683e588ee3603e7fd02dc91509a69/duckdb/queries.sql

.PHONY: check peer inputs
check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c "$(root)table.sha256"
	./hirsel answers >hirsel.answers
	cmp hirsel.answers "$(root)answers.txt"
	./peer answers hits.parquet queries.sql >duckdb.answers
	cmp duckdb.answers "$(root)answers.txt"

peer: inputs
	tar -xzf $(duckdb) duckdb.h libduckdb.so
	g++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Wall -Wextra -I. peer.cpp -L. -lduckdb -Wl,-rpath,'$$ORIGIN' -o $@

inputs:
	@set -eu; \
	mkdir -p "$(cache)"; \
	while read -r hash file; do \
		held="$(cache)/$$hash"; \
		if ! test -f "$$held"; then \
			case "$$file" in \
			peer.cpp) \
				rev=$$(awk -F '"' '/source: Git.*hirsel-lang\/benchmarks.*dir: Some\("clickbench"\)/ { print $$4 }' "$(root)hirsel.lock"); \
				test "$${#rev}" -eq 40 || { echo "missing ClickBench Git pin" >&2; exit 1; }; \
				url=https://raw.githubusercontent.com/hirsel-lang/benchmarks/$$rev/clickbench/peer.cpp ;; \
			queries.sql) url=$(sql) ;; \
			$(duckdb)) url=https://github.com/duckdb/duckdb/releases/download/v2.0.1/$(duckdb) ;; \
			*) exit 1 ;; \
			esac; \
			tmp=$$(mktemp "$(cache)/download.XXXXXXXX"); \
			trap 'rm -f -- "$$tmp"' EXIT; \
			curl -fsSL --retry 3 "$$url" -o "$$tmp"; \
			printf '%s  %s\n' "$$hash" "$$tmp" | sha256sum --quiet -c -; \
			mv "$$tmp" "$$held"; \
			trap - EXIT; \
		fi; \
		cp --reflink=auto "$$held" "$$file"; \
	done < "$(root)sources.sha256"
	sha256sum --quiet -c "$(root)sources.sha256"
