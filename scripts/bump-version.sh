#!/usr/bin/env bash
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "Usage: $0 <X.Y.Z>"
  exit 1
fi

VERSION="$1"
if ! printf '%s' "$VERSION" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$'; then
  echo "Invalid SemVer version: $VERSION (expected e.g. 0.1.1 or 0.2.0)"
  exit 1
fi

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

python3 - "$VERSION" <<'PY'
import json, pathlib, re, sys

ver = sys.argv[1]

cargo = pathlib.Path("Cargo.toml")
text = cargo.read_text(encoding="utf-8")
updated = re.sub(
    r'(\[package\][\s\S]*?\nversion\s*=\s*")([^"]+)(")',
    rf'\g<1>{ver}\g<3>',
    text,
    count=1,
)
cargo.write_text(updated, encoding="utf-8")

pkg = pathlib.Path("web/package.json")
data = json.loads(pkg.read_text(encoding="utf-8"))
data["version"] = ver
pkg.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
PY

if command -v cargo >/dev/null 2>&1; then
  cargo update -p gitnook --offline >/dev/null 2>&1 || true
fi

echo "Updated GitNook to $VERSION:"
echo "  - Cargo.toml"
echo "  - web/package.json"
echo ""
echo "Next steps:"
echo "  1. Update CHANGELOG.md with a [$VERSION] entry"
echo "  2. git add -A && git commit -m \"chore(release): v$VERSION\""
echo "  3. git tag -a v$VERSION -m \"GitNook v$VERSION\""
echo "  4. git push origin main --tags && gh release create v$VERSION --title \"GitNook v$VERSION\""
