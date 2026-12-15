# Cosmopolitan Libc Integration Research & Architecture (`rust-lang/rust`)

## 1. Executive Summary & Architecture Overview

[Cosmopolitan Libc](https://github.com/jart/cosmopolitan) compiles native programs into **Actually Portable Executables (APE)**—a polyglot binary format (`MZqFpD` header) containing both x86-64 and AArch64 native machine code that executes natively without an interpreter or VM across Linux, macOS, Windows, FreeBSD, OpenBSD, NetBSD, and bare-metal BIOS.

Treating Cosmopolitan as a variant of Linux musl (`*-unknown-linux-musl`) breaks both compile-time contracts and runtime ABIs: Cosmopolitan is a distinct operating system target (`Os::Cosmo`) whose C library provides a unified `/* cosmo abi */`, resolves hundreds of OS-specific system constants at runtime in `.bss` rather than via C preprocessor literals, reverses `__xpg_strerror_r` vs `strerror_r` signatures relative to POSIX/musl assumptions in `std`, disables direct-segment ELF TLS (`-mno-tls-direct-seg-refs`), disables the x86-64 red zone (`-mno-red-zone`), and reserves `x18` and `x28` on AArch64 (`-ffixed-x18 -ffixed-x28`).

This repository explores and stages Rust-on-Cosmopolitan support across **three discrete branches** rooted on `main` (`4f84d9fac456d973d592cf3fb48db958ecf22506`, Rust `1.98.0`):

| Branch | Purpose | Primary Deliverables | Status |
|---|---|---|---|
| `cosmo/prototype` | Out-of-tree working toolchain & fat APE validation | Custom target JSONs (`cosmo-prototype/targets/`), `cosmo-prototype/scripts/cosmo-ld.py` linker wrappers, `cosmo-prototype/shim/cosmo_shim.c`, `nostd-hello.com` & `std-demo.com` fat x86-64+AArch64 APEs | Built, audited, and executed on Linux |
| `cosmo/target` | Built-in Tier 3 compiler target foundation | `Os::Cosmo`, `x86_64-unknown-cosmo`, `aarch64-unknown-cosmo`, AArch64 `x18`/`x28` inline asm guards, `std` `env_consts`, `rustdoc` & Platform Support docs, unit/UI/assembly tests | Verified (`tidy`, `rustc_target` 331/331 tests, stage-1 checks) |
| `cosmo/research` | Empirical analysis & upstream integration blueprint | `docs/cosmopolitan-integration.md` (this document) | Empirical data verified against Cosmopolitan 5.1.0 |

---

## 2. Prior Art Survey

Community efforts to target Cosmopolitan Libc from Rust include `ahgamut`'s early Rust-on-Cosmopolitan experiments, `crisidev/rust-cosmo`, `ShieldedLabs/cargo_cosmo`, and `starccy/rust-ape`. Across those projects, four architectural patterns and recurring pain points emerge:

1. **Linux-musl target spoofing (`os = "linux"`, `env = "musl"`):** Because prebuilt `rust-std` or `-Z build-std` only had `std` PAL wiring for existing Unix/Linux OSes, prior art commonly targeted custom JSON specs derived from `*-unknown-linux-musl`. Our `cosmo/prototype` branch intentionally uses this mechanism as a working bridge for stable Cargo + `-Z build-std`.
2. **Linker driver impedance mismatch:** Prior art relied either on hand-curated static archives of Cosmopolitan CRT objects (`ape.o`, `crt.o`, `ape.lds`) or wrapper scripts stripping `rustc` linker flags (`-pie`, `-Wl,-z,relro`, `-nodefaultlibs`, `--eh-frame-hdr`) before calling Cosmopolitan's GCC driver (`cosmocc` / `cosmocross`).
3. **Silent ABI & Optimization Failures (`LTO` / `codegen-units = 1`):** Prior art reports sporadic crashes or stack corruption in `std::thread::spawn` under aggressive optimization (`codegen-units = 1`, fat LTO) when masquerading as `linux-musl`. Our header audit pinpoints the exact root cause: Cosmopolitan's `pthread_attr_t` is **64 bytes** (`include/libc/thread/thread.h:130-142`) whereas `libc`'s `linux::musl` definition is **56 bytes** (`[u64; 7]`), causing an 8-byte stack buffer overflow on `MaybeUninit<libc::pthread_attr_t>` inside `std` thread spawn and stack-overflow initialization (`library/std/src/sys/thread/unix.rs:48`, `library/std/src/sys/pal/unix/stack_overflow.rs:577`).
4. **Evolution of Upstream `cosmocc` / `cosmocross`:** Modern `cosmocc` (tested here at GCC 16.2.0 / Cosmopolitan 5.1.0) ships dual-architecture `x86_64-linux-cosmo` + `aarch64-linux-cosmo` sysroots, POSIX cross-wrappers (`x86_64-unknown-cosmo-cc`, `aarch64-unknown-cosmo-cc`), `fixupobj`, `apelink` fat APE fusion, and `pecheck` verification—making clean first-class `Os::Cosmo` targets in `rustc_target` significantly simpler than legacy monolithic amalgamation scripts.

---

## 3. `rustc` & LLVM Target Integration

On branch `cosmo/target`, two Tier 3 built-in targets (`x86_64-unknown-cosmo` and `aarch64-unknown-cosmo`) are implemented on top of shared base options in `compiler/rustc_target/src/spec/base/cosmo.rs`.

### 3.1 Target Specification Invariants

| Setting | Value (`base/cosmo.rs` & arch targets) | Cosmopolitan 5.1.0 Rationale |
|---|---|---|
| `os` | `Os::Cosmo` (`"cosmo"`) | Prevents mis-compilation against Linux-only syscalls, `/proc` assumptions, and musl struct layouts |
| `families` | `cvs!["unix"]` | Keeps Unix `std::os::unix` / PAL module family routing once `cosmo` is wired |
| `dynamic_linking` / PIE | `false` / `RelocModel::Static` / `RelroLevel::None` | APE binaries and Cosmopolitan `ape.lds`/`aarch64.lds` require static non-PIE linking without RELRO |
| `crt_static_default` | `true` (`crt_static_respected: true`) | Cosmopolitan always links `libcosmo.a` statically |
| `has_thread_local` | `false` | `cosmocc` compiles with `-mno-tls-direct-seg-refs` and manages its own Thread Information Block; `std` routes to `pthread_key_create` (`library/std/src/sys/thread_local/mod.rs:38,148-151`) |
| `frame_pointer` | `FramePointer::Always` | Matches `-fno-omit-frame-pointer` for stack unwinding and `--ftrace` |
| `default_uwtable` | `true` | Supports `_Unwind_*` exception tables across Rust/C frames |
| `panic_strategy` | `PanicStrategy::Unwind` | `libcosmo.a` exports LLVM libunwind (`_Unwind_Backtrace`, `_Unwind_RaiseException`, `_Unwind_Resume`) and linker scripts keep `.eh_frame_hdr`/`.gcc_except_table` |
| `disable_redzone` (`x86_64`) | `true` | Matches `cosmocc`'s `-mno-red-zone`; Windows and signal paths do not preserve the 128-byte SysV red zone below `%rsp` |
| `features` (`aarch64`) | `"+v8a,+outline-atomics,+reserve-x18,+reserve-x28"` | Matches `-ffixed-x18 -ffixed-x28` (`x18` is Cosmopolitan's thread pointer; `x28` is reserved) |
| `exe_suffix` | `".com".into()` | Canonical APE output suffix; mirrored in `library/std/src/sys/env_consts.rs` (`EXE_SUFFIX = ".com"`, `EXE_EXTENSION = "com"`) |
| `linker_flavor` / `linker` | `LinkerFlavor::Gnu(Cc::Yes, Lld::No)` / `*-unknown-cosmo-cc` | Uses `cosmocross` GCC wrappers (`-fuse-ld=bfd`) rather than LLD |
| `no_default_libraries` | `false` | Suppresses `-nodefaultlibs` emission (`compiler/rustc_codegen_ssa/src/back/link.rs:2851-2852`) so `*-unknown-cosmo-cc` attaches CRT objects, linker scripts, and `-lcosmo` |

### 3.2 AArch64 Inline Assembly Register Guards

Marking `+reserve-x18,+reserve-x28` in target features prevents LLVM's register allocator from allocating `x18` or `x28`, but without frontend validation, user `asm!()` blocks could still clobber them. On `cosmo/target`:

- `compiler/rustc_target/src/asm/aarch64.rs` adds `target.os == Os::Cosmo` to `target_reserves_x18` so `x18`/`w18` is rejected inside inline assembly.
- A new `reserved_x28` constraint validator rejects `x28`/`w28` on `target.os == Os::Cosmo` with `"x28 is a reserved register on this target"`.
- Unit test `cosmo_aarch64_reserves_x18_and_x28` in `compiler/rustc_target/src/tests.rs` verifies `x18` and `x28` fail validation while `x0` succeeds.

### 3.3 Linker Flag Compatibility & `llvm_util` Notes

- **Direct `cosmocross` invocation:** Probing `x86_64-unknown-cosmo-cc` directly showed it **accepts** `-nodefaultlibs`, while **rejecting** `-nostdlib`, `-pie`, `-r`, `-shared`, `-mred-zone`, and `-fsanitize=thread`. Setting `RelocModel::Static` + `position_independent_executables: false` + `static_position_independent_executables: false` keeps `GccLinker::set_output_kind` (`compiler/rustc_codegen_ssa/src/back/linker.rs`) from passing `-pie`.
- **`--eh-frame-hdr` emission:** `GccLinker::add_eh_frame_header` (`compiler/rustc_codegen_ssa/src/back/linker.rs:929`) emits `--eh-frame-hdr`, which matches `.eh_frame_hdr` placement in `ape.lds`/`aarch64.lds` and works with `libcosmo.a`'s LLVM libunwind.
- **`-Zfixed-x18` & `f128` math:** `compiler/rustc_codegen_llvm/src/llvm_util.rs:641` applies `-Zfixed-x18`; setting `+reserve-x18,+reserve-x28` directly in `aarch64_unknown_cosmo.rs` avoids needing manual `-Z` flags. In `llvm_util.rs:421`, `has_reliable_f128_math` checks `(target_arch, target_os)` and `*target_env == Env::Musl => false`; as Cosmopolitan matures to `std`, `Os::Cosmo` should be audited explicitly for quad-precision `f128` builtins in `libcosmo.a`.
- **LLVM Target Triples:** Setting `llvm_target: "x86_64-unknown-cosmo"` and `"aarch64-unknown-cosmo"` passes `#![no_core]` `--emit=asm` cleanly with matching data layouts (`compiler/rustc_target/src/spec/targets/x86_64_unknown_cosmo.rs` and `compiler/rustc_target/src/spec/targets/aarch64_unknown_cosmo.rs` on `cosmo/target`), while full upstream LLVM support should register `Cosmo` as an `llvm::Triple::OSType` so `llvm-project` Clang/sanitizer/compiler-rt queries recognize it natively.

---

## 4. `libc` Crate & Cosmopolitan ABI Boundary

Inspecting Cosmopolitan 5.1.0 headers (`/home/antigravity/cosmocc/include/libc/`) alongside `libc` v0.2.189 (`src/unix/linux_like/linux/musl/`) revealed why **musl ABI reuse is fundamentally unsound** and must be replaced with dedicated `target_os = "cosmo"` bindings in `rust-lang/libc`.

### 4.1 Compile-Time vs. Runtime System Constants (`syscons`)

Because a single APE binary runs across Linux, Windows, macOS, FreeBSD, OpenBSD, and NetBSD—all with conflicting numeric constants for signals, socket options, clock IDs, and `fcntl` flags—Cosmopolitan splits POSIX constants into two categories across **100 non-internal headers** in `include/libc/sysv/consts/`:

- **492 true runtime-resolved `extern` symbols** (`.bss` globals in `libcosmo.a` populated during startup initialization in `cosmo`'s CRT): includes `CLOCK_MONOTONIC`, `SOL_SOCKET`, `SO_REUSEADDR`, and `AF_INET6`.
- **998 compile-time `#define` constants** normalized across OSes inside `sysv/consts/*.h` (such as `O_CREAT = 0x40`, `AF_INET = 2`, `AF_UNIX = 1`), plus **97 `E*` errno `#define`s** in `include/libc/errno.h` (`EAGAIN = 11`, `EINVAL = 22`).
- **Architecture variance even within `#define`s:** In `include/libc/sysv/consts/o.h`, `O_DIRECTORY`, `O_NOFOLLOW`, `O_DIRECT`, and `O_LARGEFILE` have different numeric values between `x86_64` and `aarch64`.

**Consequence for `libc`:** Standard Rust `pub const SOL_SOCKET: c_int = ...` declarations are invalid for runtime-resolved syscons. In `libc` for `target_os = "cosmo"`, those 492 constants must be declared as `extern "C" { pub static ...: c_int; }` (or wrapped by `#[inline]` accessors where constness is not required by callers), matching Cosmopolitan's own ABI.

### 4.2 Exact Struct ABI Divergences (`libc` v0.2.189 Musl vs. Cosmopolitan 5.1.0 `/* cosmo abi */`)

| Type | Cosmopolitan 5.1.0 (`/* cosmo abi */`) | `libc` v0.2.189 Linux musl | Impact on `std` when spoofing `linux-musl` |
|---|---|---|---|
| `pthread_attr_t` | **64 bytes** (`include/libc/thread/thread.h:130-142`) | **56 bytes** (`[u64; 7]`) | **8-byte stack overflow** in `pthread_attr_init` (`library/std/src/sys/thread/unix.rs:48`) and `pthread_getattr_np` (`library/std/src/sys/pal/unix/stack_overflow.rs:577`) |
| `struct sigaction` | **32 bytes** (`sa_flags` `u32` at `+8`, `sa_restorer` at `+16`, `sa_mask` `u64` at `+24`) | **152 bytes** (`sa_mask` 128 B at `+8`, `sa_flags` at `+136`) | Signal handler registration & mask manipulation read/write wrong offsets |
| `struct stat` | Unified `/* cosmo abi */` (144 B layout aligned to x86-64 field offsets) | Differs between x86-64 and AArch64 (`st_mode` `+16` vs `+24`, `st_nlink` `u32` vs `u64`) | Happily aligns at key `std` fields on `x86_64`, **breaks on `aarch64`** |
| `struct termios` | Omits `c_line`; **`NCCS = 20`** | Includes `c_line`; **`NCCS = 32`** | Terminal flag structs overrun buffer on `tcgetattr`/`tcsetattr` |

### 4.3 The `__xpg_strerror_r` Signature Inversion

In `include/libc/str/str.h:116-117`, Cosmopolitan defines:
```c
errno_t strerror_r(int, char *, size_t) libcesque;       // XSI int return
char *__xpg_strerror_r(int, char *, size_t) libcesque;   // GNU char* return
```
By contrast, Rust's `library/std/src/sys/io/error/unix.rs:168-178` binds `link_name = "__xpg_strerror_r"` expecting XSI `c_int` return semantics (`0` on success, `< 0` triggers `panic!("strerror_r failure")` at line 178). Without overriding `__xpg_strerror_r`—or gating `target_os = "cosmo"` to bind `strerror_r` directly—formatting OS errors (`std::io::Error`) reads a `char *` pointer interpreted as `c_int`. In `cosmo/prototype`, `cosmo-prototype/shim/cosmo_shim.c` isolates this in a single shim object linked ahead of `-lcosmo` (overriding `libcosmo.a`'s `__xpg_strerror_r.o`), and in `std-demo.com` formatting `NotFound` then cleanly produced `"No such file or directory (os error 2)"`.

---

## 5. `std` PAL & Runtime Subsystem Audit

Auditing `library/std/src/sys/`, `library/unwind/src/lib.rs`, and `library/std_detect/` on `main` shows how cleanly `target_os = "cosmo"` maps to existing Unix PAL infrastructure and where `#[cfg(target_os = "cosmo")]` changes are required before flipping `std: Some(true)`:

| Subsystem | Upstream `main` Path & Lines | Current Behavior (`linux-musl` vs Unix default) | Required `target_os = "cosmo"` Action |
|---|---|---|---|
| Env constants | `library/std/src/sys/env_consts.rs` | Added on `cosmo/target` (`EXE_SUFFIX = ".com"`, `EXE_EXTENSION = "com"`) | Already added in `cosmo/target` (carry forward when wiring `std`) |
| PAL selection | `library/std/src/sys/pal/mod.rs` | `target_family = "unix"` falls through to `pal/unix` | Compatible once `libc` types and Unix PAL sub-gates match |
| Thread-local storage | `library/std/src/sys/thread_local/mod.rs:38,148-151` | With `has_thread_local: false`, selects `os` (`pthread_key_create`) | Already safe; `libcosmo.a` defines `pthread_key_create` (`T`) |
| Futex & thread parking | `library/std/src/sys/pal/unix/futex.rs:2-8,70-75,103-116`, `library/std/src/sys/sync/thread_parking/mod.rs:3-15`, `library/std/src/sys/sync/mutex/mod.rs` | Calls `libc::syscall(libc::SYS_futex, ...)` for `linux`/`android` | Gate `cosmo` to use `cosmo_futex_wait` / `cosmo_futex_wake` (`include/libc/cosmo.h`), avoiding Linux-only `SYS_futex` on non-Linux hosts |
| Stack overflow guard | `library/std/src/sys/pal/unix/stack_overflow.rs:107,310,363,577` | Reads `(*info).si_addr()`, calls `getauxval(AT_MINSIGSTKSZ)`, allocates `MaybeUninit<libc::pthread_attr_t>` | Fix `pthread_attr_t` via `libc`, guard null `siginfo_t*` / host signal differences, guard Linux-only `AT_MINSIGSTKSZ` |
| Thread spawn | `library/std/src/sys/thread/unix.rs:48` | Allocates `MaybeUninit<libc::pthread_attr_t>` for `pthread_attr_init` | Resolved automatically once `libc` defines 64-byte `cosmo` `pthread_attr_t` |
| I/O `error_string` | `library/std/src/sys/io/error/unix.rs:168-178` | Links `__xpg_strerror_r` expecting XSI `c_int` | Bind `strerror_r` directly for `target_os = "cosmo"` |
| `current_exe()` | `library/std/src/sys/paths/unix.rs:263` | Reads `"/proc/self/exe"` on Linux | Call Cosmopolitan `GetProgramExecutableName()` (`T` in `libcosmo.a`) for cross-OS accuracy |
| Process spawning | `library/std/src/sys/process/unix/unix.rs:78,608-638` | `SOCK_SEQPACKET` pair on Linux; `posix_spawn_file_actions_addchdir_np` | Exclude Linux-specific `SOCK_SEQPACKET` pidfd path unless supported; verify `posix_spawn`/`fork` paths on `cosmo` |
| Time | `library/std/src/sys/pal/unix/time.rs:81-107` | Calls `libc::clock_gettime(clock, ...)` | Compatible once `libc` resolves runtime `CLOCK_*` extern symbols |
| Randomness | `library/std/src/sys/random/mod.rs:22-29,119-124` | Dispatches by `target_os` to `arc4random` or `getrandom` | Add `target_os = "cosmo"` to `arc4random` (`arc4random_buf` in `libcosmo.a`) or `getrandom` (`getentropy`/`getrandom` in `libcosmo.a`) |
| Networking & FS | `library/std/src/sys/net/connection/socket/unix.rs`, `library/std/src/sys/fs/unix.rs`, `library/std/src/sys/env/unix.rs`, `library/std/src/sys/alloc/unix.rs` | POSIX sockets, files, env, and `malloc`/`realloc`/`calloc` | Gate Linux-only socket flags; depend on Cosmopolitan `struct stat`, `O_*`, and runtime syscon bindings in `libc` |
| Unwinding | `library/unwind/src/lib.rs:137-213` | `#[link]` rules keyed per OS (`target_os = "linux"`, etc.) | Add `target_os = "cosmo"` arm; `libcosmo.a` provides `_Unwind_Backtrace`, `_Unwind_RaiseException`, `_Unwind_Resume` |
| CPU feature detection | `library/std_detect/src/detect/os/linux/mod.rs`, `library/std_detect/src/detect/os/linux/aarch64.rs`, `library/std_detect/src/detect/os/linux/auxvec.rs:71-144` | Uses `libc::getauxval(AT_HWCAP)` / `/proc/self/auxv` | Must not assume Linux `/proc/self/auxv` on Windows/macOS/BSD; gate with `IsLinux()` (`__hostos`) or CPUID/portable OS queries |

---

## 6. Empirical Validation Findings

All prototype measurements and compiler checks were recorded on a Linux x86-64 VM (`Linux 6.18.65`, 2 vCPU, 7.8 GiB RAM) using host Rust `1.100.0` (`0ef1bc386 2026-11-09`), repository base `4f84d9fac4` (Rust `1.98.0`), and `cosmocc (GCC) 16.2.0` (Cosmopolitan 5.1.0, `__COSMOPOLITAN__ = 501000000`).

### 6.1 `cosmocc` Toolchain & Assimilation Observations

- **APE host assimilation requirement:** Out of the box, **64 host binaries** inside `cosmocc` carry unassimilated `MZqFpD` APE headers. On Linux hosts without `binfmt_misc` APE registration, `cosmocc`'s internal `posix_spawnp` calls to `as`/`ld` fail with `ENOEXEC` until each binary is assimilated via `/bin/sh "$f" --assimilate` (`cosmo-prototype/scripts/assimilate-cosmocc.sh` on `cosmo/prototype`).
- **Observed C probe `BUILDLOG` flags (`cosmocc -o /tmp/cosmo_probe /tmp/cosmo_probe.c`):**
  - `x86_64` compile: `tlscc x86_64-linux-cosmo-gcc` with `-D__COSMOPOLITAN__ -D__COSMOCC__ -D__FATCOSMOCC__ -include libc/integral/normalize.inc -fportcosmo -fno-semantic-interposition -fno-optimize-sibling-calls -mno-omit-leaf-frame-pointer -fno-schedule-insns2 -mno-tls-direct-seg-refs -fpatchable-function-entry=18,16 -fno-inline-functions-called-once -DFTRACE -DSYSDEBUG -fno-pie -nostdinc -mno-red-zone -fno-omit-frame-pointer`.
  - `aarch64` compile: `aarch64-linux-cosmo-gcc` with `-ffixed-x18 -ffixed-x28 -fpatchable-function-entry=7,6 -fsigned-char -fno-omit-frame-pointer` (plus shared Cosmopolitan portability/ftrace flags).
  - Link & bundle: `<arch>-linux-cosmo-gcc` links CRT objects (`ape.o crt.o` on `x86_64`, `crt.o` on `aarch64`) with `-static -nostdlib -no-pie -fuse-ld=bfd -Wl,-z,noexecstack -Wl,-z,norelro -Wl,--gc-sections -Wl,-T,.../{ape,aarch64}.lds` and page-size flags (`common-page-size=4096`/`16384`, `max-page-size=16384`) + `-lcosmo`, followed by `fixupobj`, `apelink -V -1 -l ape-x86_64.elf -l ape-aarch64.elf -M ape-m1.c -o <out>`, and `pecheck <out>`.
- **Nightly/Bootstrap CLI note:** In Rust `1.100.0`, `cargo` requires `RUSTC_BOOTSTRAP=1` + `-Z json-target-spec` (in addition to `-Z build-std=...`) for out-of-tree `.json` specs, whereas direct `rustc` invocations require `-Z unstable-options` (not `-Z json-target-spec`).

### 6.2 Fat APE Rust Prototype Measurements (`cosmo/prototype`)

Executing `cosmo-prototype/scripts/build-and-test.sh` built, audited, and ran both fat x86-64 + AArch64 APE binaries:

| Artifact | x86-64 ELF | AArch64 ELF | Fat APE (`.com`) | Verification & Audited Behavior |
|---|---|---|---|---|
| `nostd-hello.com` | `436,022` B | `321,462` B | `694,997` B | Passes `pecheck`; `0` AArch64 instructions touching `x18`/`w18`/`x28`/`w28`; executes and prints `cosmo hostos=0x1 (IsLinux=1 IsWindows=0 IsXnu=0)` |
| `std-demo.com` | `1,266,214` B | `1,145,430` B | `1,933,914` B | Passes `pecheck`; `0` `x18`/`w18`/`x28`/`w28` refs across 10 audited Rust symbols; executes all 8 `std` checks + `--strace` |

All 8 runtime checks inside `std-demo.com` succeeded:
1. `env::args()` and `println!`
2. Heap allocation (`HashMap` + `Vec`, `sum_sq=385`)
3. Multi-threading: 4 `std::thread::spawn` threads sharing `Arc<Mutex<_>>` joined (`total=100`)
4. File I/O (`fs::write` + `fs::read_to_string` + `fs::remove_file`)
5. OS error formatting via `cosmo_shim.c`: `io::ErrorKind::NotFound` formatted as `"No such file or directory (os error 2)"`
6. Clocks & sleep (`Instant::now()`, `thread::sleep(5ms)` -> `elapsed=5.118503ms`, `SystemTime::now()`)
7. Stack unwinding (`panic::catch_unwind` returned `caught=true`). Notably, LLVM `libunwind` printed `libunwind: EHHeaderParser::decodeTableEntry: bad fde: FDE has zero length` 19 times to stderr while scanning GNU BFD `ld`-emitted `.eh_frame_hdr` entries before completing the unwind cleanly—an actionable FDE/linker-script compatibility detail for upstreaming
8. Cosmopolitan introspection (`__hostos` / `IsLinux=true`, `GetProgramExecutableName()`) plus `--strace` logging `GetProgramExecutableName()`, `openat()`, `fstat()`, `GetSymbolTableFromZip()`, and `sys_getrandom()`.

### 6.3 Built-in Target Verification (`cosmo/target`)

- `./x test tidy --set llvm.download-ci-llvm=false` passed (`fmt check`, `tidy: All tidy checks succeeded`, `x.py completions check`, `x.py help check`).
- Stage-0 `cargo test -p rustc_target` passed all **331 unit tests** (`0 failed`, `0` doctests), including `spec::tests::x86_64_unknown_cosmo`, `spec::tests::aarch64_unknown_cosmo`, `tests::cosmo_targets_spec_properties`, and `tests::cosmo_aarch64_reserves_x18_and_x28`.
- `./x check compiler/rustc_session compiler/rustc_codegen_ssa --stage 1 --set llvm.download-ci-llvm=false` and `./x check src/tools/rustdoc --stage 1 --set llvm.download-ci-llvm=false` exited `0`.
- Verified `src/tools/tier-check/src/main.rs` table-line matching extracts both `aarch64-unknown-cosmo` and `x86_64-unknown-cosmo` from `src/doc/rustc/src/platform-support.md`.

---

## 7. Phased Upstream Roadmap

1. **Phase A — Tier 3 `no_std` Compiler Support (`rust-lang/rust` & `llvm-project`):**
   - Land `llvm::Triple::Cosmo` in `llvm-project` so Clang/LLVM target parsing matches `*-unknown-cosmo`.
   - Upstreaming equivalent of branch `cosmo/target`: `Os::Cosmo`, `x86_64-unknown-cosmo`, `aarch64-unknown-cosmo` (`+reserve-x18,+reserve-x28`, `disable_redzone: true`, `has_thread_local: false`, `FramePointer::Always`, `RelocModel::Static`, `exe_suffix: ".com"`), AArch64 inline assembly guards for `x18`/`x28`, `rustdoc` OS mapping, and `env_consts`.
2. **Phase B — `rust-lang/libc` Cosmopolitan Bindings:**
   - Add `cosmo` module under `libc` (`target_os = "cosmo"`) modeling Cosmopolitan 5.1.0 `/* cosmo abi */` structs (`64`-byte `pthread_attr_t`, `32`-byte `sigaction`, unified `stat` matching x86-64/aarch64, `termios` with `NCCS = 20`).
   - Declare all runtime-resolved syscons as `extern "C" { static ...: c_int; }` while keeping compile-time `#define`s (arch-qualified for `consts/o.h` `O_*` flags) as `pub const`.
3. **Phase C — `library/std`, `library/unwind`, and `library/std_detect`:**
   - Replace Linux-specific `SYS_futex` / `/proc/self/exe` / `__xpg_strerror_r` assumptions under `target_os = "cosmo"` with `cosmo_futex_*`, `GetProgramExecutableName()`, `strerror_r`, and `arc4random_buf`/`getrandom`.
   - Guard `stack_overflow.rs` (`siginfo_t*` null checks, `AT_MINSIGSTKSZ`), add `target_os = "cosmo"` to `library/unwind/src/lib.rs`, investigate eliminating the GNU BFD `.eh_frame_hdr` zero-length FDE diagnostic in LLVM `libunwind`, and avoid Linux-only `/proc/self/auxv` assumptions in `std_detect`.
   - Flip `TargetMetadata::std` to `Some(true)` once `library/std` passes cross-OS tests.
4. **Phase D — Tooling, Cargo Workflow & Multi-OS CI Matrix:**
   - Integrate `cosmocc` / `cosmocross` toolchain discovery (`cc` crate & Cargo) and optional fat APE `apelink` + `fixupobj` + `pecheck` packaging hooks so `cargo build` can directly produce fused dual-arch `.com` binaries.
   - Validate test binaries in CI across Linux x86-64, Linux/QEMU AArch64, Windows, macOS, and FreeBSD runners.
