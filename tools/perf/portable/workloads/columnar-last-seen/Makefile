root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -std=c++20 -O3 -DNDEBUG -march=x86-64-v3 -I$(root)third_party
headers := $(root)third_party/ankerl/unordered_dense.h $(root)third_party/ankerl/stl.h

.PHONY: check
peer: $(root)peer.cpp $(root)trace.hpp $(headers) $(root)sources.sha256
	cd $(root) && sha256sum --quiet -c sources.sha256
	$(CXX) $(flags) $< -o $@

peer-memory: $(root)peer.cpp $(root)trace.hpp $(headers)
	$(CXX) $(flags) -DTRACK_ALLOCATIONS $< -o $@

oracle: $(root)oracle.cpp $(root)trace.hpp
	$(CXX) $(flags) $< -o $@

check: peer oracle hirsel
	./oracle
	sha256sum --quiet -c $(root)corpus.sha256
	set -e; for row in empty boundary replay scans lookup lookup-id update churn scans-scalar scans-wrap; do \
		for engine in packed pair; do ./peer check $$engine $$row >/dev/null; done; \
		for engine in packed intern map; do \
			if [ "$$engine/$$row" != map/lookup-id ]; then ./hirsel check $$engine $$row >/dev/null; fi; \
		done; \
	done
