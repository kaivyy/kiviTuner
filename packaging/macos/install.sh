#!/usr/bin/env bash
set -euo pipefail

# Quarantine-free macOS installer for kiviTuner.
# Downloads the official GitHub Release tarball (.app.tar.gz), verifies SHA-256 against
# SHA256SUMS.txt, strips any inherited com.apple.quarantine attribute, and atomically updates
# /Applications/kiviTuner.app (or ~/Applications) while preserving user data.

REPO_SLUG="kaivyy/kiviTuner"
APP_BUNDLE="kiviTuner.app"
APP_DATA_ID="com.kivituner.app"

VERSION="latest"
ARCH=""
INSTALL_DIR=""
OPEN_AFTER=0
UNINSTALL=0
DRY_RUN=0
SELF_CHECK=0

usage() {
  cat <<'EOF'
Usage: install.sh [OPTIONS]

Install or update kiviTuner on macOS without triggering browser quarantine prompts.

Options:
  --version <tag>   Release tag (e.g. v0.1.15 or 0.1.15) or 'latest' (default: latest)
  --arch <arch>     Target arch: arm64, aarch64, x64, x86_64 (default: auto-detect)
  --dir <path>      Target Applications directory (default: /Applications, or ~/Applications)
  --open            Launch kiviTuner after installation completes
  --uninstall       Remove kiviTuner.app from the target directory (keeps user data)
  --dry-run         Resolve version, URLs, and install directory without modifying disk
  --self-check      Validate installer logic without network calls or disk writes
  -h, --help        Show this help text
EOF
}

die() {
  printf 'kivituner macOS install error: %s\n' "$*" >&2
  exit 1
}

normalize_arch() {
  local raw="$1"
  case "$raw" in
    arm64|aarch64)
      printf 'aarch64\n'
      ;;
    x86_64|amd64|x64)
      printf 'x64\n'
      ;;
    *)
      return 1
      ;;
  esac
}

strip_v_prefix() {
  local raw="$1"
  raw="${raw#v}"
  raw="${raw#V}"
  printf '%s\n' "$raw"
}

validate_version() {
  local ver="$1"
  [[ "$ver" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]
}

compute_sha256() {
  local file_path="$1"
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 -- "$file_path" | awk '{print tolower($1)}'
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum -- "$file_path" | awk '{print tolower($1)}'
  else
    die "Neither shasum nor sha256sum is available to verify SHA-256."
  fi
}

lookup_expected_sha256() {
  local sums_file="$1"
  local asset_name="$2"
  awk -v target="$asset_name" '
    {
      fname = $NF
      sub(/^\*/, "", fname)
      sub(/^.*\//, "", fname)
      if (fname == target && tolower($1) ~ /^[0-9a-f]{64}$/) {
        print tolower($1)
        exit
      }
    }
  ' "$sums_file"
}

resolve_release_version() {
  local requested="$1"
  local ver=""
  if [ "$requested" != "latest" ]; then
    ver="$(strip_v_prefix "$requested")"
    validate_version "$ver" || die "Invalid version '${requested}': expected semver such as v0.1.15."
    printf '%s\n' "$ver"
    return 0
  fi

  local effective_url=""
  local expected_prefix="https://github.com/${REPO_SLUG}/releases/tag/"
  effective_url="$(curl -fsSLI --proto '=https' --proto-redir '=https' --tlsv1.2 --retry 2 --connect-timeout 15 --max-time 60 -o /dev/null -w '%{url_effective}' -- "https://github.com/${REPO_SLUG}/releases/latest")" || \
    die "Failed to resolve latest release tag from GitHub."

  case "$effective_url" in
    "${expected_prefix}"*)
      ;;
    *)
      die "Unexpected release redirect URL: ${effective_url}"
      ;;
  esac

  local tag="${effective_url#${expected_prefix}}"
  tag="${tag%%/*}"
  tag="${tag%%\?*}"
  ver="$(strip_v_prefix "$tag")"
  validate_version "$ver" || die "Could not parse valid semver tag from URL: ${effective_url}"
  printf '%s\n' "$ver"
}

resolve_install_dir() {
  local requested_dir="$1"
  if [ -n "$requested_dir" ]; then
    printf '%s\n' "$requested_dir"
    return 0
  fi
  if [ -d "/Applications" ] && [ -w "/Applications" ]; then
    printf '/Applications\n'
  else
    printf '%s/Applications\n' "$HOME"
  fi
}

