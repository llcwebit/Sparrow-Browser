#!/usr/bin/env bash
set -euo pipefail

CURRENT=$(tr -d '[:space:]' < VERSION)
IFS='.' read -r MAJOR MINOR PATCH <<< "$CURRENT"
NEXT_PATCH=$((PATCH + 1))
NEXT="${MAJOR}.${MINOR}.${NEXT_PATCH}"

echo "$NEXT" > VERSION
sed -i "s/^version = \"${CURRENT}\"/version = \"${NEXT}\"/" Cargo.toml
sed -i "s/version=\"${CURRENT}.0\"/version=\"${NEXT}.0\"/" crates/browser-app/app.manifest
sed -i "s/#define AppVersion \"${CURRENT}\"/#define AppVersion \"${NEXT}\"/" scripts/installer.iss

echo "Bumped version: ${CURRENT} -> ${NEXT}"
