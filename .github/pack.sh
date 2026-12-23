#!/usr/bin/env bash
# Checks that a built app starts and knows its version, and puts it in the download named after that version.
#
# Usage: pack.sh <folder with the built app> <version> <system>
set -euo pipefail
version=$2 file=$PWD/poe2-autobuild-v$2-$3.zip
# The game data in the app may only be passed on with this notice.
notice=$PWD/core/data/LICENSE-Path-of-Building.txt
cd "$1"
if [[ $3 == windows-* ]]; then
  app=poe2-autobuild.exe
  details=$(powershell -Command "(Get-Item $app).VersionInfo.ProductVersion" | tr -d '\r')
  [ "$details" = "$version" ] || { echo "::error::The file details say version $details, not $version."; exit 1; }
  7z a "$file" "$app" "$notice"
else
  app=poe2-autobuild
  zip -j "$file" "$app" "$notice"
fi
says=$("./$app" --version | tr -d '\r')
[ "$says" = "$version" ] || { echo "::error::The app says it is version $says, not $version."; exit 1; }
