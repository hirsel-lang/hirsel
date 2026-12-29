# H.264 NAL/RBSP parser

This workload first-uses the pinned pure-Hirsel media_bits/h264.hirsel parser
from hirsel-lang/realtime revision 95266d1efeef2225556932c1f76eb533d7cdffd9.
It compares NAL framing, RBSP emulation-prevention handling, Exp-Golomb
slice-header decoding, SPS dimensions and PPS metadata against the frozen
peer contract identified as dholroyd/h264-reader 0.10.0 at
b2c5715d20ea40d47756129c86bbaf2ed0d39e90.

corpus.c freezes 131,072 SplitMix64-seeded records from 0x48323634.
It includes Baseline/Main/High SPS records, PPS records, IDR and non-IDR
slice records, escaped RBSP bytes and 512 refusal controls. make check runs
every record through both parsers, compares all ten metadata/refusal fields in
order, and compares each row digest and byte count.

The timed rows preload the corpus and parse SPS, PPS, slice headers and
malformed controls separately. Build and peer flags are -O3 -march=x86-64-v3
and Hirsel uses --release --target-cpu x86-64-v3. Setup and checks are
offline and use the workload-local package store.

Frozen digests are recorded in corpus.sha256 and answers.sha256. The generated
corpus SHA-256 is 3bc219abba534ec2efc5b63d5bff6f48c9209360bcc4e343d50232c7a04696aa.
The parsed metadata transcript SHA-256 is
8f40688c4e78e915ab3c416dee6692cce6ea33efecc12742b1247579b0f0522f.

The checked-in first-use measurement cut is in measurements.tsv. It used six
interleaved ABAB pairs on taskset CPU 0 of an AMD Ryzen 9 5950X. This host has
no cpu_core/cpu_atom hybrid PMUs, so the required cpu_atom uncounted assertion
could not be executed and is recorded as unavailable. The measurements include
process startup and corpus scan overhead because the local host cannot run the
physical-box FIFO harness.
