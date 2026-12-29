# Notices

- `examples/interop/schemas/health.proto` and `examples/interop/schemas/grpc/testing/*.proto`
  are the gRPC health and interoperability test schemas (https://github.com/grpc/grpc-proto,
  as carried by tonic at c7e68c59d40ee667ec09cbe9e056a440fc58550d). Copyright 2015-2016 gRPC
  authors, Apache License 2.0. The `.hirsel` files beside `examples/interop/main.hirsel` are
  generated from them. `benchmark_service.proto` is the copy at
  a0515b76877ff1298b0f430198043705a216541d, copyright 2015 gRPC authors, same licence.
- `examples/interop/main.hirsel` implements the test cases of gRPC's
  `doc/interop-test-descriptions.md`. Copyright gRPC authors, Apache License 2.0. No gRPC
  code is included.
- `laws/wire_laws.hirsel` restates rows of grpc-go's test tables for grpc-timeout and
  grpc-message (https://github.com/grpc/grpc-go, `internal/transport/http_util_test.go` at
  00dd8b419bbd7a4b531a757bfd1b9a020a3b6169). Copyright gRPC authors, Apache License 2.0.
- `tools/install-peers` downloads grpc-go, tonic (MIT), grpcurl (MIT) and Protocol Buffers
  (BSD 3-Clause) to run the interop matrix. None of them is vendored here.
