root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
release := https://github.com/duckdb/duckdb/releases/download/v1.4.3/libduckdb-linux-amd64.zip

.PHONY: check
check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c $(root)table.sha256
	./hirsel answers | cmp - $(root)answers.txt
	./peer answers hits.parquet | cmp - $(root)answers.txt

peer: $(root)peer.cpp duckdb/libduckdb.so
	g++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Wall -Wextra -Iduckdb $< -Lduckdb -lduckdb -Wl,-rpath,'$$ORIGIN/duckdb' -o $@

duckdb/libduckdb.so: $(root)duckdb.sha256
	curl -fsSL --retry 3 -o duckdb.zip $(release)
	sha256sum --quiet -c $<
	python3 -I -m zipfile -e duckdb.zip duckdb
	touch $@
