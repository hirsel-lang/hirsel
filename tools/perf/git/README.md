# Git process measurements

Build `compiler/hirsel-git-cli` and `tools/perf/git` with `hirsel build PACKAGE --release -o OUTPUT` into separate executables. The second program prepares inputs and verifies outputs outside the timed interval. Its `reach` operation is timed separately for the two internal helper workloads. The catalog rows under `suites/git` are manual comparisons. Keep a separate series per host, CPU, kit, reader version and physical input. Metadata reads stop at object headers and delta sizes in both clients. This work does not measure a retained library handle.

## Enumeration

Use the client to initialize three fresh bare directories for each of SHA-1 and SHA-256 with `init -q --bare --object-format=FORMAT`. Name them `loose`, `1-pack` and `64-pack`. In `loose`, run the fixture executable with `prepare` and save stdout outside the repository. This writes 4,096 different 1,024-byte blobs. The first five bytes are four decimal digits and a colon. Each blob finishes with 1,018 lowercase x bytes and LF.

An explicitly granted reference run uses isolated Git 2.53.0 with system and global configuration and attributes disabled. From the loose repository, feed the saved IDs, in order, to `git pack-objects -q --threads=1 --delta-base-offset ../1-pack/objects/pack/pack`. Repeat with consecutive groups of 64 input lines and the prefix `../64-pack/objects/pack/pack`. Verify pack counts and delta depth with `git verify-pack -v`. Keep the packed repositories free of loose copies. Use the same physical repositories for both readers.

Run `cat-file --batch-all-objects` with each set of arguments below. Before measuring, pipe each output to the fixture executable in the same bare repository with the corresponding operation. The verifier checks the complete set of IDs, every suffix, multiplicity, byte ordering and the digest from Git 2.43.0. Only unordered output is sorted for verification.

| Operation | Arguments |
| --- | --- |
| metadata | `--batch-check` |
| sorted | `--batch-check=%(objectname)` |
| unordered | `--batch-check=%(objectname) --unordered` |

## Many packs and hashing

The p5303 adaptation isolates pack index enumeration. Save the first 1,000 first-parent commit IDs from Git history at `853bdae27a93482a3a1a93da3d4aff6e287877b3`. Use the same packing command on groups of 1,000, 20 and 1 consecutive IDs to build 1, 50 and 1,000 nonempty packs in three bare databases. Only commit objects enter these packs. Run the sorted operation and compare with the saved IDs sorted by bytes. This measures neither a graph walk nor repacking.

The p5303 `metadata` rows keep every object type and delta chain. Split the first-parent history at the same commit into 1, 50 or 1,000 consecutive pushes. Pack each push with `git pack-objects --revs --delta-base-offset --threads=1`, giving it the new tip and the excluded earlier tip, and index each pack. No pack is empty. Run `cat-file --batch-all-objects --batch-check` in both clients and compare every byte. For SHA-256, convert the history with `fast-export` and `fast-import` first, without the submodule entry, which SHA-256 repositories cannot name. The imported deltas differ, so compare clients within a format and never across formats.

For `header-only`, run `cat-file -s` on the largest blob in the single-pack repository of each format.

For the libgit2 size comparison, run the fixture executable with `1024`, `102400` or `10485760` to prepare a file filled with lowercase x. Run `hash-object --stdin` from each object format with that file as stdin. Compare the full ID including LF with the pinned reference.

## Receiving a pack

The p5302 adaptation feeds one fetch reply to a pack reader without a network. Save the reply of `git upload-pack --stateless-rpc` to a depth-1 protocol v2 fetch of the pinned Git commit, with a first line naming the wanted commit. Save the pack inside it separately. Time the fixture program's `receive` operation on the reply, and `git index-pack --threads=1 --stdin` on the pack in an empty bare repository. Compare object counts. Both check every object ID, delta and the trailing checksum. Only `index-pack` writes the pack and its index, so this row measures verification and flatters Hirsel by those writes.

## Tree comparison

