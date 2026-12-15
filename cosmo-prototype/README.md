# Cosmopolitan Libc Rust Fat APE Prototype

This prototype builds `no_std` and full `std` Rust binaries as **Actually Portable Executables (APEs)** carrying both `x86_64` and `aarch64` native ELF payloads linked statically against Cosmopolitan Libc (`cosmocc`), fused with `apelink` and validated with `pecheck`.

## Prerequisites

1. Download and extract `cosmocc` (tested with `cosmocc` 5.1.0 / GCC 16.2.0) outside the repository, e.g. `/home/antigravity/cosmocc`:
   ```bash
   mkdir -p /home/antigravity/cosmocc
   curl -fSLo /tmp/cosmocc.zip https://cosmo.zip/pub/cosmocc/cosmocc.zip
   unzip -q /tmp/cosmocc.zip -d /home/antigravity/cosmocc
   rm -f /tmp/cosmocc.zip
   ```
2. Assimilate the APE host tools inside `cosmocc` if the build host does not register APE `binfmt_misc` (otherwise `gcc` spawning `as`/`ld` via `posix_spawnp` fails with `ENOEXEC`):
   ```bash
   ./cosmo-prototype/scripts/assimilate-cosmocc.sh
   ```
3. Ensure `rust-src` is installed on the active Rust toolchain (`rustup component add rust-src`).

## Building and Running

```bash
./cosmo-prototype/scripts/build-and-test.sh
```

This script:
- Compiles `shim/cosmo_shim.c` (`__xpg_strerror_r` XSI adapter) for both architectures.
- Builds `examples/nostd-hello` (`-Z json-target-spec -Z build-std=core`) for `x86_64` and `aarch64` and fuses `out/nostd-hello.com` (694,997 bytes).
- Builds `examples/std-demo` (`-Z json-target-spec -Z build-std=core,alloc,std,panic_unwind`) for `x86_64` and `aarch64` and fuses `out/std-demo.com` (1,933,914 bytes).
- Runs `pecheck` on both fat `.com` binaries and verifies `aarch64` Rust code never touches Cosmopolitan's reserved `x18`/`x28` registers.
- Executes `out/nostd-hello.com`, `out/std-demo.com`, and `out/std-demo.com --strace`.

Note: On `rustc 1.100.0`, custom `.json` target specs require `RUSTC_BOOTSTRAP=1` and `-Z json-target-spec` (handled automatically by `build-and-test.sh`).

## Key Design Notes & Caveats

- **Target JSON personality (`os: "linux", env: "musl"`):** Allows upstream `libc` and `std` to build unmodified via `-Z build-std`. **Caveat:** Because `rustc`/`libc` bake Linux compile-time constants (`EINTR`, `SOL_SOCKET`, `CLOCK_MONOTONIC`, `O_CREAT`, etc.) while Cosmopolitan resolves non-Linux host constants at runtime, full `std` without a runtime ABI translation shim is Linux-accurate at runtime (even though the fat binary format is valid APE for all OSes).
- **Thread-locals disabled (`has-thread-local: false`):** Avoids ELF segment/TLS relocations incompatible with Cosmopolitan (`-mno-tls-direct-seg-refs`), directing `std` to `pthread_key_create`.
- **AArch64 register reservation (`+reserve-x18,+reserve-x28`):** Prevents LLVM from allocating Cosmopolitan's thread pointer (`x18`) or reserved register (`x28`) as scratch GPRs.
- **x86_64 red-zone disabled (`disable-redzone: true`):** Matches `cosmocc`'s `-mno-red-zone` for multi-OS stack safety.
- **`__xpg_strerror_r` shim:** Cosmopolitan defines `__xpg_strerror_r` with the GNU `char *` return contract while `std` expects XSI `int`; `shim/cosmo_shim.c` delegates `__xpg_strerror_r` to Cosmopolitan's XSI `strerror_r`.
- **Build flags:** Avoid `codegen-units = 1` and `lto = "fat"` with `std` on Cosmopolitan.
