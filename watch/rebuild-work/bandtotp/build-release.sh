#!/bin/sh
set -eu

app_root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
aeris_root="$app_root/aeris-ui"

case "${1:-}" in
  band10pro)
    target=xiaomi-band-10-pro-3.101.043
    suffix=10Pro
    manifest="$app_root/Canopus.band10pro.toml"
    ;;
  band11)
    target=xiaomi-band-11-4.100.179
    suffix=11
    manifest="$app_root/Canopus.band11.toml"
    ;;
  *)
    echo "Usage: $0 band10pro|band11" >&2
    exit 2
    ;;
esac

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$manifest")
package="${AERIS_PACKAGE_OUTPUT:-$app_root/dist/BandAuth-$suffix-$version.canopus}"
canopus_cli="${CANOPUS_CLI:-canopus}"
mkdir -p "$app_root/target" "$(dirname -- "$package")"
prepared=$(mktemp -d "$app_root/target/aeris-theme.XXXXXX")
staged=$(mktemp "$app_root/.Canopus.aeris-theme.XXXXXX")
candidate=$(mktemp -d "$(dirname -- "$package")/.BandAuth.XXXXXX")
trap 'rm -rf -- "$prepared" "$candidate"; rm -f -- "$staged"' EXIT

cargo run --quiet --locked --manifest-path "$aeris_root/Cargo.toml" -p aeris-theme-build -- \
  package "$target" "$app_root/aeris.config.toml" "$manifest" "$staged" "$prepared" \
  "$app_root/aeris-bitmaps.toml" "$app_root/pack-bitmaps.mjs" \
  assets/bandtotp-mark-large.bin assets/launcher-icon-v2.bin
AERIS_PACKED_RESOURCES=1 AERIS_PACKAGED_BITMAPS=1 AERIS_COMPILED_THEME="$prepared/aeris_theme.rs" \
  "$canopus_cli" package --build --manifest "$staged" --output "$candidate/release.canopus"
"$canopus_cli" package verify "$candidate/release.canopus"
size=$(wc -c < "$candidate/release.canopus" | tr -d ' ')
if [ "$size" -gt 1000000 ]; then
  echo "Package exceeds 1,000,000-byte limit: $size" >&2
  exit 1
fi
mv -f -- "$candidate/release.canopus" "$package"
echo "Package: $package ($size bytes)"
