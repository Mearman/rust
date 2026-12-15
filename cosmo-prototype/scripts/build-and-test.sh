#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
PROTO_DIR="$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)"
export COSMOCC="${COSMOCC:-/home/antigravity/cosmocc}"
export PATH="$SCRIPT_DIR:$COSMOCC/bin:$PATH"
export RUSTC_BOOTSTRAP=1

OUT_DIR="$PROTO_DIR/out"
SHIM_DIR="$PROTO_DIR/shim"
mkdir -p "$OUT_DIR"

echo "==> 1. Compiling C compatibility shim for x86_64 and aarch64"
"$COSMOCC/bin/tlscc" "$COSMOCC/bin/x86_64-linux-cosmo-gcc" \
    -D__COSMOPOLITAN__ -D__COSMOCC__ \
    -include libc/integral/normalize.inc \
    -fportcosmo -fno-semantic-interposition \
    -mno-tls-direct-seg-refs -mno-red-zone -fno-pie -fno-omit-frame-pointer \
    -nostdinc -isystem "$COSMOCC/include" \
    -O2 -c "$SHIM_DIR/cosmo_shim.c" -o "$SHIM_DIR/cosmo_shim_x86_64.o"
"$COSMOCC/bin/fixupobj" "$SHIM_DIR/cosmo_shim_x86_64.o"

"$COSMOCC/bin/aarch64-linux-cosmo-gcc" \
    -D__COSMOPOLITAN__ -D__COSMOCC__ \
    -include libc/integral/normalize.inc \
    -fportcosmo -fno-semantic-interposition \
    -ffixed-x18 -ffixed-x28 -fsigned-char -fno-pie -fno-omit-frame-pointer \
    -nostdinc -isystem "$COSMOCC/include" \
    -O2 -c "$SHIM_DIR/cosmo_shim.c" -o "$SHIM_DIR/cosmo_shim_aarch64.o"
"$COSMOCC/bin/fixupobj" "$SHIM_DIR/cosmo_shim_aarch64.o"

check_aarch64_regs() {
    local elf="$1"
    local sym_pattern="$2"
    echo "==> Auditing aarch64 reserved registers (x18/x28) in $elf ($sym_pattern)"
    python3 - "$COSMOCC/bin/aarch64-linux-cosmo-objdump" "$elf" "$sym_pattern" <<'PY'
import re, subprocess, sys

objdump, elf, pat = sys.argv[1], sys.argv[2], sys.argv[3]
nm_bin = objdump.replace("-objdump", "-nm")
nm_out = subprocess.check_output([nm_bin, elf], text=True)
matched = []
for line in nm_out.splitlines():
    parts = line.split()
    if len(parts) >= 3 and parts[1] in ("T", "t", "W", "w") and re.search(pat, parts[2]):
        matched.append(parts[2])

if not matched:
    print(f"error: no symbols matching {pat} found in {elf}", file=sys.stderr)
    sys.exit(1)

bad = []
for sym in matched[:10]:
    dis = subprocess.check_output([objdump, "-d", f"--disassemble={sym}", elf], text=True)
    for line in dis.splitlines():
        if re.search(r"\b[xw](18|28)\b", line):
            bad.append(f"{sym}: {line.strip()}")

if bad:
    print("FAIL: unauthorized x18/x28 register use in Rust code:", file=sys.stderr)
    for b in bad[:20]:
        print(" ", b, file=sys.stderr)
    sys.exit(1)

print(f"OK: audited {min(len(matched), 10)} Rust symbols (e.g. {matched[0]}); 0 references to x18/w18/x28/w28")
PY
}

