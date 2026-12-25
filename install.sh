#!/bin/sh
set -eu

REPO="TattvaOrg/monatra"
BIN_NAME="monatra-linux-amd64"
SHA_NAME="monatra-linux-amd64.sha256"

if [ "$(id -u)" -eq 0 ]; then
    INSTALL_DIR="/usr/local/bin"
else
    INSTALL_DIR="${HOME}/.local/bin"
fi

TARGET="${INSTALL_DIR}/monatra"

if command -v monatra >/dev/null 2>&1; then
    EXISTING="$(command -v monatra)"
    printf "monatra is already installed at %s and will be updated.\n" "${EXISTING}"
elif [ -x "${TARGET}" ]; then
    printf "monatra is already installed at %s and will be updated.\n" "${TARGET}"
else
    printf "Installing monatra to %s.\n" "${TARGET}"
fi

CHOICE="${MONATRA_CHANNEL:-}"
for arg in "$@"; do
    case "${arg}" in
        --rolling) CHOICE="1" ;;
        --latest) CHOICE="2" ;;
    esac
done

if [ -z "${CHOICE}" ]; then
    printf "Select release channel:\n"
    printf "1) rolling (latest build from main)\n"
    printf "2) latest (latest stable GitHub release)\n"
    printf "Enter choice [1/2]: "

    if [ -t 0 ]; then
        read -r CHOICE || true
    elif [ -r /dev/tty ]; then
        read -r CHOICE </dev/tty || true
    else
        read -r CHOICE || true
    fi
fi

case "${CHOICE}" in
    1 | rolling)
        BASE_URL="https://github.com/${REPO}/releases/download/rolling"
        ;;
    2 | latest)
        BASE_URL="https://github.com/${REPO}/releases/latest/download"
        ;;
    *)
        printf "error: invalid selection\n" >&2
        exit 1
        ;;
esac

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT INT TERM

download_file() {
    url="$1"
    dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "${url}" -o "${dest}"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "${dest}" "${url}"
    else
        printf "error: curl or wget is required\n" >&2
        return 1
    fi
}

if ! download_file "${BASE_URL}/${BIN_NAME}" "${TMP_DIR}/${BIN_NAME}" || ! download_file "${BASE_URL}/${SHA_NAME}" "${TMP_DIR}/${SHA_NAME}"; then
    if [ "${CHOICE}" = "2" ] || [ "${CHOICE}" = "latest" ]; then
        printf "error: failed to download latest release (try option 1 for rolling)\n" >&2
    else
        printf "error: failed to download release from %s\n" "${BASE_URL}" >&2
    fi
    exit 1
fi

(
    cd "${TMP_DIR}"
    sha256sum -c "${SHA_NAME}"
)

mkdir -p "${INSTALL_DIR}"
chmod +x "${TMP_DIR}/${BIN_NAME}"
mv "${TMP_DIR}/${BIN_NAME}" "${TARGET}"

printf "Installed monatra to %s\n" "${TARGET}"

case ":${PATH}:" in
    *":${INSTALL_DIR}:"*) ;;
    *) printf "Add %s to PATH to run monatra from anywhere.\n" "${INSTALL_DIR}" ;;
esac
