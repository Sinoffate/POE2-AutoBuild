#!/usr/bin/env bash
# Puts the party server into an image for both processors and pushes it. Needs the files that pack-server.sh leaves in image/.
#
# Usage: push-server-image.sh <image, without a tag> <version>
# Prints the digest that the image has in the registry. Everything else goes to the log.
set -euo pipefail
image=$1 version=$2 parts=()
mkdir -p image/data
{
  for processor in amd64 arm64; do
    part=$image:$version-$processor
    # Nothing runs while this is built, so any computer can do it for both.
    docker build --platform "linux/$processor" --provenance=false --label "org.opencontainers.image.version=$version" -t "$part" -f party/Dockerfile image
    docker push "$part"
    parts+=("$part")
  done
  docker buildx imagetools create -t "$image:$version" "${parts[@]}"
} >&2
digest=$(docker buildx imagetools inspect "$image:$version" --format '{{json .Manifest}}' | jq -r .digest)
[[ $digest =~ ^sha256:[0-9a-f]{64}$ ]] || { echo "::error::The image has no digest." >&2; exit 1; }
echo "$digest"
