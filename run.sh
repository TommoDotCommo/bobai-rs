#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
if [[ $# -gt 1 || ( $# -eq 1 && "$1" != --build-only ) ]]; then
  echo "Usage: ./run.sh [--build-only]" >&2
  exit 2
fi
cargo build --release --locked --target x86_64-pc-windows-gnu
localapp=$(cd /mnt/c && cmd.exe /d /c 'echo %LOCALAPPDATA%' </dev/null | tr -d '\r')
[[ -n "$localapp" ]]
dest="$(wslpath "$localapp")/BobAI/Rust"
mkdir -p "$dest"
# Replay the same decision boundaries on engine changes. Fresh installs may have no logs yet.
cli=target/x86_64-pc-windows-gnu/release/mechabob.exe
if ! cmp -s "$cli" "$dest/mechabob.exe"; then
  cargo test --release --locked --quiet
  if [[ -f "$dest/../cache/validation-baseline.json" ]]; then
    echo "Checking available Power logs against the saved baseline…"
    "$cli" validate </dev/null || echo "Review validation output above. The baseline is unchanged." >&2
  fi
fi
for exe in mechabob.exe mechabob-overlay.exe; do
  src="target/x86_64-pc-windows-gnu/release/$exe"
  if ! cmp -s "$src" "$dest/$exe"; then
    cp "$src" "$dest/$exe" || { echo "Close the Rust advisor before updating." >&2; exit 1; }
  fi
done
cd "$dest"
if [[ $# -eq 1 ]]; then
  echo "Installed in $dest"
else
  exec ./mechabob-overlay.exe </dev/null
fi