The p4000 adaptation covers name and status output only. List the newest 101 first-parent commits of the pinned history without merges. For each consecutive pair, oldest first within the pair, run one `diff --no-renames --name-status OLD NEW` process. Compare the concatenated output. No diff algorithm runs on file contents.

## Concurrent agents

Use a bare repository holding the pinned Git history. Give each run a fresh copy with hard links to the same packs. Start 1, 2, 8 or 32 agents together. Each agent reads one regular file at the pinned commit, appends a line, commits and publishes a ref with an expected old value. `disjoint` spreads agents evenly over the sorted file list. `same-file` gives them one file and separate refs. In `one-ref` they edit different files and publish to one ref, and a loser reapplies its line to the current tip.

* The Hirsel agent is one `compiler/hirsel-git-changes/agent` process per agent with arguments `TOPIC COMMIT PATH LINE`. It reads and edits a snapshot and leaves no checkout.
* The Git agent uses `worktree add -q --detach`, a file append, `commit -q -am` and `update-ref REF HEAD OLD`. After a lost race it runs `reset --hard` to the current ref. Concurrent `worktree add` calls can fail while reading another registration, so retry them and report the count.

Record the time to each agent's first read of its file and the number of correct proposals per second. After the timer stops, use stock Git to check each parent and a one-line difference per proposal. For `one-ref` require one commit per agent, no merges and every line. The timer excludes removing worktrees. Git pays here for a complete checkout, which a build or test would need and a snapshot does not provide.

## Loose ref updates

The p1400 adaptation uses one fresh bare SHA-1 repository on tmpfs with Git 2.53.0, the files backend, no reflogs and no hooks. Both clients use the same directory. This measures ref processing and system calls without storage latency. Hirsel syncs the lock before rename and the directory after publication. Git uses its default sync policy.

Create a root commit adding `PRE.t` containing `PRE` and LF, then a child adding `POST.t` containing `POST` and LF. Use the same names without the suffix for the messages and lightweight tags. Point `main` and HEAD at the second commit. Verify that `POST^` resolves to `PRE` and run `fsck --full --no-dangling`. Leave the objects and refs loose.

* For `update-ref`, time one shell loop of 1,000 repetitions. Each runs three separate processes in order with arguments `update-ref refs/heads/branch PRE`, `update-ref refs/heads/branch POST PRE` and `update-ref -d refs/heads/branch`. Stop on any nonzero exit. Expect empty output. Before timing, check the branch file against each tag after its write and check that deletion removes it.
* For `update-ref-stdin`, save the fixture program's `transactions` output before timing. For each number from 1 through 5,000 the ref is `refs/heads/NUMBER`. Create it at PRE, update it to POST expecting PRE and delete it expecting POST. Each edit has its own `start` and `commit`. Time one `update-ref --stdin` process through exit, capturing all replies. Expect exactly 15,000 pairs of `start: ok` and `commit: ok`, each line ending in LF.

After each window compare stdout, HEAD and the complete refs directory to the expected bytes and check for leftover locks. Run `fsck` again after the last window. Profile the three individual edits and the full stdin stream separately.

## Ref reachability

The p1500 adaptation uses a deterministic SHA-1 history. The fixture program's `graph` operation emits a fast-import stream. In a fresh bare repository with initial branch `main`, feed it to isolated Git 2.53.0 with `fast-import --quiet --done`, then run `pack-refs --all`, `commit-graph write --reachable` and `fsck --full --no-dangling`. Leave the commit graph available to both clients. Run `commit-graph verify` in each client before measuring.

Before timing, compare both clients' `rev-list --first-parent --max-count=8192 HEAD` output byte for byte. There are 8,192 first-parent commits, 128 merged side commits and two further lines of five commits each. One line branches from the oldest main commit and the other has an independent root. A separate root named `refs/heads/disjoint-base` has no shared history with these commits. Each first-parent commit also has a packed ref under `refs/contains-perf/`.

