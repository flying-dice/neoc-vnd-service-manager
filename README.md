# service_manager for neoc

[![Live CI status](https://github.com/flying-dice/neoc-vnd-service-manager/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/flying-dice/neoc-vnd-service-manager/actions/workflows/ci.yml)

<a href="https://github.com/flying-dice/neoc-vnd-service-manager/actions/workflows/ci.yml">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/flying-dice/neoc-vnd-service-manager/metrics/dashboard.dark.svg">
    <img alt="Module health: independent feature and unit coverage, platform validation and module benchmark history. See CI for details." src="https://raw.githubusercontent.com/flying-dice/neoc-vnd-service-manager/metrics/dashboard.light.svg" width="420">
  </picture>
</a>

This repository serves the module health dashboard from its dedicated `metrics` branch, rendered by the pinned NeoC
metrics reporter from the actual hosted CI snapshots. The shared native-module CI workflow updates it after each push or
manual run on `main`; a measurement that CI could not collect is shown as unavailable. The CI badge above is live.

The operating system's service manager as a native [neoc](https://github.com/flying-dice/neoc) module: list, inspect,
register, start, stop, restart, change and remove a service on systemd (Linux), launchd (macOS) and the Windows Service
Control Manager, through one API. It ships as a shared library (`neoc-service_manager.so`, `.dylib` on macOS), required
through a Luau alias and granted by its library name, `service_manager`. Nothing is linked into neoc.

It is the `vnd:service_manager` module of earlier neoc releases, ported to the native module ABI of NeoC v0.3.1: the
same functions, options, `Service` shape and typed errors, over the same
[`service-manager`](https://crates.io/crates/service-manager) crate and this module's own discovery and configuration
where the crate has none. The old source is in this repository's history ([Recovered from history](#recovered-from-history)).

```luau
local sm = require("@service_manager")

local manager = assert(sm.manager())            -- systemd, launchd or the Windows Service Control Manager
for _, service in assert(manager:list()) do
    print(service.label, service.state, service.autostart)
end
assert(manager:install({ label = "my-app", program = "/usr/local/bin/my-app", autostart = true }))
assert(manager:start("my-app"))
print(assert(manager:get("my-app")).state)      --> running
assert(manager:configure("my-app", { autostart = false }))
assert(manager:stop("my-app"))
assert(manager:uninstall("my-app"))
```

## What it does

| call | what it does |
|---|---|
| `manager(options?)` | the machine's manager, at the `"system"` level (default) or `"user"`; `unavailable` where there is none |
| `mock(seeds?)` | a new in-memory manager, for tests, with services "other programs" registered (see [Try a script safely](#try-a-script-safely)) |
| `manager:capabilities()` | which options this manager keeps (`install_options`), can change (`configurable`) and reports (`reported`) |
| `manager:list()`, `manager:get(label)` | every service, whoever registered it, asked of the operating system on every call; `(nil, nil)` for a label it does not have |
| `manager:install(spec)`, `manager:uninstall(label)` | register or remove a service; the program it ran is left where it is |
| `manager:start(label)`, `:stop(label)`, `:restart(label)` | control a service; each answers the service as it now is |
| `manager:configure(label, patch)` | change only the options given, and leave the rest of the definition as it was |

The operating system is the source of truth: nothing is remembered between calls, and a service made by an installer, an
administrator or another program is listed and managed like one made through this module. What differs between managers
is told, not hidden: an option a manager cannot honour is an `unsupported` error and never ignored, and a field it does
not report is `nil`. Read `capabilities()` before offering an option to a person. The declarations are in
[`types/service_manager.d.luau`](types/service_manager.d.luau).

**Errors.** A call returns `(value, nil)` or `(nil, err)`. `err.kind` is stable across platforms: `invalid_input`,
`unavailable`, `not_found`, `already_exists`, `permission_denied`, `unsupported`, `failed` or `other`; `err.reason` is the
manager's own wording, for a log. A misspelt or mistyped option, or a label that is not text, is a programming error and
raises.

**Rights.** Changing a service is a privileged operation of the operating system, and this module never raises its own
rights: it runs with the rights of the host process, and when the operating system refuses (no root, no Administrator,
no polkit approval) the call fails with `permission_denied` and nothing was changed. Listing and inspecting need less.

**Every call blocks.** A native module cannot yield (v0.3.1 native modules have no mlua `async`), so a call returns when
the manager has answered and the script's other coroutines do not run meanwhile. A real manager runs programs
(`systemctl`, `launchctl`, `sc.exe`, PowerShell) and waits for them, so a call takes as long as they do. The legacy module
ran the same work on tokio's blocking pool and let a script wait; here the call itself waits. Nothing runs in the
background.

**What the grant means.** A native library has the process's full power: a script that holds `service_manager` can
register, remove and change services with whatever rights the host process has. Give the grant only to the apps that need
it, and trust where the library came from (the `.sha256` checks the archive against its download, not its publisher).

**Not here.** On Windows a service's program must itself speak the service dispatcher protocol to be run by the Service
Control Manager: this module registers and controls services, it does not run a program as one. Native modules are not
supported on Windows by neoc itself, so there is no Windows release archive. The Windows manager's code is compiled on
every platform and its parsers and scripts are unit-tested on Linux, but the Windows-only code paths are not built or run
by this repository's CI, and nothing here has been run against a real Service Control Manager.

### Try a script safely

`mock()` is an in-memory manager that keeps every option, so it is the one to try a script against. With
`NEOC_SERVICE_MANAGER=mock` in the environment, `manager()` is instead one mock manager shared by the whole process, with
a few services of "another program" in it (`mock-nginx`, `mock-cups`, `mock-locked`, `mock-broken`), so a program can be
run without it touching the real services. The one value the variable takes is `mock`. This module's own spec and
benchmarks run only against the mock.

## Get the library

Nothing fetches a native module for its users: Lute's `lute pkg install` gets your source, not your library. Each release
has one archive per machine, with a `.sha256` next to it. Download it once per machine, into a `native/` folder in your
project. **No release of this native build is published yet**; the first will be tag `v0.1.0` (`Cargo.toml`'s version).
Until then build it from source (below).

| machine | `t` | `e` |
|---|---|---|
| Linux x86-64 | `x86_64-unknown-linux-gnu` | `so` |
| Linux arm64 | `aarch64-unknown-linux-gnu` | `so` |
| macOS arm64 | `aarch64-apple-darwin` | `dylib` |
| macOS x86-64 | `x86_64-apple-darwin` | `dylib` |

```sh
v=0.1.0 t=x86_64-unknown-linux-gnu e=so   # your machine's row
a=neoc-service_manager-$v-$t.tar.gz
u=https://github.com/flying-dice/neoc-vnd-service-manager/releases/download/v$v
curl -fsSLO "$u/$a" && curl -fsSLO "$u/$a.sha256" && shasum -a 256 -c "$a.sha256" &&
  mkdir -p native && tar xzf "$a" -C native "neoc-service_manager.$e" "types/service_manager.d.luau" &&
  mv "native/neoc-service_manager.$e" "native/service_manager.$e" && rm "$a" "$a.sha256"
```

Nothing is unpacked unless both downloads succeed and `shasum` prints `OK`. Alias the library in your project's
`.luaurc` (`{ "aliases": { "service_manager": "./native/service_manager" } }`), require it as
`require("@service_manager")`, and grant it by its library name, in the project's `neoc.json`
(`{ "allow": ["service_manager"] }`) or on the command line: `neoc run --allow service_manager main.luau`. The older
bare-name lookup (`require("service_manager")` with `LUA_CPATH`) still works in v0.3.1 but is deprecated and retired
after it. Don't commit `native/`. [NeoC's native-modules guide for v0.3.1](https://github.com/flying-dice/neoc/blob/v0.3.1/_docs/native-modules/neoc.md)
has the rest.

The archive's declarations, now at `native/types/service_manager.d.luau`, declare `require("service_manager")` only, so
luau-lsp rejects `require("@service_manager")` with them as they are. Leave that file as it is and give luau-lsp a copy
that also accepts the alias, in place of it:

```sh
awk '{ print } $0 == "declare require: ((path: \"service_manager\") -> service_manager)" { printf "\t& ((path: \"@service_manager\") -> service_manager)\n" }' \
  native/types/service_manager.d.luau > service_manager.alias.d.luau
```

From source (Linux or macOS): `cargo build --release` writes `target/release/libservice_manager.so` (`.dylib` on macOS); alias
it as `"service_manager": "./target/release/libservice_manager"`.

## Moving from `vnd:service_manager`

The linked module was `require("vnd:service_manager")`, built into neoc. This is the same API as a native library, so a
script changes in three places and nowhere else:

1. **How it is required.** `require("@service_manager")` through a `.luaurc` alias, as above, instead of
   `require("vnd:service_manager")`.
2. **How it is granted.** `--allow service_manager` (or `"allow": ["service_manager"]` in `neoc.json`), by the library's
   name, never `--allow @service_manager`.
3. **How a call waits.** The linked module's functions yielded while a manager ran its programs; these block the script
   until the manager has answered (see "Every call blocks"). A script that relied on other coroutines running during a
   call, or on `coroutine.wrap` around a call to keep a UI alive, runs that call to the end first. Everything else
   (options, `Service` fields, `Capabilities`, error kinds, the `NEOC_SERVICE_MANAGER=mock` switch, `mock()` seeds with
   `locked` and `broken`) is unchanged.

Nothing was dropped: every function, method and option of the linked module is here.

## Release

Releases are built by [`release.yml`](.github/workflows/release.yml), NeoC's reusable `native-module-release.yml` at
`v0.3.1`: for Linux x86-64 and arm64 and macOS arm64 and x86-64 it builds the library, checks it with that release's neoc,
packages `neoc-service_manager-<version>-<target>.tar.gz` (the library, `types/service_manager.d.luau` and
`manifest.json`) and its `.sha256`, specs each unpacked archive, and on a tag `v<version>` attaches them to the GitHub
release.

1. Set `version` in `Cargo.toml` to one not yet released, and keep `Cargo.lock` current.
2. Merge to `main` with CI green, tag `v<version>`, and push the tag. Running `release.yml` by hand against `main` is a
   packaging rehearsal that builds and checks the archives and publishes nothing.
3. Release assets already attached to older tags and releases of this repository are left where they are: a new tag adds
   assets, it never replaces or deletes the old ones. Check the repository's releases for the versions already used
   before choosing the next unused `v<version>`.

## Develop

Every check runs in the neoc module kit, the image of the NeoC version this module builds against, from the repository
root. It builds what it tests and writes reports to `bench/out/`:

```sh
kit() { docker run --rm -v "$PWD:/work" -v neoc-kit-cache:/cache ghcr.io/flying-dice/neoc-module-kit:0.3.1 "$@"; }
kit doctor --strict             # the pins and the DRY rules, as CI checks them; builds nothing
kit spec --no-bench             # every feature against the built library, run by neoc
kit spec                        # the bench against Lute, then every feature
kit spec --coverage --no-bench  # feature coverage of src/, through the features alone
kit coverage-units              # unit coverage of src/, through the unit tests alone
kit lint                        # rustfmt's default style and clippy -D warnings
kit units                       # instructions per call; add -- --save-baseline=before, then -- --baseline=before
```

`kit bench` and `kit spec` (with the bench) take the pinned Lute v1.0.0 as `LUTE=/path/to/lute` (mounted into the
container, e.g. `-v "$LUTE:/lute/lute:ro" -e LUTE=/lute/lute`); without it the kit names the remedy. The unit tests run
with `cargo test --no-default-features --lib` in the kit, and `NEOC_REGENERATE=1` rewrites the declarations after an API
change.

**Nothing in a default run asks or changes the services of the machine it runs on.** The spec runs every script with
`NEOC_SERVICE_MANAGER=mock`, the unit tests use the in-memory manager and a fake `systemctl` over a directory, and the
doc examples use `mock()`. The three tests that use the machine's real manager (`native_round_trip`,
`native_system_level_without_rights_is_permission_denied` and
`native_discovery_lists_what_the_machine_has_and_looks_each_up_again`) return at once unless
`NEOC_NATIVE_SERVICE_TESTS=1` says the machine is disposable (a CI virtual machine; they register, start, change and
remove a service of it). The reusable CI does not set it.

### Performance

`bench/bench.lua` times `list`, `get`, `start`, `stop` and `configure` on a `mock()` manager of 25 and of 2000 services
under neoc, and `bench/bench.lute.luau` does the same calls on Lute against a manager written in Luau from the mock's
documented behaviour (labels checked, the service found, a copy answered, `list` sorted); the kit refuses a result that
differs between the two. Be clear about what that is: Lute has no service manager to compare with, and a bench must not
ask the services of the machine it runs on, so this compares the work of holding services in a table, not any operating
system's manager (`systemctl`, `launchctl` and `sc.exe` are what dominate a real call). `list_small` and `get_small` are
timed and reported but not gated in `bench/kit.toml`: at 25 services they take microseconds, where the fixed cost of the
native call and the Lua collector's pacing decide the ratio, and on the development host they were over the 1.5x gate
while the same `get` on 2000 services was not. `list_large` stays gated, and is a known gap: it converts 2000 services
into Lua tables, which costs more than copying tables inside Luau, and on the development host it was between 1.4 and 1.9
times the reference across runs, so its gate fails there until that conversion is cheaper. The unit benches (`benches/units.rs`) count instructions per call of the
module's functions on the mock; there is no floor bench for the wrapped crate, because it registers real services.

## NeoC version

This module builds against NeoC v0.3.1, pinned in four places that the kit refuses to see differ: `neoc-module` and
`neoc-module-spec` in `Cargo.toml` (`tag = "v0.3.1"`, locked in `Cargo.lock`), `ci.yml` (`native-module-ci.yml@v0.3.1`
with `neoc: 0.3.1`), `release.yml` (`native-module-release.yml@v0.3.1` with `neoc: 0.3.1`) and the kit image (`:0.3.1`,
above). To move to a newer NeoC, change all of them together and run `cargo update -p neoc-module -p neoc-module-spec`,
then regenerate the declarations and run every check. The `service-manager` crate is `0.11`, and the module is Rust
edition 2024 (it uses `let` chains), so it needs Rust 1.88 or later; the kit's toolchain is 1.100.

Two agent skills come with the repository (`git clone --recurse-submodules`, or `git submodule update --init` in a
clone), linked for Claude Code from `.claude/skills/`: [neoc-module-dev](.agents/skills/neoc-module-dev/SKILL.md), how to
change a module (the story first, baselines before, numbers after), and
[fd-build](.agents/skills/fd-build/SKILL.md), how to build, starting with the Gherkin in `features/` written from the
user stories.

## Recovered from history

The linked crate (`neoc-vm-vnd-service_manager`, which shared NeoC's workspace and lock file) was moved into `_legacy/`
by commit `e8af044` ("Move everything into _legacy", a pure rename: `git diff -M --stat e8af044^ e8af044` shows no content
change) and removed from the tree once this port passed its checks. Its source is at `e8af044^`, or in the removal commit's
parent, for example:

```sh
git show e8af044^:src/lib.rs            # the API and the typed errors
git show e8af044^:src/tests.rs          # its unit tests
git show e8af044^:README.md             # how it was built and tested inside NeoC
```

## Licence

MIT or Apache-2.0, at your option, as NeoC: [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE).
