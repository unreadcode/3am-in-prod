#!/usr/bin/env bash
# WASM 体积预算：gzip 后不超过 300KB。
set -euo pipefail
cd "$(dirname "$0")/.."
LIMIT=${WASM_GZIP_LIMIT:-307200}
f=web/src/wasm/engine_bg.wasm
raw=$(wc -c < "$f" | tr -d ' ')
gz=$(gzip -9 -c "$f" | wc -c | tr -d ' ')
printf 'engine_bg.wasm: %d KB raw, %d KB gzip (budget %d KB)\n' $((raw / 1024)) $((gz / 1024)) $((LIMIT / 1024))
if [ "$gz" -gt "$LIMIT" ]; then
  echo "::error::WASM gzip 体积 ${gz} 字节，超过预算 ${LIMIT} 字节" >&2
  exit 1
fi
