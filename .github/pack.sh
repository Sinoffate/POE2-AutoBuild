#!/usr/bin/env bash
# Checks that a built app starts, knows its version and, on Windows, loads no libraries from its own folder. Then puts it in
# the download named after that version.
#
# Usage: pack.sh <folder with the built app> <version> <system>
set -euo pipefail
version=$2 file=$PWD/poe2-autobuild-v$2-$3.zip
# The app's own licence.
licence=$PWD/LICENSE
# The game data in the app may only be passed on with this notice.
notice=$PWD/core/data/LICENSE-Path-of-Building.txt
# So do the libraries and fonts. This stops when one has a licence that is not approved.
[[ $3 == windows-* ]] && target=x86_64-pc-windows-msvc || target=x86_64-unknown-linux-gnu
libraries=LICENSES-libraries.txt
cargo run --quiet --locked -p notices -- "$target" "$1/$libraries"
cd "$1"
if [[ $3 == windows-* ]]; then
  app=poe2-autobuild.exe
  details=$(powershell -Command "(Get-Item $app).VersionInfo.ProductVersion" | tr -d '\r')
  [ "$details" = "$version" ] || { echo "::error::The file details say version $details, not $version."; exit 1; }
  # Files with the names of Windows libraries next to the app must not be loaded. These are not libraries, so it would not start.
  mkdir planted
  cp "$app" planted
  for library in dwmapi opengl32 uiautomationcore uxtheme; do echo "not a library" >"planted/$library.dll"; done
  timeout 60 "planted/$app" --version >/dev/null || { echo "::error::The app loads libraries from its own folder."; exit 1; }
  rm -r planted
  7z a "$file" "$app" "$licence" "$notice" "$libraries"
else
  app=poe2-autobuild
  zip -j "$file" "$app" "$licence" "$notice" "$libraries"
fi
says=$("./$app" --version | tr -d '\r')
[ "$says" = "$version" ] || { echo "::error::The app says it is version $says, not $version."; exit 1; }
