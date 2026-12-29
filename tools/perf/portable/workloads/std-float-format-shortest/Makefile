root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
dragonbox_url := https://github.com/jk-jeon/dragonbox/archive/3053a74ac81099591a12a55341a203d9688fbb92.tar.gz

.PHONY: all check
all: peer

check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	./hirsel check | cmp - $(root)answers.hirsel.txt
	./peer check . | cmp - $(root)answers.peer.txt

peer: $(root)peer.cpp dragonbox-src/include/dragonbox/dragonbox.h dragonbox-src/include/dragonbox/dragonbox_to_chars.h dragonbox-src/source/dragonbox_to_chars.cpp
	c++ -std=c++17 -O3 -DNDEBUG -march=x86-64-v3 -Wall -Wextra -Idragonbox-src/include $(root)peer.cpp dragonbox-src/source/dragonbox_to_chars.cpp -o $@

dragonbox-src/include/dragonbox/dragonbox.h: dragonbox.tar.gz
	rm -rf dragonbox-src && mkdir -p dragonbox-src
	tar -xzf dragonbox.tar.gz -C dragonbox-src --strip-components=1
	touch $@

dragonbox.tar.gz: $(root)dragonbox.sha256
	curl -fsSL --retry 3 --retry-all-errors -o $@ $(dragonbox_url)
	sha256sum --quiet -c $<
