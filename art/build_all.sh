#!/usr/bin/env bash
# Regénère tous les modèles 3D Blender (bâtiments, objets, nature) et les icônes studio.
# Usage : ./art/build_all.sh [--icons]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BLENDER="${BLENDER:-/Applications/Blender.app/Contents/MacOS/blender}"
if ! command -v "$BLENDER" >/dev/null 2>&1; then
  BLENDER="$(command -v blender)"
fi

count=0
for script in "$ROOT"/art/*/build_*.py; do
  name="$(basename "$(dirname "$script")")"
  echo "=== $name ==="
  "$BLENDER" -b --factory-startup --python "$script" 2>&1 | grep -E "OK|Error|Traceback" || true
  count=$((count + 1))
done

if [ "${1:-}" = "--icons" ]; then
  echo "=== Icônes studio ==="
  "$BLENDER" -b --factory-startup --python "$ROOT/art/render_icons.py" 2>&1 | grep -E "ALL ICONS OK|Error|Traceback" || true
fi

echo "Terminé : $count scripts exécutés."
