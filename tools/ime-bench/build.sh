#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
app=target/ime-bench/IMEBench.app/Contents
mkdir -p "$app/MacOS"
cp tools/ime-bench/Info.plist "$app/"
swiftc tools/ime-bench/host.swift -o "$app/MacOS/host"
cargo build --locked --offline -j 2 -p nihime-ime --example bench --example manuscript
