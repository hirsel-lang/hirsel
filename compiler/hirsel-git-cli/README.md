# Native Git client

Build from the checkout with `hirsel build compiler/hirsel-git-cli --release --output target/hirsel-git`. Run the resulting executable inside a repository or pass a relative directory with `-C`. The process receives its current directory, arguments, standard streams and six Git identity variables. It has no network or program execution grant.

## HTTPS

The filesystem-only executable has no network or credential grants. The HTTPS executable accepts only commands with explicit HTTPS URLs. Both use the same Git source. Stage the CLI and the network client into a fresh build directory from the repository root.

```console
mkdir -p target/git-web
hirsel build tools/distribution/stage --grant Args --dir . --dir target/git-web --grant Stdout --grant Stderr -o target/git-stage
target/git-stage git-https
cd target/git-web
hirsel lock .
hirsel build https --release -o hirsel-git-https
```

The example manifest restricts connections to IPv4 loopback with system trust. Set the connect range and TLS name and port in the staged manifest to the intended peer before building. DNS names also need a matching resolve rule. To use a private CA, replace `System` with `Roots=sha256:HEX` for the exact PEM bytes and pass `--ca-file PATH` before the command. The path is relative to the original directory. Redirects and credentials in URLs are refused.

For protected repositories, bind a private token file explicitly when building the authenticated entry. Choose an absolute file path outside the repository. Set `HIRSEL_GIT_ORIGIN` to the exact HTTPS repository URL on invocation. The command sends the granted value as a bearer token only to that repository.

```console
hirsel build https_auth --release --grant Args --grant Stderr --dir . --grant Clock --grant Tasks --grant Env=HIRSEL_GIT_ORIGIN --grant 'Secret:token=file:/path/to/token tls_send(127.0.0.1)' --grant 'Net=Connect 127.0.0.1/32 443-443;Tls 127.0.0.1 443-443 System' -o hirsel-git-https-auth
```

Use `fetch -q --no-tags --no-write-fetch-head URL SRC:DST` in a bare repository. Use full branch or tag names. To update a remote-tracking ref, use a destination under `refs/remotes/`, for example `+refs/heads/main:refs/remotes/origin/main`. Only tracking refs accept the leading `+` for rewinds. The client requests full history, verifies the received objects in a temporary repository and publishes under the same constraints as local fetch.

Use `clone -q --bare URL DESTINATION` to copy full history for direct branches and tags. The source must have a symbolic HEAD pointing to an advertised branch. The client records the URL as `origin` and publishes only after verifying the pack and refs.

Use `push -q URL SRC:DST` for one branch or tag. The client sends an expected old ID and a complete pack, requests a ref status and rejects force and non-fast-forward changes. After an uncertain response it reads the advertised ref again and reports success only if the intended ID is visible. It never resends the update automatically.

## Compatibility matrix v46

The comparison versions are Git 2.43.0 and 2.53.0. Both SHA-1 and SHA-256 are supported. Raw paths in tree objects are preserved byte for byte with `-z`.

