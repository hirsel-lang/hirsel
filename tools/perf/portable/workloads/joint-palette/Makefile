root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
ozz := $(root)third_party/ozz
src := $(root)peer.cc $(ozz)/src/animation/runtime/local_to_model_job.cc \
	$(ozz)/src/animation/runtime/skeleton.cc $(ozz)/src/base/memory/allocator.cc
flags := -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -ffp-contract=off \
	-ffunction-sections -fdata-sections -Wl,--gc-sections -I$(ozz)/include
cases := rig-1 rig-64 small-1024 large-1

.PHONY: all
all: native
	cp "$(root)rig.pose" .
	./native generate
	@set -e; for c in $(cases); do \
		./native $${c%-*} $${c#*-} gold; ./native $${c%-*} $${c#*-} 1 >/dev/null; \
		if test -x ./hirsel; then ./hirsel $${c%-*} $${c#*-} 1; fi; \
	done

native: $(src)
	g++ $(flags) -mno-fma $(src) -o $@
	@if objdump -d $@ | grep -q 'vfn\?m'; then echo "fused arithmetic in $@" >&2; rm $@; exit 1; fi

native-fma: $(src)
	g++ $(flags) -DCONTEXT $(src) -o $@
