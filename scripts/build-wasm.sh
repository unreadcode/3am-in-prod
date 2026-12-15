#!/usr/bin/env bash
# 构建引擎 WASM（wasm-pack 会自动用 wasm-opt -Oz 优化），并把关卡编译成浏览器加载的 JSON。
set -euo pipefail
cd "$(dirname "$0")/.."

wasm-pack build crates/engine-wasm --release --target web \
  --out-dir ../../web/src/wasm --out-name engine
rm -f web/src/wasm/.gitignore web/src/wasm/package.json web/src/wasm/README.md

mkdir -p web/public/scenarios
for f in scenarios/*/scenario.yaml; do
  id=$(basename "$(dirname "$f")")
  cargo run -q -p engine-cli --profile release-cli -- compile "$f" -o "web/public/scenarios/$id.json"
  # 关卡自带的图片（头像等），前端按 scenarios/<id>/assets/... 加载
  rm -rf "web/public/scenarios/$id"
  if [ -d "scenarios/$id/assets" ]; then
    mkdir -p "web/public/scenarios/$id"
    cp -R "scenarios/$id/assets" "web/public/scenarios/$id/assets"
  fi
done

# 选关页的关卡目录
cargo run -q -p engine-cli --profile release-cli -- index scenarios/*/scenario.yaml -o web/public/scenarios/index.json

scripts/check-size.sh
