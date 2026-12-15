#!/usr/bin/env bash
set -euo pipefail

COSMOCC_DIR="${COSMOCC:-/home/antigravity/cosmocc}"

if [ ! -d "$COSMOCC_DIR/bin" ]; then
    echo "error: cosmocc directory not found at $COSMOCC_DIR" >&2
    exit 1
fi

assimilated=0
while IFS= read -r -d '' file; do
    base="$(basename "$file")"
    case "$base" in
        ape-*|*.com.dbg|*.a|*.o|*.lds|*.h|*.inc|*.md|*.c|*.txt|*.py|*.sh)
            continue
            ;;
    esac
    magic="$(head -c 6 "$file" 2>/dev/null || true)"
    if [ "$magic" = "MZqFpD" ] || [ "$magic" = "jartsr" ]; then
        /bin/sh "$file" --assimilate
        assimilated=$((assimilated + 1))
    fi
done < <(find "$COSMOCC_DIR" -type f -print0)

echo "Assimilated $assimilated APE host binaries in $COSMOCC_DIR"
