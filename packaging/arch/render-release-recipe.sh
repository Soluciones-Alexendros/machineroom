#!/usr/bin/env bash
# Render a PKGBUILD from an archive whose provenance the caller has verified.
set -euo pipefail
archive=${1:?usage: render-release-recipe.sh machineroom-VERSION.tar.gz}
name=${archive##*/}
if [[ ! "$name" =~ ^machineroom-([0-9]+\.[0-9]+\.[0-9]+)\.tar\.gz$ ]]; then
  echo "Expected a Machineroom release archive filename" >&2
  exit 2
fi
version=${BASH_REMATCH[1]}
digest=$(sha256sum <"$archive")
sed -e "s/@VERSION@/$version/g" -e "s/@SHA256@/${digest%% *}/g" \
  "$(dirname "$0")/PKGBUILD.release.in"
