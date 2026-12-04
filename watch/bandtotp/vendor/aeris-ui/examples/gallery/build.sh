#!/bin/sh
set -eu
app_root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
aeris_root=$(CDPATH='' cd -- "$app_root/../.." && pwd)
CANOPUS_ROOT="${CANOPUS_ROOT:-$aeris_root/../Canopus}"
CANOPUS_CLI="${CANOPUS_CLI:-$aeris_root/../.cache/canopus-target/debug/canopus}"
export CANOPUS_ROOT
if [ ! -x "$CANOPUS_CLI" ]; then
  echo "Canopus CLI not found: $CANOPUS_CLI" >&2
  exit 1
fi
target="${1:-xiaomi-band-10-pro-3.101.043}"
case "$target" in
  xiaomi-band-10-pro-3.101.043)
    manifest="$app_root/Canopus.toml"
    suffix=
    ;;
  redmi-watch-6-3.100.043)
    manifest="$app_root/Canopus.redmi-watch-6.toml"
    suffix=-redmi-watch-6-3.100.043
    ;;
  *)
    echo "Unsupported Gallery target: $1" >&2
    exit 2
    ;;
esac
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$manifest")
package="${AERIS_PACKAGE_OUTPUT:-$app_root/dist/aeris_gallery-$version$suffix.canopus}"
mkdir -p "$(dirname -- "$package")"
mkdir -p "$app_root/target"
prepared=$(mktemp -d "$app_root/target/aeris-theme.XXXXXX")
staged=$(mktemp "$app_root/.Canopus.aeris-theme.XXXXXX")
trap 'rm -rf -- "$prepared"; rm -f -- "$staged"' EXIT
"${CARGO:-cargo}" run --quiet --locked --manifest-path "$aeris_root/Cargo.toml" -p aeris-theme-build -- \
  package "$target" "$app_root/aeris.config.toml" "$manifest" "$staged" "$prepared"
AERIS_COMPILED_THEME="$prepared/aeris_theme.rs" \
  "$CANOPUS_CLI" package --build --manifest "$staged" --output "$package"
"$CANOPUS_CLI" package verify "$package"
