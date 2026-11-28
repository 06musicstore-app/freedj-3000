#!/usr/bin/env bash
# render.sh — rebuild the assembly and every render in renders/ (JPEG).
#   hardware/cad/mini7/render.sh [samples]      (needs Blender; GPU if present)
set -euo pipefail
cd "$(dirname "$0")"
S=${1:-128}
BLENDER=${BLENDER:-$(ls -d /opt/blender-5.0.1*/blender 2>/dev/null || command -v blender)}
python3 assembly.py
mkdir -p renders build/r
r() { out=$1; inp=$2; shift 2
      LC_ALL=C LANG=C "$BLENDER" -b -P ../deck5/render_blender.py -- "$inp" "build/r/$out.png" --samples "$S" --bg "$@" >/dev/null 2>&1 </dev/null
      python3 -c "from PIL import Image; Image.open('build/r/$out.png').convert('RGB').save('renders/$out.jpg', quality=88)"
      echo "renders/$out.jpg"; }
r hero      build/mini7.glb          --res 1600 --resy 1150 --az -28 --el 34 --dist 3.1
r side      build/mini7.glb          --res 1600 --resy 800  --az 90  --el 6  --dist 2.4
r back      build/mini7.glb          --res 1600 --resy 1000 --az 155 --el 24 --dist 3.0
r under     build/mini7_under.glb    --res 1600 --resy 1100 --az 150 --el 38 --dist 3.0
r cutaway   build/mini7_cutaway.glb  --res 1600 --resy 1000 --az 72  --el 18 --dist 2.7
r exploded  build/mini7_exploded.glb --res 1300 --resy 1600 --az 32  --el 22 --dist 3.0
r overlap   build/mini7_cutaway.glb  --res 1400 --resy 1000 --az 80  --el 8  --dist 0.6 --target 0.114,0.012,0.036 --lens 70
r seam      build/mini7_seam.glb     --res 1600 --resy 1200 --az -55 --el 22 --dist 3.6
