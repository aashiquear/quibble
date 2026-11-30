# Windows version of build-extension.sh
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
wasm-pack build crates/quibble-wasm --target web --release --out-dir ../../ui/core --no-typescript
Remove-Item -ErrorAction SilentlyContinue ui/core/.gitignore, ui/core/package.json, ui/core/README.md
Remove-Item -Recurse -Force -ErrorAction SilentlyContinue dist/extension
New-Item -ItemType Directory -Force dist/extension | Out-Null
Copy-Item -Recurse extension/* dist/extension/
Copy-Item -Recurse ui dist/extension/ui
Compress-Archive -Force -Path dist/extension/* -DestinationPath dist/quibble-extension.zip
Write-Host "Done. Load dist/extension via chrome://extensions or edge://extensions (Developer mode, Load unpacked)."
