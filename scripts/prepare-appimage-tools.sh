#!/usr/bin/env bash
set -Eeuo pipefail

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "AppImage tools can only be prepared on Linux." >&2
  exit 1
fi

if [[ "$(uname -m)" != "x86_64" ]]; then
  echo "Pinned AppImage tools are currently verified only for x86_64." >&2
  exit 1
fi

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
project_root="$(cd -- "${script_dir}/.." && pwd -P)"
tools_dir="${project_root}/src-tauri/target/.tauri"
staging_dir="$(mktemp -d "${TMPDIR:-/tmp}/wl1-appimage-tools.XXXXXXXX")"
trap 'rm -rf -- "${staging_dir}"' EXIT

download_verified() {
  local name="$1"
  local url="$2"
  local expected_sha256="$3"
  local staged_file="${staging_dir}/${name##*/}"
  local actual_sha256

  echo "Fetching pinned AppImage tool: ${name}"
  curl \
    --fail \
    --location \
    --connect-timeout 30 \
    --max-time 300 \
    --proto '=https' \
    --tlsv1.2 \
    --retry 3 \
    --retry-all-errors \
    --silent \
    --show-error \
    --output "${staged_file}" \
    "${url}"

  actual_sha256="$(sha256sum "${staged_file}" | cut -d' ' -f1)"
  if [[ "${actual_sha256}" != "${expected_sha256}" ]]; then
    echo "SHA-256 mismatch for ${name}." >&2
    echo "Expected: ${expected_sha256}" >&2
    echo "Actual:   ${actual_sha256}" >&2
    exit 1
  fi

  install -D -m 0750 "${staged_file}" "${tools_dir}/${name}"
}

mkdir -p -- "${tools_dir}"

# Match the cache paths used by Tauri 2.13. Its GTK and GStreamer helper
# scripts are embedded in the CLI, while these three tools are downloaded.
download_verified \
  "AppRun-x86_64" \
  "https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64" \
  "f30140a43a0a59e46db21bdefdf749b9e9f2c6946e92afabbacf98b8ae73fb4f"
download_verified \
  "linuxdeploy-07333c6-x86_64/linuxdeploy-07333c6-x86_64.AppImage" \
  "https://github.com/tauri-apps/binary-releases/releases/download/linuxdeploy-07333c6/linuxdeploy-x86_64.AppImage" \
  "36a2d7e274d12e1050d0e9ecfe11d339ed54720b2bec464c286d53f8b07f5c62"
download_verified \
  "linuxdeploy-plugin-appimage-x86_64/linuxdeploy-plugin-appimage.AppImage" \
  "https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/1-alpha-20250213-1/linuxdeploy-plugin-appimage-x86_64.AppImage" \
  "992d502a248e14ab185448ddf6f6e7d25558cb84d4623c354c3af350c25fccb3"

echo "Pinned AppImage tools are ready in ${tools_dir}."