link_fat_ape() {
    local x86_elf="$1"
    local arm_elf="$2"
    local out_ape="$3"
    "$COSMOCC/bin/apelink" \
        -V -1 \
        -l "$COSMOCC/bin/ape-x86_64.elf" \
        -l "$COSMOCC/bin/ape-aarch64.elf" \
        -M "$COSMOCC/bin/ape-m1.c" \
        -o "$out_ape" \
        "$x86_elf" "$arm_elf"
    chmod +x "$out_ape"
    "$COSMOCC/bin/pecheck" "$out_ape"
    local magic
    magic="$(head -c 6 "$out_ape")"
    if [ "$magic" != "MZqFpD" ] && [ "$magic" != "jartsr" ]; then
        echo "error: $out_ape missing APE magic (got $magic)" >&2
        exit 1
    fi
}

echo "==> 2. Building no_std Rust APE (x86_64 + aarch64)"
NOSTD_DIR="$PROTO_DIR/examples/nostd-hello"
unset COSMO_SHIM_OBJ || true
cargo build --manifest-path "$NOSTD_DIR/Cargo.toml" --release \
    --target "$PROTO_DIR/targets/x86_64-unknown-linux-cosmo.json" \
    -Z json-target-spec -Z build-std=core
cargo build --manifest-path "$NOSTD_DIR/Cargo.toml" --release \
    --target "$PROTO_DIR/targets/aarch64-unknown-linux-cosmo.json" \
    -Z json-target-spec -Z build-std=core

NOSTD_X86="$NOSTD_DIR/target/x86_64-unknown-linux-cosmo/release/nostd-hello"
NOSTD_ARM="$NOSTD_DIR/target/aarch64-unknown-linux-cosmo/release/nostd-hello"
NOSTD_COM="$OUT_DIR/nostd-hello.com"
link_fat_ape "$NOSTD_X86" "$NOSTD_ARM" "$NOSTD_COM"
check_aarch64_regs "$NOSTD_ARM" "main|nostd_hello"

echo "==> 3. Building full std Rust APE (x86_64 + aarch64)"
STD_DIR="$PROTO_DIR/examples/std-demo"
COSMO_SHIM_OBJ="$SHIM_DIR/cosmo_shim_x86_64.o" \
    cargo build --manifest-path "$STD_DIR/Cargo.toml" --release \
    --target "$PROTO_DIR/targets/x86_64-unknown-linux-cosmo.json" \
    -Z json-target-spec -Z build-std=core,alloc,std,panic_unwind
COSMO_SHIM_OBJ="$SHIM_DIR/cosmo_shim_aarch64.o" \
    cargo build --manifest-path "$STD_DIR/Cargo.toml" --release \
    --target "$PROTO_DIR/targets/aarch64-unknown-linux-cosmo.json" \
    -Z json-target-spec -Z build-std=core,alloc,std,panic_unwind

STD_X86="$STD_DIR/target/x86_64-unknown-linux-cosmo/release/std-demo"
STD_ARM="$STD_DIR/target/aarch64-unknown-linux-cosmo/release/std-demo"
STD_COM="$OUT_DIR/std-demo.com"
link_fat_ape "$STD_X86" "$STD_ARM" "$STD_COM"
check_aarch64_regs "$STD_ARM" "std_demo.*main|std_demo"

echo "==> 4. Executing nostd-hello.com"
"$NOSTD_COM"

echo "==> 5. Executing std-demo.com"
"$STD_COM"

echo "==> 6. Executing std-demo.com --strace (first 25 trace lines)"
strace_out="$("$STD_COM" --strace 2>&1)"
echo "$strace_out" | head -n 25
if ! echo "$strace_out" | grep -q "SYS"; then
    echo "error: --strace did not emit Cosmopolitan SYS trace lines" >&2
    exit 1
fi
if ! echo "$strace_out" | grep -q "catch_unwind = ok"; then
    echo "error: --strace run did not complete std-demo checks" >&2
    exit 1
fi

echo "==> 7. Artifact summary"
ls -lh "$NOSTD_X86" "$NOSTD_ARM" "$NOSTD_COM" "$STD_X86" "$STD_ARM" "$STD_COM"
echo "ALL COSMO PROTOTYPE CHECKS PASSED"
