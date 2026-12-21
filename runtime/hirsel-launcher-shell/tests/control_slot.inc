struct Reply { value: u64, fault: u64 }
extern fn hirsel_core_boot(env: u64, stamp: u64, digest: u64) noalloc
extern fn hirsel_core_seal_run(out: u64, image: u64) -> Reply noalloc
extern fn hirsel_core_issue_test(out: u64, image: u64, dev: u64, ino: u64, dir: u64, args: u64) -> Reply noalloc
extern fn hirsel_core_issue_test_fixture(out: u64, image: u64, dir: u64, args: u64, fixture: u64, ids: u64) -> Reply noalloc
extern fn hirsel_core_issue_test_rights(out: u64, image: u64, dir: u64, args: u64, rights: u64, ids: u64) -> Reply noalloc
extern fn hirsel_core_issue_piped(out: u64, image: u64, dir: u64, args: u64, input: u64, ids: u64) -> Reply noalloc
extern fn hirsel_core_issue_run(out: u64, image: u64, dev: u64, ino: u64, dir: u64, args: u64) -> Reply noalloc
extern fn strlen(p: u64) -> u64 noalloc
extern fn memcmp(a: u64, b: u64, n: u64) -> i32 noalloc