| Command | Supported forms | Limits |
| --- | --- | --- |
| `init` | `-q`, `--quiet`, `--bare`, `-b NAME`, `--initial-branch=NAME`, `--object-format=sha1`, `--object-format=sha256`, optional directory | Fresh repositories only. Defaults to master. The report uses a relative path. |
| `pack-objects` | `--stdout`, optional `--revs`, `-q` or `--quiet` | Writes a self-contained v2 pack. Input is UTF-8 full IDs with optional space-separated path hints, or positive revisions with `--revs`. History traversal refuses shallow repositories and skips gitlinks. Expanded object bodies and output are each limited to 128 MiB. |
| `remote` | List, `-v`, `add NAME URL`, `get-url NAME` | Local directory or unquoted HTTPS URL without userinfo. New remotes use the default branch mapping into `refs/remotes/NAME/*`. The network-free client never connects to configured URLs. |
| `branch --set-upstream-to=REMOTE/BRANCH [LOCAL]` | Creates tracking configuration for existing local and remote-tracking branches. | Defaults to the current branch. A different existing upstream is refused. Read it with `rev-parse [LOCAL]@{u}` or `@{upstream}`. |
| `fetch` | `-q` or `--quiet`, `--no-tags --no-write-fetch-head DIRECTORY SRC:DST` | One full branch or tag, or a configured remote name and one branch name. A full tracking destination accepts a leading `+` on the refspec for forced refresh. Reads a local directory inside the original grant and updates a bare repository. Requires basic configuration, full history, matching object formats and the `pack-objects` limits. Refuses branch rewinds and tag replacement. A rejected update can leave an unreferenced pack. |
| `clone` | `-q` or `--quiet`, `[--bare] [--no-local] DIRECTORY DESTINATION` | Creates an independent pack in a new child directory. A worktree clone checks out the default branch (regular files with UTF-8 paths, no attributes), writes the index, and records tags, origin branches and upstream configuration. Bare clones copy direct branches and tags. Requires basic configuration, full history, symbolic branch HEAD and a source path safe for an unquoted relative origin URL. Publishes by directory rename. |
| `push` | `-q` or `--quiet`, `DIRECTORY SRC:DST` | One explicit full branch or tag on each side, or a single branch name. A named remote with the default branch mapping requires a bare sender and updates its tracking ref after a successful branch push. Same grant, destination and pack restrictions as `fetch`. Refuses push hooks, force, deletion, tag replacement and non-fast-forward branch updates. |
| `hash-object` | `--stdin` or one file, `--no-filters`, `-t`, `-w` | Raw bytes. Only blobs can be written. |
| `rev-parse` | `--show-object-format`, one expression or `--verify [-q\|--quiet] [--default REV] [--end-of-options] [REV]` | Full IDs, unique abbreviations, refs, ancestry, `^{}`, `^{object}`, `^{tag}`, `^{commit}`, `^{tree}`, `^{blob}`, tree or commit followed by a colon and path, `:path` and `:stage:path`. Quiet verification returns status 1 for an invalid revision. Explicit type errors remain visible. |
| `rev-list` | `--first-parent [--count] [--max-count=N] REV` or `--count REV` | The second form counts all reachable commits once. One starting commit. Traversal stops at shallow roots, including when a parent object is available locally. |
| `log` | `--first-parent --format=%H [--max-count=N] [REV]` | Defaults to HEAD. Lists full commit IDs only. |
| `cat-file` | `-t`, `-s`, `-e`, `-p`, explicit type and one expression | The explicit type must match. |
| `cat-file --batch-all-objects` | `--batch-check`, `--batch-check=%(objectname)`, optional `--unordered` or `-Z` | Metadata reads verify the complete object. The client buffers the output. |
| `ls-files` | `-c`, `--cached`, `-s`, `--stage`, `-u`, `--unmerged`, `-z`, literal paths after `--` | Index versions 2 to 4 with checksums. Split and sparse indexes are unsupported. Index input and expanded path bytes each have a 128 MiB limit. |
| `diff` | `--no-renames` with `--name-only` or `--name-status`, optional `-z`, and either two revisions or `--cached [REV]` / `--staged [REV]`. Literal paths follow `--`. | Compares two trees or compares a tree to the index. The staged form defaults to HEAD or the empty tree on an unborn branch. Equal subtrees are skipped in two-tree comparisons. The traversal permits 128 nested directories and 128 MiB of expanded tree paths. |
| `update-ref` | `REF NEW [OLD]`, `-d REF [OLD]` or `--stdin` with repeated `start`, one `create`, `update` or `delete`, then `commit` on separate lines | Direct refs under `refs/heads/` and `refs/tags/` in bare repositories with basic local configuration. Refuses linked worktrees, transaction hooks and affected reflogs. Stdin is buffered. Each commit is independent. |
| `status` | `--short`, `-s`, `--porcelain[=v1]` or `-z`. Accepts `--no-renames`, `-uno`, `-unormal`, `-uall` and literal paths after `--`. | Reports staged and worktree changes and untracked paths without updating the index. Use `--no-renames` when additions and deletions coexist. Requires basic local configuration, UTF-8 paths and mode inspection or `core.filemode=false` for tracked regular files. |
| `add` | One literal regular file, optional `--`, `-f` or `--force` and `--chmod=+x` or `--chmod=-x`. Stages a tracked deletion without `--chmod`. | Supply the mode for existing files unless `core.filemode=false`. With that setting, an omitted mode preserves the staged execute bit and defaults new files to nonexecutable. Requires basic local configuration. Active attribute rules, nested repositories, post-index-change hooks and unresolved paths are unsupported. Matches local excludes and per-directory `.gitignore` rules, including negation, anchored paths and directory exclusions. Use `--force` to add an ignored file. |
| `update-index` | `[--add] --cacheinfo MODE,OID,PATH`, three separate arguments, or `--force-remove [--] PATH` | One literal path and full object ID. Refuses unresolved paths, file/directory conflicts and extensions it cannot preserve. Invalidates derived caches. Index writers reject symlinks named `.gitmodules`. |
| `mktree` | `-z`, `--missing`, `--batch` | Reads one directory of `ls-tree` records in any order. Accepts quoted names or raw bytes with `-z`. A blank record in batch mode writes a tree and prints its ID immediately. Missing gitlink targets are allowed. `--missing` also permits absent blobs and trees. Present objects must match their declared type. |
| `switch`, `checkout` | `-q` or `--quiet` and a local branch name. Create from HEAD with `switch -c`, `switch --create` or `checkout -b`. | Requires a resolved index, an explicit committer and a basic worktree without linked checkouts. Equal trees preserve staged and unstaged edits. For different trees the index must match HEAD. Checkout preflights every affected path, preserves unrelated edits and refuses an occupied destination. Changed files must be ordinary files with UTF-8 paths. Reading existing files requires mode inspection or `core.filemode=false`. Refuses detached HEAD, ambiguous names, checkout hooks and operations in progress. |
| `commit` | `-q` or `--quiet` with repeated `-m TEXT` or one `-F FILE` or `-F -`. Optional `--allow-empty`, `--allow-empty-message` and `--no-gpg-sign`. | Commits the staged index on a direct local branch. Requires a basic worktree with branch reflogs, explicit identities and a UTF-8 message. Refuses hooks, linked worktrees and operations in progress. Leaves the index and worktree files untouched. An unchanged tree exits 1 without a worktree status summary. |
| `commit-tree` | One tree, repeated `-p COMMIT`, `-m TEXT`, `-F FILE`, `-F -`, `--no-gpg-sign` | Writes an unsigned commit only. Preserves parent order and ignores duplicate parents with a diagnostic. Requires basic local configuration, explicit identities and UTF-8 messages. |
| `read-tree` | One tree, commit or tag, or `--empty`. Optional `-n` or `--dry-run`. | Replaces the index under lock without changing worktree files or refs. The dry run validates the proposed index and releases the lock. No sparse indexes. |
| `read-tree -i -m` | `BASE OURS THEIRS`, optional `--aggressive` and `-n` or `--dry-run` | Merges three trees into an empty index or one matching OURS. Writes unresolved entries at stages 1–3. Refuses file/directory conflicts. `--aggressive` resolves matching deletions and deletions against unchanged files. Leaves refs and the worktree alone. |
| `write-tree` | Optional `--missing-ok`, `--prefix=DIR` | Writes trees from the staged index without changing the index or refs. Requires resolved entries. Skips intent-to-add entries. |
| `for-each-ref` | Full ref names, directory prefixes, final `/*`, `--stdin`, the same reachability filters as `tag`, and `--format=` | Default output gives object ID, type and full ref. Annotated tags keep their own ID and type when their commit matches. |
| `branch` | `--show-current`, local listings with `-l` or `--list`, literal names and the same reachability filters as `tag` | Marks the current branch with `*` and branches checked out in other worktrees with `+`. With detached HEAD, `--show-current` prints nothing and listings require literal names. |
| `branch` writes | `NAME [START]` with optional leading `-f` or `--force`, `-d NAME`, `--delete NAME` or `-D NAME` | One direct branch in a bare repository. Defaults to HEAD. Peels annotated tags to commits. Safe deletion requires a merge into HEAD. |
| `symbolic-ref` | `[-q]` or `--quiet`, optional `--short`, `--recurse` or `--no-recurse`, then `HEAD` or a full ref | Resolves at most 16 names. Quiet mode exits 1 for a direct or absent reference. |
| `symbolic-ref` writes | `HEAD refs/NAME` | Points HEAD at a full ref, including an unborn branch. Requires a bare repository with the same restrictions as `update-ref`. |
| `commit-graph` | `verify`, `write --reachable` or `write --stdin-commits`, optional trailing `--no-progress` | Verifies the graph against commit objects. Writes a single file with topological levels and octopus edges. Refuses writes over split chains or in shallow repositories. |
| `merge`, `pull` | `merge -q --ff-only REV` or `pull -q --ff-only [--no-tags] DIRECTORY-OR-REMOTE BRANCH` | Updates the checked-out branch, index, regular files and reflogs. Requires a direct branch with a clean index and the same checkout restrictions as switch. Pull verifies full local history and writes FETCH_HEAD and configured tracking refs even if integration fails. Sources with tags require `--no-tags`. Use `-C` from a directory containing both peers. |
| `rebase` | `-q UPSTREAM` | Replays a linear branch with one merge base and plain UTF-8 commits onto the selected revision. Requires a clean tracked worktree and index. Uses the same whole-file merge and checkout restrictions. Refuses conflicts before moving the branch or changing worktree files. Does not enter a sequencer or support interactive edits, patch-ID filtering, or merge commits. |
| `merge-tree` | `[--write-tree] [--no-messages] A B` | Writes only objects and prints a tree ID. Conflicts add stage rows and exit 1. Supports clean whole-file decisions, independent mode and content edits, regular-file modify/delete, recursive merge bases and LF text hunks. Refuses possible renames, attributes, file/directory conflicts, binary or CRLF content conflicts and comparisons over 16,777,216 line pairs after trimming common ends. |
| `merge-base` | `[--all\|-a] A B [C ...]` or `--is-ancestor A B` | Finds the best bases between A and a hypothetical merge of the other tips. Prints one base by default. Returns 1 for no base or a negative ancestry test and 128 on error. |
| `tag` | No arguments, `-l` or `--list`, literal names, and one of `--merged`, `--no-merged`, `--contains`, `--no-contains` with an optional revision | Lists UTF-8 names in byte order. Filters default to HEAD and follow all parents. Tags pointing to trees or blobs are excluded from reachability queries. |
| `tag` writes | `NAME [OBJECT]` with optional leading `-f` or `--force`, `-d NAME` or `--delete NAME` | One direct lightweight tag in a bare repository. Defaults to HEAD and preserves the selected object ID. |
| `ls-tree` | `-r`, `-t`, `-d`, `-z`, `--name-only` or `--name-status`, one tree or commit and optional literal paths | A directory name selects its entry. A trailing slash selects its children. The traversal permits 128 nested directories and 128 MiB of expanded tree paths. |

