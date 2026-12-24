#!/bin/sh
# Builds the app with the exact geometry engine and bundles it:
#
#   dev/bundle.sh                     Tessel.app
#   dev/bundle.sh --bundles app,dmg   the disk image as well
#
# Anything after the name goes to `tauri build`. The bundle is checked before
# this says it is done: OpenCASCADE's licence must travel with the app, and
# STEP files are read by the app's own binary started as a helper.
set -eu
cd "$(dirname "$0")/.."

[ $# -gt 0 ] || set -- --bundles app
[ -e ui/node_modules ] || (cd ui && npm ci)
(cd ui && npm run build)
dev/exact.sh ui/node_modules/.bin/tauri build --features exact "$@" -- --locked

app=${CARGO_TARGET_DIR:-target}/release/bundle/macos/Tessel.app
[ -d "$app" ] || { echo "Built, but there is no $app to check." >&2; exit 1; }
diff -r licenses "$app/Contents/Resources/licenses" || { echo "The licences in $app are not the ones in licenses/." >&2; exit 1; }
"$app/Contents/MacOS/tessel-app" --tessel-import-worker </dev/null || { echo "$app does not start as a STEP helper." >&2; exit 1; }
echo "Ready, with exact geometry and its licences: $app"
