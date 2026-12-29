#define _POSIX_C_SOURCE 200809L
#include <cblas.h>
#include "window.h"

int main(int argc, char **argv) {
  if (argc < 7) return 2;
  const char *row = argv[1], *size_name = argv[2];
  int iters = atoi(argv[3]), threads = atoi(argv[6]);
  openblas_set_num_threads(threads);
  if (openblas_get_num_threads() != threads) return 2;

  int is_cand = (strcmp(size_name, "cand") == 0);
  int is_large = (strcmp(size_name, "large") == 0);
  if (!is_cand && !is_large) { fprintf(stderr, "bad size\n"); return 2; }

  int B = is_cand ? 7 : 16;
  int M = is_cand ? 33 : 128;
  int K = is_cand ? 65 : 128;
  int N = is_cand ? 17 : 64;

  int is_contig = (strcmp(row, "bmm_contig") == 0);
  int is_strided = (strcmp(row, "bmm_strided") == 0);
  int is_bcast = (strcmp(row, "bmm_bcast") == 0);
  if (!is_contig && !is_strided && !is_bcast) {
    fprintf(stderr, "unsupported row for OpenBLAS: %s\n", row);
    return 2;
  }

  size_t a_elems = (size_t)B * M * (is_contig ? K : K * 2);
  size_t b_batches = is_bcast ? 1 : (size_t)B;
  size_t b_elems = b_batches * K * N;
  size_t y_elems = (size_t)B * M * N;

  float *A_in = load(argv[4], row, size_name, a_elems+b_elems+y_elems);
  float *B_in = A_in + a_elems;
  float *G_in = B_in + b_elems;

  float *dA_out = (float *)calloc(a_elems, sizeof(float));
  float *dB_out = (float *)calloc(b_elems, sizeof(float));
  float *Y_buf = (float *)malloc(y_elems * sizeof(float));
  float *A_pack = is_contig ? NULL : (float *)malloc((size_t)B * M * K * sizeof(float));
  float *dA_pack = is_contig ? NULL : (float *)malloc((size_t)B * M * K * sizeof(float));
  if (!dA_out || !dB_out || !Y_buf || (!is_contig && (!A_pack || !dA_pack))) {
    perror("alloc");
    return 1;
  }

  perf_open(argc, argv);
  float last_loss = 0.0f;
  int64_t t_start = 0, t_end = 0;

  for (int it = -1; it < iters; it++) {
    if (it == 0) { toggle("enable\n"); t_start = now_ns(); }

    /* zeroGrad */
    memset(dA_out, 0, a_elems * sizeof(float));
    memset(dB_out, 0, b_elems * sizeof(float));

    /* Materialize step-2 strided view into contiguous panel buffer when strided */
    const float *A_use = A_in;
    if (!is_contig) {
      for (int bi = 0; bi < B; bi++) {
        for (int mi = 0; mi < M; mi++) {
          const float *src = A_in + ((size_t)bi * M + mi) * (K * 2);
          float *dst = A_pack + ((size_t)bi * M + mi) * K;
          for (int ki = 0; ki < K; ki++) dst[ki] = src[ki * 2];
        }
      }
      A_use = A_pack;
    }

    /* Forward: Y[b] = A[b] @ B[b or 0] */
    for (int bi = 0; bi < B; bi++) {
      const float *Ab = A_use + (size_t)bi * M * K;
      const float *Bb = B_in + (is_bcast ? 0 : (size_t)bi * K * N);
      float *Yb = Y_buf + (size_t)bi * M * N;
      cblas_sgemm(CblasRowMajor, CblasNoTrans, CblasNoTrans,
                  M, N, K, 1.0f, Ab, K, Bb, N, 0.0f, Yb, N);
    }

    /* Scalar loss = sum(Y * G) */
    float loss = 0.0f;
    for (size_t i = 0; i < y_elems; i++) loss += Y_buf[i] * G_in[i];
    last_loss = loss;

    /* Backward: dA[b] = G[b] @ B[b or 0]^T, dB[b or 0] += A[b]^T @ G[b] */
    float *dA_dst = is_contig ? dA_out : dA_pack;
    for (int bi = 0; bi < B; bi++) {
      const float *Ab = A_use + (size_t)bi * M * K;
      const float *Bb = B_in + (is_bcast ? 0 : (size_t)bi * K * N);
      const float *Gb = G_in + (size_t)bi * M * N;
      float *dAb = dA_dst + (size_t)bi * M * K;
      float *dBb = dB_out + (is_bcast ? 0 : (size_t)bi * K * N);
      float beta_b = (is_bcast && bi > 0) ? 1.0f : 0.0f;
      cblas_sgemm(CblasRowMajor, CblasNoTrans, CblasTrans,
                  M, K, N, 1.0f, Gb, N, Bb, N, 0.0f, dAb, K);
      cblas_sgemm(CblasRowMajor, CblasTrans, CblasNoTrans,
                  K, N, M, 1.0f, Ab, K, Gb, N, beta_b, dBb, N);
    }

    /* Scatter dA back to even indices of base (odd indices remain 0.0) */
    if (!is_contig) {
      for (int bi = 0; bi < B; bi++) {
        for (int mi = 0; mi < M; mi++) {
          const float *src = dA_pack + ((size_t)bi * M + mi) * K;
          float *dst = dA_out + ((size_t)bi * M + mi) * (K * 2);
          for (int ki = 0; ki < K; ki++) dst[ki * 2] = src[ki];
        }
      }
    }
  }
  t_end = now_ns();
  toggle("disable\n");


  FILE *f = fopen(argv[5], "wb");
  if (!f) return 1;
  dump(f, &last_loss, 1);
  dump(f, dA_out, a_elems);
  dump(f, dB_out, b_elems);
  report(f, row, size_name, iters, t_end - t_start);
  free(A_in);
  free(dA_out); free(dB_out); free(Y_buf);
  free(A_pack); free(dA_pack);
  return 0;
}