Ignore patterns use bytewise `?`, `*`, whole-component `**`, bracket ranges and escapes. Unsupported patterns, including POSIX character classes, are refused. Ignore files must be UTF-8 and at most 1 MiB each. As in Git 2.53, an explicitly named tracked file inside an excluded directory is staged with an ignore warning and exit status 1.

For `commit` and `commit-tree`, set `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_AUTHOR_DATE` and the three corresponding `GIT_COMMITTER_*` variables. Dates use Unix seconds and a numeric offset such as `1609459200 +0530`. Git requires a leading `@` for seconds below `100000000` and also accepts it for later dates. Names and addresses must be nonempty and need no Git sanitization. `commit-tree` reads stdin if no message was supplied. It leaves the index, worktree and refs alone.

Branch and tag writes use the same local configuration, hook, worktree and reflog restrictions as `update-ref`. They compare the previous value under lock before replacing or deleting it. Updates write loose refs over packed values. Deletion removes the packed record and any peeled ID before deleting the loose ref. A short name shared by a tag and branch raises a warning. A new branch requires an unambiguous starting ref.

The `--format=` option on `for-each-ref`, `branch --list` and `tag --list` accepts literal text, `%%`, `%(refname)`, `%(objectname)`, `%(objecttype)`, `%(ahead-behind:REV)` and, for tags and `for-each-ref`, `%(is-base:REV)`. Counts use all parents. Base selection prefers an exact tip, then the closest first-parent intersection and finally the first ref in name order. As in Git 2.53, distinct base fields share a list of successful matches. A missing match shifts later matches left, and repeated fields reuse the same slot.

Ancestry, all-parent counts and tag filters use Git's commit graph when the checksum, chain, parent positions and topological levels are valid. They fall back to commit objects for absent or invalid graphs, uncovered tips and shallow histories. The reader limits graph data to 128 MiB across all layers. Use `commit-graph verify` to check the indexed trees, parents and dates against objects.

The canonical empty tree is readable even when its object file is absent. `cat-file --batch-all-objects` lists only stored objects.

With `-C`, a linked worktree can use relative `gitdir` and `commondir` paths within the original directory grant. Absolute pointers are unsupported.

Literal path arguments select a file or a directory and its descendants. Use `:(literal)` for names containing wildcard characters.

The client reads the local object format. Other configuration, attributes, filters, hooks, transports other than local directories and the separately granted HTTPS commands, paths outside the granted directory, and other worktree edits are unsupported. Use disposable repositories for interoperability tests.


A tree-changing checkout saves original files below a fresh `.git/checkout-*` directory before creating their replacements. An interruption can leave both that directory and Git lock files. Keep the saved files until you have compared them with HEAD, the index and your working files. The client never removes another checkout’s locks. A normal directory grant cannot classify executables or read link targets. The client refuses operations that require missing rights.
