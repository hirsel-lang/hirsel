src := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
jpeg := $(src)third_party/libjpeg-turbo
flags := -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER=gcc -DENABLE_SHARED=OFF -DWITH_TURBOJPEG=OFF -DWITH_TOOLS=OFF

.PHONY: all simd scalar
all: simd scalar
	./corpus
	@set -e; for image in *.jpg *.rgba; do \
		want=$$(./turbo "$$image" 1); \
		for engine in turbo-nosimd hirsel; do \
			got=$$(./$$engine "$$image" 1); \
			if [ "$$got" != "$$want" ]; then \
				echo "$$image $$engine SHA-256 $$got expected $$want" >&2; exit 1; \
			fi; \
		done; \
	done

simd:
	cmake -S "$(jpeg)" -B simd $(flags) -DWITH_SIMD=ON -DREQUIRE_SIMD=ON
	cmake --build simd --target jpeg-static -j4
	gcc -O3 -Isimd -I"$(jpeg)/src" "$(src)peer.c" simd/libjpeg.a -lcrypto -o turbo

scalar:
	cmake -S "$(jpeg)" -B scalar $(flags) -DWITH_SIMD=OFF
	cmake --build scalar --target jpeg-static -j4
	gcc -O3 -Iscalar -I"$(jpeg)/src" "$(src)peer.c" scalar/libjpeg.a -lcrypto -o turbo-nosimd
	gcc -O3 -Iscalar -I"$(jpeg)/src" "$(src)corpus.c" scalar/libjpeg.a -o corpus
