#!/usr/bin/env bash
# Builds the party server for the processor of this computer, checks that it runs and knows its version, and puts it in a download.
# It never has the app's name, so that the app cannot take it for an update of itself.
#
# Usage: pack-server.sh <version>
# Leaves party-server-v<version>-linux-<x64 or arm64>.tar.gz here, and the files for party/Dockerfile in image/.
set -euo pipefail
version=$1
case $(uname -m) in
  x86_64) target=x86_64-unknown-linux-musl system=x64 docker=amd64 ;;
  aarch64) target=aarch64-unknown-linux-musl system=arm64 docker=arm64 ;;
  *) echo "::error::There is no party server for this processor."; exit 1 ;;
esac
rustup target add "$target"
AUTOBUILD_VERSION=$version cargo build --profile server --locked -p poe2-autobuild-party --target "$target"
folder=image/$docker
rm -rf "$folder"
mkdir -p "$folder" image/data
cp "target/$target/server/poe2-autobuild-party" "$folder/party-server"
cp LICENSE party/party-server.service docs/PARTY-SERVER.md "$folder"
# This stops when a library has a licence that is not approved.
cargo run --quiet --locked -p notices -- "$target" "$folder/LICENSES-libraries.txt" server
says=$("$folder/party-server" version)
[ "$says" = "$version" ] || { echo "::error::The party server says it is version $says, not $version."; exit 1; }
# It has to run in a container with nothing else in it.
if readelf -l "$folder/party-server" | grep -q INTERP; then
  echo "::error::The party server needs libraries of the system."
  exit 1
fi
tar -czf "party-server-v$version-linux-$system.tar.gz" --owner=0 --group=0 -C "$folder" .
