# Installation and troubleshooting

## Which release do I install?

<!-- bootstrap -->
Install [`v0.7.1-pre`](https://github.com/hirsel-lang/hirsel/releases/tag/v0.7.1-pre) on Linux x86-64 (`x86-64-v2` CPU baseline) or ARM64 with glibc 2.28 or later (musl is unsupported; the host supplies standard runtime libraries such as `libc`, `libstdc++`, and `libz`). Host-built Linux prereleases carry the release signature and no GitHub attestation; the installer verifies the release signature (`--verify signature`). The Apple Silicon asset is still in qualification; on macOS 26 or later, install [`v0.4.2-pre`](https://github.com/hirsel-lang/hirsel/releases/tag/v0.4.2-pre) for the standalone workflow.

```sh
curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/v0.7.1-pre/install.sh | env HIRSEL_VERSION=v0.7.1-pre sh
```

Open a new terminal to pick up the installer’s changes.
<!-- /bootstrap -->
Check your installation with `hirsel version`. For another machine, use the
[install selector](https://hirsel.ai/docs/install/) to choose a matching build.

On Linux, check your architecture with `uname -m` (`x86_64` or `aarch64`) and glibc with `getconf GNU_LIBC_VERSION`. On macOS, check the OS version with `sw_vers -productVersion`.

For another tag, set `HIRSEL_VERSION` as shown in [Building and running](building.md#the-installation). The compiler, runtime, and installer are self-hosted in Hirsel with a single optimized native build mode (no Rust or C toolchain is required, and removed codegen, C-compiler, sysroot, emulator, and `--release` <!-- doc-ref: historical --> flags exit 2). Use the guides shipped with your version if the online docs describe a newer command: `hirsel docs show guide/first-day`.

## Ubuntu on WSL2

Windows 11 with Ubuntu on WSL2 is pending a desktop smoke test. Try the Linux toolchain in the guest, checking that the release ships an asset for your guest architecture. For native Windows PE32+ cross-compilation status, see [Pre-1.0 status](STATUS.md).

If you need to install WSL, run the following in an administrator PowerShell window. Restart if prompted. Open the distribution to set up your Linux account.

```powershell
wsl --install -d Ubuntu
```

In PowerShell, check that Ubuntu shows version `2`.

```powershell
wsl -l -v
```

For an existing version `1` distribution, follow [Microsoft's conversion instructions](https://learn.microsoft.com/en-us/windows/wsl/install#upgrade-version-from-wsl-1-to-wsl-2).

In Ubuntu, use the [install selector](https://hirsel.ai/docs/install/) to install the matching Linux release as your normal user. Keep your project, any local issuer key and the writable Store on Ubuntu's disk under `~/src`. Windows-mounted paths such as `/mnt/c` use a different filesystem.

```sh
uname -m
mkdir -p ~/src
cd ~/src
```

<!-- bootstrap -->
```sh
curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/v0.7.1-pre/install.sh | env HIRSEL_VERSION=v0.7.1-pre sh
```
<!-- /bootstrap -->

Open a new Ubuntu terminal after installation.

```sh
cd ~/src
hirsel version
hirsel new hello
cd hello
hirsel check
hirsel test --all
hirsel run
```

For Place development, follow the instructions for your installed release. With Microsoft's WSL extension in VS Code, run `code .` from the Ubuntu project directory and add the Hirsel VSIX in that WSL window. If Hirsel lives outside the default prefix, set the remote `hirsel.executable` to the guest path from `command -v hirsel`. See the [extension README](https://github.com/hirsel-lang/editors/blob/main/vscode/README.md).

## Why can't my shell find Hirsel?

Open a new terminal. Run `command -v hirsel` and check for `~/.hirsel/bin` in the result. If the installer skipped startup edits, load the environment file yourself. In Bash or zsh, run `. "$HOME/.hirsel/env"`. In fish, run `source ~/.hirsel/env.fish`. Use the environment file under the prefix you selected if you changed the install directory.

## Why won't the notes page sign in?

In the [Place quickstart](PLACES.md), open the public address printed by `hirsel dev` over HTTP. Changing the hostname or port changes the browser Origin. To sign in or renew an expired token, run `hirsel dev token` in the project directory and paste the result into the sign-in form. Keep it private.
