#!/bin/bash
set -e

VERSION="0.1.6"
DEB="rustbrowser_${VERSION}_amd64.deb"
URL="https://github.com/NKS01X/rustbrowser/releases/download/v${VERSION}/${DEB}"
TMP="/tmp/${DEB}"

echo "==> Removing current rustbrowser..."
sudo apt remove -y rustbrowser

echo "==> Downloading v${VERSION}..."
wget -O "$TMP" "$URL"

echo "==> Installing..."
sudo dpkg -i "$TMP"

echo "==> Cleaning up..."
rm -f "$TMP"

echo "==> Done. Run: rustbrowser"
