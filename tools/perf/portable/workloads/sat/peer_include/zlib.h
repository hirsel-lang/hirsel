// MiniSat's option parser includes a DIMACS reader that this workload never calls. These
// declarations let it compile on a machine without zlib's headers; nothing links to zlib.
#pragma once
typedef struct gzFile_s *gzFile;
extern "C" int gzread(gzFile file, void *buf, unsigned len);
