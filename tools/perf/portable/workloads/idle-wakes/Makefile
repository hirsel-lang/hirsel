all: server load

server: $(WORKLOAD)/hirsel/main.hirsel $(WORKLOAD)/hirsel/hirsel.hdata
	mkdir -p src
	cp $^ src/
	$(HIRSEL) lock src --offline --package-store $(STORE)
	$(HIRSEL) build src --release --frozen --package-store $(STORE) \
		--grant Args --grant Tasks --grant Clock --grant Stdout \
		--grant 'Net=Listen 127.0.0.1/32 0-65535' -o $@

load: $(WORKLOAD)/load.c $(WORKLOAD)/../../netload/net.h
	gcc -O3 -Wall -Wextra -Werror $< -o $@

abba: all
	@set -e; for mode in tasks tcp; do for n in 1000 10000 100000; do \
		for arm in A B B A A A A A; do ./load ./server $$mode $$arm $$n $(CPU); done; \
	done; done
