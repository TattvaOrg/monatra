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

printf "Select release channel:\n"
printf "1) rolling (latest build from main)\n"
printf "2) latest (latest stable GitHub release)\n"
printf "Enter choice [1/2]: "
read -r CHOICE

case "${CHOICE}" in
    1)
        BASE_URL="https://github.com/${REPO}/releases/download/rolling"
        ;;
    2)
        BASE_URL="https://github.com/${REPO}/releases/latest/download"
        ;;
    *)
        printf "error: invalid selection\n" >&2
        exit 1
        ;;
esac

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT INT TERM

if command -v curl >/dev/null 2>&1; then
    curl -fsSL "${BASE_URL}/${BIN_NAME}" -o "${TMP_DIR}/${BIN_NAME}"
    curl -fsSL "${BASE_URL}/${SHA_NAME}" -o "${TMP_DIR}/${SHA_NAME}"
elif command -v wget >/dev/null 2>&1; then
    wget -qO "${TMP_DIR}/${BIN_NAME}" "${BASE_URL}/${BIN_NAME}"
    wget -qO "${TMP_DIR}/${SHA_NAME}" "${BASE_URL}/${SHA_NAME}"
else
    printf "error: curl or wget is required\n" >&2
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
