# Fuzz corpus

`x509-trusted.der` is the real DER trust anchor from `core/std/tests/x509_chain.hirsel`.
Object seeds are produced by `runner.seed_corpus` with the minimal ELF64 and Mach-O64 headers
used by the parser laws. Every failure is minimized before it is written here.