fetch_resource() {
  local url="$1"
  local dest="$2"
  if [[ "$url" == file://* ]] && [[ "${KIVI_RELEASE_BASE_URL:-}" == file://* ]]; then
    curl -fsSL --proto '=file' --retry 2 --connect-timeout 15 --max-time 300 -o "$dest" -- "$url" || \
      die "Failed to read local fixture ${url}"
    return 0
  fi
  [[ "$url" == https://* ]] || die "Refusing non-HTTPS download URL: ${url}"
  curl -fsSL --proto '=https' --proto-redir '=https' --tlsv1.2 --retry 2 --connect-timeout 15 --max-time 300 -o "$dest" -- "$url" || \
    die "Failed to download ${url}"
}

validate_tar_entries() {
  local archive="$1"
  local entry=""
  while IFS= read -r entry; do
    case "$entry" in
      /*)
        die "Refusing archive containing absolute path entry: ${entry}"
        ;;
    esac
    if [[ "$entry" =~ (^|/)\.\.(/|$) ]]; then
      die "Refusing archive containing parent-directory traversal entry: ${entry}"
    fi
  done < <(tar -tzf "$archive")
}

check_supported_os() {
  if [ "${KIVI_SKIP_OS_CHECK:-0}" = "1" ]; then
    return 0
  fi
  local sys_name
  sys_name="$(uname -s)"
  if [ "$sys_name" != "Darwin" ]; then
    die "This installer is for macOS (detected OS: ${sys_name}). Pass KIVI_SKIP_OS_CHECK=1 for offline testing."
  fi
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      [ "$#" -ge 2 ] || die "Missing value for --version"
      VERSION="$2"
      shift 2
      ;;
    --arch)
      [ "$#" -ge 2 ] || die "Missing value for --arch"
      ARCH="$2"
      shift 2
      ;;
    --dir)
      [ "$#" -ge 2 ] || die "Missing value for --dir"
      INSTALL_DIR="$2"
      shift 2
      ;;
    --open)
      OPEN_AFTER=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --self-check)
      SELF_CHECK=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "Unknown option: $1"
      ;;
  esac
done

if [ "$SELF_CHECK" = "1" ]; then
  [ "$(normalize_arch arm64)" = "aarch64" ] || die "arch arm64 check failed"
  [ "$(normalize_arch x86_64)" = "x64" ] || die "arch x86_64 check failed"
  [ "$(strip_v_prefix v0.1.15)" = "0.1.15" ] || die "version strip check failed"
  validate_version "0.1.15" || die "valid version check failed"
  ! validate_version "../evil" || die "traversal version rejection failed"
  printf 'kivituner macos install self-check ok\n'
  exit 0
fi

check_supported_os

TARGET_DIR="$(resolve_install_dir "$INSTALL_DIR")"
TARGET_APP="${TARGET_DIR}/${APP_BUNDLE}"
USER_DATA_DIR="${HOME}/Library/Application Support/${APP_DATA_ID}"

if [ "$UNINSTALL" = "1" ]; then
  if [ "$DRY_RUN" = "1" ]; then
    printf 'Dry-run uninstall target: %s\n' "$TARGET_APP"
    exit 0
  fi
  if [ -e "$TARGET_APP" ] || [ -L "$TARGET_APP" ]; then
    rm -rf -- "$TARGET_APP"
    printf 'Removed %s (user data preserved at %s).\n' "$TARGET_APP" "$USER_DATA_DIR"
  else
    printf '%s is not present; nothing removed.\n' "$TARGET_APP"
  fi
  exit 0
fi

RAW_ARCH="${ARCH:-${KIVI_FORCE_ARCH:-$(uname -m)}}"
NORMALIZED_ARCH="$(normalize_arch "$RAW_ARCH")" || \
  die "Unsupported macOS architecture: ${RAW_ARCH} (expected arm64/aarch64 or x86_64/x64)"

RESOLVED_VERSION="$(resolve_release_version "$VERSION")"
[ -n "$RESOLVED_VERSION" ] || die "Resolved release version is empty."

ASSET_NAME="kiviTuner_${RESOLVED_VERSION}_${NORMALIZED_ARCH}.app.tar.gz"
BASE_URL="${KIVI_RELEASE_BASE_URL:-https://github.com/${REPO_SLUG}/releases/download/v${RESOLVED_VERSION}}"
BASE_URL="${BASE_URL%/}"
ASSET_URL="${BASE_URL}/${ASSET_NAME}"
SUMS_URL="${BASE_URL}/SHA256SUMS.txt"

if [ "$DRY_RUN" = "1" ]; then
  printf 'version=%s\n' "$RESOLVED_VERSION"
  printf 'arch=%s\n' "$NORMALIZED_ARCH"
  printf 'asset=%s\n' "$ASSET_NAME"
  printf 'asset_url=%s\n' "$ASSET_URL"
  printf 'checksums_url=%s\n' "$SUMS_URL"
  printf 'target_app=%s\n' "$TARGET_APP"
  exit 0
fi

mkdir -p -- "$TARGET_DIR"
STAGE_DIR="$(mktemp -d "${TARGET_DIR}/.kivituner-stage.XXXXXX")"
BACKUP_APP="${STAGE_DIR}/previous-${APP_BUNDLE}"
HAD_PREVIOUS=0
INSTALLED=0

cleanup() {
  local rc=$?
  if [ "$INSTALLED" != "1" ] && [ "$HAD_PREVIOUS" = "1" ] && { [ -e "$BACKUP_APP" ] || [ -L "$BACKUP_APP" ]; }; then
    rm -rf -- "$TARGET_APP" 2>/dev/null || true
    mv -- "$BACKUP_APP" "$TARGET_APP" 2>/dev/null || true
  fi
  rm -rf -- "$STAGE_DIR" 2>/dev/null || true
  exit "$rc"
}
trap cleanup EXIT INT TERM

ARCHIVE_PATH="${STAGE_DIR}/${ASSET_NAME}"
SUMS_PATH="${STAGE_DIR}/SHA256SUMS.txt"
EXTRACT_DIR="${STAGE_DIR}/extract"
mkdir -p -- "$EXTRACT_DIR"

printf 'Downloading %s...\n' "$ASSET_NAME"
fetch_resource "$SUMS_URL" "$SUMS_PATH"
fetch_resource "$ASSET_URL" "$ARCHIVE_PATH"

EXPECTED_HASH="$(lookup_expected_sha256 "$SUMS_PATH" "$ASSET_NAME")"
[ -n "$EXPECTED_HASH" ] || die "Checksum entry for ${ASSET_NAME} not found in SHA256SUMS.txt."

ACTUAL_HASH="$(compute_sha256 "$ARCHIVE_PATH")"
if [ "$ACTUAL_HASH" != "$EXPECTED_HASH" ]; then
  die "SHA-256 verification failed for ${ASSET_NAME}: expected ${EXPECTED_HASH}, got ${ACTUAL_HASH}."
fi
printf 'Verified SHA-256: %s\n' "$ACTUAL_HASH"

validate_tar_entries "$ARCHIVE_PATH"
tar -xzf "$ARCHIVE_PATH" -C "$EXTRACT_DIR"

STAGED_APP=""
if [ -d "${EXTRACT_DIR}/${APP_BUNDLE}" ] && [ ! -L "${EXTRACT_DIR}/${APP_BUNDLE}" ]; then
  STAGED_APP="${EXTRACT_DIR}/${APP_BUNDLE}"
else
  STAGED_APP="$(find "$EXTRACT_DIR" -maxdepth 2 -type d ! -type l -name "$APP_BUNDLE" | head -n 1 || true)"
fi

[ -n "$STAGED_APP" ] && [ ! -L "$STAGED_APP" ] && [ -d "${STAGED_APP}/Contents/MacOS" ] && [ ! -L "${STAGED_APP}/Contents/MacOS" ] || \
  die "Archive ${ASSET_NAME} did not contain a valid ${APP_BUNDLE} bundle."

if command -v xattr >/dev/null 2>&1; then
  xattr -dr com.apple.quarantine -- "$STAGED_APP" 2>/dev/null || true
fi

if [ -e "$TARGET_APP" ] || [ -L "$TARGET_APP" ]; then
  mv -- "$TARGET_APP" "$BACKUP_APP"
  HAD_PREVIOUS=1
fi

mv -- "$STAGED_APP" "$TARGET_APP" || die "Failed to move ${APP_BUNDLE} into ${TARGET_DIR}."
INSTALLED=1

printf 'Installed %s (v%s, %s) cleanly.\n' "$TARGET_APP" "$RESOLVED_VERSION" "$NORMALIZED_ARCH"
printf 'User projects and settings preserved at %s.\n' "$USER_DATA_DIR"
printf 'Launch with: open -a "%s"\n' "$TARGET_APP"

if [ "$OPEN_AFTER" = "1" ] && command -v open >/dev/null 2>&1; then
  open -a -- "$TARGET_APP"
fi
