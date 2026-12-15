# `*-unknown-cosmo`

**Tier: 3**

Targets for [Cosmopolitan Libc] Actually Portable Executables (APE).

[Cosmopolitan Libc]: https://github.com/jart/cosmopolitan

Target triplets available so far:

- `x86_64-unknown-cosmo`
- `aarch64-unknown-cosmo`

## Target maintainers

- Mearman (placeholder maintainer entry for local branch)

## Requirements

These targets only support cross-compilation (`no_std` / `core` + `alloc` initially; `std` is not yet wired to Cosmopolitan's runtime system-constant and struct ABI layer).

Key target invariants enforced by `rustc`:

- **Static non-PIE ELF linking:** Cosmopolitan APE binaries are statically linked without PIE (`RelocModel::Static`, `RelroLevel::None`, `crt_static_default: true`), producing `.com` outputs ready for post-link `fixupobj` and fat fusion via `apelink`.
- **No native ELF TLS (`has_thread_local: false`):** Cosmopolitan compiles with `-mno-tls-direct-seg-refs` and manages its own Thread Information Block, so native ELF TLS cannot be emitted.
- **x86-64 red zone disabled (`disable_redzone: true`):** Matches `cosmocc`'s `-mno-red-zone` because Windows and certain OS signal paths do not preserve the System V red zone.
- **AArch64 reserved registers (`+reserve-x18,+reserve-x28`):** Cosmopolitan uses `x18` as its thread pointer and reserves `x28`; `rustc` marks both unavailable to LLVM and rejects them in `asm!`.
- **Frame pointers preserved (`frame_pointer: FramePointer::Always`):** Supports Cosmopolitan stack unwinding and `--ftrace`.

Linking requires the [`cosmocc`](https://cosmo.zip/pub/cosmocc/) toolchain (`x86_64-unknown-cosmo-cc` / `aarch64-unknown-cosmo-cc`), with host APE binaries assimilated if the host kernel lacks `binfmt_misc` APE registration.

## Building the targets

You can build Rust with support for these targets by adding them to `target` in `bootstrap.toml`:

```toml
[build]
build-stage = 1
target = ["x86_64-unknown-cosmo", "aarch64-unknown-cosmo"]
```

## Building Rust programs

Rust does not ship pre-compiled artifacts for these targets. Build `core` (and `alloc`) from source via `-Z build-std=core,alloc` or build a custom stage 1 toolchain as shown above.

To produce a single fat x86-64 + ARM64 APE binary from both outputs, fuse the linked ELFs with Cosmopolitan's `apelink` and validate with `pecheck`:

```sh
apelink -V -1 \
  -l ape-x86_64.elf -l ape-aarch64.elf -M ape-m1.c \
  -o app.com app_x86_64.com app_aarch64.com
pecheck app.com
```

## Testing

Single-architecture ELFs (`.com.dbg` / `.elf`) and fat APE binaries can be executed on Linux (natively for `x86_64`, or under `qemu-aarch64` for `aarch64`) and across other OSes supported by Cosmopolitan. Running the Rust test suite is not supported yet.

## Cross-compilation toolchains and C code

C and C++ dependencies compiled via `cc` should use `x86_64-unknown-cosmo-cc` / `aarch64-unknown-cosmo-cc` (or `cosmocc`) so Cosmopolitan's integral normalization headers (`libc/integral/normalize.inc`), ABI structs, and `-ffixed-x18 -ffixed-x28` / `-mno-tls-direct-seg-refs` / `-mno-red-zone` flags match Rust-generated code.
