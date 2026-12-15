#!/usr/bin/env python3
"""Linker wrapper reconciling rustc's GNU-CC link invocation with Cosmopolitan Libc."""

import os
import shlex
import subprocess
import sys


STRIP_EXACT = {
    "-pie",
    "-static-pie",
    "-shared",
    "-nodefaultlibs",
    "-nostdlib",
    "-m64",
    "-Wl,-Bdynamic",
    "-Wl,-Bstatic",
    "-Wl,-z,relro",
    "-Wl,-z,now",
    "-Wl,-z,relro,-z,now",
    "-Wl,-z,noexecstack",
    "-Wl,--as-needed",
    "-Wl,--no-as-needed",
    "-Wl,--no-undefined-version",
    "-Wl,--fix-cortex-a53-843419",
    "-Wl,--gc-sections",
    "-lc",
    "-lm",
    "-lpthread",
    "-ldl",
    "-lrt",
    "-lutil",
    "-lgcc",
    "-lgcc_s",
    "-lunwind",
    "-l:libunwind.a",
    "-l:libc.a",
    "-l:libpthread.a",
    "-l:libgcc.a",
    "-l:libgcc_s.so.1",
}

STRIP_PREFIXES = (
    "-Wl,--version-script=",
    "-Wl,--dynamic-list=",
    "-Wl,-rpath",
)


def expand_args(argv):
    expanded = []
    for arg in argv:
        if arg.startswith("@") and len(arg) > 1:
            rsp_path = arg[1:]
            if os.path.isfile(rsp_path):
                with open(rsp_path, "r", encoding="utf-8", errors="surrogateescape") as f:
                    content = f.read()
                for line in content.splitlines():
                    line = line.strip()
                    if not line:
                        continue
                    # rustc writes one quoted/escaped argument per line
                    parts = shlex.split(line)
                    expanded.extend(expand_args(parts))
                continue
        expanded.append(arg)
    return expanded


def detect_arch(argv0):
    env_arch = os.environ.get("COSMO_ARCH", "").strip()
    if env_arch in ("x86_64", "aarch64"):
        return env_arch
    name = os.path.basename(argv0)
    if "aarch64" in name or "arm64" in name:
        return "aarch64"
    return "x86_64"


def main():
    cosmo = os.environ.get("COSMOCC", "/home/antigravity/cosmocc")
    arch = detect_arch(sys.argv[0])
    args = expand_args(sys.argv[1:])

    filtered = []
    output_path = None
    skip_next_for_output = False

    for arg in args:
        if skip_next_for_output:
            output_path = arg
            filtered.append(arg)
            skip_next_for_output = False
            continue

        if arg == "-o":
            skip_next_for_output = True
            filtered.append(arg)
            continue
        if arg.startswith("-o") and len(arg) > 2:
            output_path = arg[2:]
            filtered.append(arg)
            continue

        if arg in STRIP_EXACT or any(arg.startswith(p) for p in STRIP_PREFIXES):
            continue

        filtered.append(arg)

    if arch == "x86_64":
        gcc = os.path.join(cosmo, "bin", "x86_64-linux-cosmo-gcc")
        libdir = os.path.join(cosmo, "x86_64-linux-cosmo", "lib")
        crt_objs = [os.path.join(libdir, "ape.o"), os.path.join(libdir, "crt.o")]
        lds = os.path.join(libdir, "ape.lds")
        page_flags = ["-Wl,-z,common-page-size=4096", "-Wl,-z,max-page-size=16384"]
    else:
        gcc = os.path.join(cosmo, "bin", "aarch64-linux-cosmo-gcc")
        libdir = os.path.join(cosmo, "aarch64-linux-cosmo", "lib")
        crt_objs = [os.path.join(libdir, "crt.o")]
        lds = os.path.join(libdir, "aarch64.lds")
        page_flags = ["-Wl,-z,common-page-size=16384", "-Wl,-z,max-page-size=16384"]

    shim_objs = []
    shim_env = os.environ.get("COSMO_SHIM_OBJ", "").strip()
    if shim_env:
        shim_objs.extend(p for p in shim_env.split(os.pathsep) if p)

    cmd = [
        gcc,
        *crt_objs,
        "-static",
        "-nostdlib",
        "-no-pie",
        "-fuse-ld=bfd",
        "-Wl,-z,noexecstack",
        "-Wl,-z,norelro",
        "-Wl,--gc-sections",
        f"-L{libdir}",
        f"-Wl,-T,{lds}",
        *page_flags,
        *filtered,
        *shim_objs,
        "-lcosmo",
    ]

    if os.environ.get("COSMO_LD_VERBOSE"):
        print("cosmo-ld:", " ".join(shlex.quote(c) for c in cmd), file=sys.stderr)

    res = subprocess.run(cmd)
    if res.returncode != 0:
        sys.exit(res.returncode)

    if output_path and os.path.isfile(output_path):
        fixupobj = os.path.join(cosmo, "bin", "fixupobj")
        fx = subprocess.run([fixupobj, output_path])
        if fx.returncode != 0:
            sys.exit(fx.returncode)


if __name__ == "__main__":
    main()
