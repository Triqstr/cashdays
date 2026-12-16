#!/bin/sh
# Builds web/index.html: the page (page.html) with the engine inside it, as one file.
# Needs Rust's browser target once: rustup target add wasm32-unknown-unknown
set -e
cd "$(dirname "$0")"
cargo build --release --locked --target wasm32-unknown-unknown
python3 - <<'PY'
import base64, datetime
wasm = open("target/wasm32-unknown-unknown/release/cashdays_web.wasm", "rb").read()
page = open("page.html").read()
assert page.count("@@WASM@@") == page.count("@@BUILT@@") == 1
page = page.replace("@@BUILT@@", datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"))
open("index.html", "w").write(page.replace("@@WASM@@", base64.b64encode(wasm).decode()))
print("index.html is ready,", len(wasm) // 1024, "KB of engine inside")
PY
