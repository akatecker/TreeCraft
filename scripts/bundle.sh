#!/bin/zsh
# Baut TreeCraft.app nach dist/ (macOS). Aufruf: scripts/bundle.sh
# UNIVERSAL=1 baut für Apple-Prozessoren und Intel zugleich (für die Weitergabe).
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=dist/TreeCraft.app
export MACOSX_DEPLOYMENT_TARGET=12.0

if [[ -n "${UNIVERSAL:-}" ]]; then
  targets=(aarch64-apple-darwin x86_64-apple-darwin)
else
  targets=($(rustc -vV | sed -n 's/^host: //p'))
fi
# Der Pfad des eigenen Benutzerordners steht sonst in den Fehlermeldungen des Programms.
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~" cargo build --release --locked ${targets[@]/#/--target=}
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
binaries=()
for target in $targets; do binaries+=(target/$target/release/treecraft); done
lipo -create $binaries -output "$app/Contents/MacOS/TreeCraft"
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
cp assets/fonts/OFL-*.txt "$app/Contents/Resources/"

# Programmsymbol in allen Größen aus assets/icon.svg.
iconset=$(mktemp -d)/TreeCraft.iconset
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  cargo run --release --quiet --example make_icon -- $size "$iconset/icon_${size}x${size}.png"
  cargo run --release --quiet --example make_icon -- $((size * 2)) "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/TreeCraft.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>TreeCraft</string>
  <key>CFBundleDisplayName</key><string>TreeCraft</string>
  <key>CFBundleIdentifier</key><string>io.github.akatecker.treecraft</string>
  <key>CFBundleExecutable</key><string>TreeCraft</string>
  <key>CFBundleIconFile</key><string>TreeCraft</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleDevelopmentRegion</key><string>de</string>
  <key>CFBundleLocalizations</key><array><string>de</string><string>en</string><string>fr</string><string>es</string><string>it</string><string>hu</string><string>cs</string><string>sk</string><string>pl</string><string>uk</string><string>ro</string><string>hr</string><string>sr</string><string>sr-Latn</string><string>sl</string></array>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.reference</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>© 2026 akatecker, GPL-3.0-or-later</string>
</dict>
</plist>
PLIST

# Ohne Entwicklerzertifikat: nur für diesen Rechner signiert.
codesign --force --deep --sign - "$app"
echo "Fertig: $app (Version $version, $(du -sh "$app" | cut -f1))"
