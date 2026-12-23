# Third-party notices

- [iroh 1.7.0](https://github.com/n0-computer/iroh/tree/395220b7901c9457534049d3f16dc75652155199) supplies endpoint, relay, test and benchmark behavior. The path driver follows its rule, in [biased_rtt_path_selector.rs](https://github.com/n0-computer/iroh/blob/0d25f5fe0a96610c57eec01111424a20b246fd9c/iroh/src/socket/biased_rtt_path_selector.rs), that a working direct path beats a relay whatever their round trips. See the [MIT notice](licenses/iroh-MIT).
- [noq 1.7.0](https://github.com/n0-computer/noq/tree/192aa482b8f4cdbf39f97b757cebb6b4a787f023) supplies multipath and NAT traversal wire definitions and test cases. See the [MIT notice](licenses/noq-MIT).
- The [BLAKE3 known-answer vectors](libs/blake3/vectors.hirsel) carry their own [notice](libs/blake3/NOTICES.md).
- The benchmark imports [cli 2.0.0](https://github.com/hirsel-lang/cli/tree/b24ecdf1bcb6e886f53120ef98fe82195dcd18f5). See the [MIT notice](bench/LICENSE-cli).
