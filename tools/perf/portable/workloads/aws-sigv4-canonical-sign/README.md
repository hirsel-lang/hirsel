# AWS SigV4 canonical signing

This workload freezes the `hirsel-lang/aws_sigv4` source at commit
`33c1babce9cf5859269842deec2d3ecf68f6c20f` and packs it as
`package/aws_sigv4.hpkg`. The archive root is
`sha256:980fc8657c4a0db34679a0a4938dbb5d2a5b2818b289a627b5e13523ed1a4795`.
The benchmark builds with `$HOME/.cache/hirsel/compiler-kit/hirsel --release
--target-cpu x86-64-v3`.

The peer source records `awslabs/aws-c-auth` v1.2.1 at
`24bae874ee6964b56f1ccc9aac6cae220f699907`. `Makefile` verifies the pinned
GitHub tarball SHA-256 and builds `aws-c-common`, `aws-c-cal`,
`aws-c-compression`, `aws-c-io`, `aws-c-http`, `aws-c-sdkutils` and `aws-c-auth`
with `-std=c99 -O3 -march=x86-64-v3 -flto`. The final archive exports
`aws_sign_request_aws` from `include/aws/auth/signing.h`.

| dependency | commit | tarball SHA-256 |
| --- | --- | --- |
| `aws-c-common` | `0e5b51975a16d7ea4f479086b57c8a87bd0d9331` | `121482e25d535cb5dbc3ea8cfa5f107e454387c5b449e98a5d4f02249ff87f8a` |
| `aws-c-cal` | `2441187f3bdbe0f0fe7fa5dd1736be98227ad556` | `2b2665b51d2de9494211282eb08c0944490b9c3450622d2d480ca27cd0e8110c` |
| `aws-c-compression` | `891312c058e69a4d55f569f79dde1ee221982532` | `af935bbddd2256655679dfeae2e3072f5d348755a04de2c037c14f8a57c984ca` |
| `aws-c-io` | `b4c3aee6032b58bd5b597f3bb518d53d8aa3c1c1` | `70aeae80ac9bf38b09541f0a32796522ffbcf90ea230259ed241541750c2c054` |
| `aws-c-http` | `86bf739bc8931f249bc8a61210a7f017f422cefb` | `d3323d43d7d10d9c8a5d68abc23981d699e946778a1b13ca736e5e2da440e136` |
| `aws-c-sdkutils` | `cbc41ad162f8bc08edc3d345486acc5cfaf68ed3` | `b3616b62fcaedfa27a5919d01c9e9629f9608868f93565063a0ef26cc7b28c61` |
| `aws-c-auth` | `24bae874ee6964b56f1ccc9aac6cae220f699907` | `4ce527d2d9154a5459a8c6fe8c0bd85a77f0bff01e03a755a1b009187917c7f5` |

## Corpus and oracle

The frozen corpus is 65,536 tasks from SplitMix64 seed `0x53494734`, 48 MiB
of deterministic records. The request mix covers S3 GET, PUT and HEAD paths,
double-encoded UTF-8 object names, dot segments, mixed-case header whitespace,
query sorting with duplicate keys, rotating scope dates and 256 invalid cases.
`corpus.sha256` records the corpus digest.

The official AWS vector checks the exact Authorization header from the upstream
SigV4 suite. Focused `check` also exercises missing host, invalid scope and
expiry rejection. `answers.sha256` records the peer transcript. The cached,
cold four-stage and presigned rows compare output digests before timing.

## Measurement

Rows use paired ABAB runs on one P-core with `taskset`. Inputs are immutable and
preloaded. The timed section excludes corpus construction, digest comparison and
startup. `measurements.tsv` records the run, with `cpu_atom=<not counted>` and
`cpu_core=100.00%` for every counter sample.

| row | Hirsel instructions | aws-c-auth instructions | Hirsel cycles | aws-c-auth cycles |
| --- | ---: | ---: | ---: | ---: |
| cached-sign | 1,831,329,861 | 7,705,665,070 | 565,253,276 | 1,861,576,725 |
| cold-sign | 3,540,579,563 | 12,170,458,813 | 1,255,966,320 | 2,940,473,348 |
| presign | 1,633,282,823 | 6,582,564,102 | 544,566,506 | 1,592,262,782 |

No compiler vein was filed. These measurements do not identify a reproducible
Hirsel code-generation gap because the peer harness and Hirsel timed units use
different implementation layers.
