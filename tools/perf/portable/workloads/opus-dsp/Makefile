root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
opus := $(root)third_party/opus
sources := celt/mdct.c celt/kiss_fft.c celt/celt.c celt/celt_lpc.c celt/pitch.c \
           celt/entcode.c celt/entdec.c celt/entenc.c celt/cwrs.c silk/resampler.c \
           silk/resampler_private_IIR_FIR.c silk/resampler_private_AR2.c \
           silk/resampler_private_down_FIR.c silk/resampler_private_up2_HQ.c silk/resampler_rom.c
flags := -Iinclude -Icelt -Isilk -DOPUS_BUILD -DVAR_ARRAYS -DHAVE_LRINTF -DHAVE_LRINT \
         -O3 -ffunction-sections -fdata-sections -Wl,--gc-sections
native := -DNATIVE -march=x86-64-v3 -DOPUS_X86_MAY_HAVE_SSE -DOPUS_X86_PRESUME_SSE \
          -DOPUS_X86_MAY_HAVE_AVX2 -DOPUS_X86_PRESUME_AVX2 celt/x86/pitch_sse.c celt/x86/pitch_avx.c

.PHONY: all scalar x86
all: scalar x86
	./opus-scalar generate corpus
	@set -e; for kernel in mdct pitch comb lpc silk pvq; do \
		./opus-scalar "$$kernel" corpus 0 "$$kernel.gold"; \
		./opus-x86 "$$kernel" corpus 1 "$$kernel.gold" >/dev/null; \
	done

scalar:
	cd "$(opus)" && gcc $(flags) -ffp-contract=off -fno-tree-vectorize "$(root)peer.c" $(sources) -lm -o "$(CURDIR)/opus-scalar"

x86:
	cd "$(opus)" && gcc $(flags) $(native) "$(root)peer.c" $(sources) -lm -o "$(CURDIR)/opus-x86"