Pass all 50 literal names `tag-00` through `tag-49` or `ref-00` through `ref-49` as separate arguments after each filter. Check the entire stream in ascending name order, one LF per name, against both the expected range and the reference process. Each branch line begins with two spaces because none of the selected branches is checked out.

| Operation | Arguments before names | Expected names |
| --- | --- | --- |
| merged | `tag --merged=HEAD` | `tag-00` through `tag-39` |
| contains | `tag --contains=refs/contains-perf-base` | `tag-00` through `tag-44` |
| merged | `branch --merged=HEAD` | `ref-00` through `ref-39` |
| contains | `branch --contains=refs/contains-perf-base` | `ref-00` through `ref-44` |

For the two `for-each-ref` filters, prepare the first 50 full names in reverse byte order from `for-each-ref --format='%(refname)' 'refs/heads/*' 'refs/tags/*'`. Pass that file to `for-each-ref --merged=HEAD --stdin` and `for-each-ref --contains=refs/contains-perf-base --stdin`. The same tag ranges apply. Each output row includes the commit ID, a space, `commit`, a tab, the full ref and LF.

For the shared-history case run `for-each-ref --contains=refs/contains-perf-base refs/contains-perf/`. Match all 8,192 rows against the saved first-parent IDs in order, from `refs/contains-perf/0001` through `refs/contains-perf/8192`. Capture and compare the complete output of every trial with the reference process.

For the three ahead and behind comparisons use `--format='%(ahead-behind:HEAD)'` with `for-each-ref --stdin` and the saved input names, `branch -l` with the 50 branch names and `tag -l` with the 50 tag names. Expect 50 lines. Each has two decimal counts separated by one space, starting with `0 0` and ending with `5 8320`.

For the two base comparisons use `for-each-ref --stdin` with the same input and `--format='%(is-base:HEAD)'` or `--format='%(is-base:refs/heads/disjoint-base)'`. The first output has `(HEAD)` on its first line and 49 empty lines. The second has 50 empty lines. Compare all bytes including the final LF.

### Ordered first-parent candidates

The two p1500 test-tool rows use the fixture program's `reach` operation in the bare repository. Prepare both streams outside the timer. Write `A:HEAD` and then 50 lines starting with `X:`, each followed immediately by a candidate name and LF. For the refs row use the saved full names in reverse byte order. For the tags row use the corresponding short names `tag-49` through `tag-00`.

Time one complete process per input including resolution, tag peeling, first-parent selection and writing the result. The answer is the zero-based input position of the selected candidate, or −1 for disjoint history. Both streams must produce `get_branch_base_for_tip(A,X):49` followed by LF. Confirm the selected ref independently using Git 2.53.0 with `for-each-ref --format='%(refname) %(is-base:HEAD)' --stdin` and the saved full names. Map the marked ref back to its input position. Only report an upstream timing when the pinned Git build supplies `test-tool reach get_branch_base_for_tip` for the same input.

## Merge base and local fetch

Reuse the packed reachability repository as `graph`. Run `merge-base main ref-44` there and require the oldest saved first-parent ID followed by LF. The topic diverged at this root.

Use two bare SHA-1 destinations next to `graph`. For `fresh`, initialize an empty repository before each trial. For `current`, populate the destination once by fetching main and keep the same objects and refs throughout. From their parent directory run `-C DEST fetch -q --no-tags --no-write-fetch-head ../graph refs/heads/main:refs/heads/main`. Require empty stdout and stderr. Check the destination main ID, the full `rev-list --objects main` stream, absence of FETCH_HEAD and leftover locks, and a clean `fsck --full --no-dangling` before scoring. Keep initialization, verification and removal outside the window. These rows measure filesystem transfers only.

## Windows

Profile the release client separately with `hirsel prof run compiler/hirsel-git-cli --release --mem --out FILE.hprof -- -C REPO COMMAND ...`. For uninstrumented trials, warm both readers, pin to the same reserved CPU and alternate process order across paired windows. Capture every byte through process exit. Compare each saved output outside the window. Keep raw samples, RSS, CPU counters and I/O evidence with the host record. Unsupported operations are disabled in the catalog.
