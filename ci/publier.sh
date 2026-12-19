#!/bin/sh
# Publie une version de Proxydash.
#
# Le workflow GitHub Actions doit se trouver dans .github/workflows/ pour
# que GitHub l'execute. Ce script l'y installe, pousse le code, puis
# declenche la construction des binaires en poussant une branche vX.Y.Z :
# le workflow y cree la release et le tag correspondant.
#
# Usage : ci/publier.sh [v0.8.0]

set -e

VERSION="${1:-v0.8.0}"
RACINE=$(cd "$(dirname "$0")/.." && pwd)
cd "$RACINE"

if [ ! -d .git ]; then
    echo "Ce repertoire n'est pas un depot git." >&2
    exit 1
fi

if ! command -v git >/dev/null 2>&1; then
    echo "git est necessaire." >&2
    exit 1
fi

echo "== installation du workflow de publication"
mkdir -p .github/workflows
cp ci/release.yml .github/workflows/release.yml

if git diff --quiet -- .github/workflows/release.yml 2>/dev/null; then
    echo "   deja en place"
else
    git add .github/workflows/release.yml
    git commit -m "ci: workflow de publication"
fi

echo "== poussee du code"
git push origin main

echo "== declenchement de la construction pour $VERSION"
git push origin --delete "$VERSION" 2>/dev/null || true
git push origin "HEAD:$VERSION"

echo
echo "La version $VERSION est en cours de construction."
echo "Les binaires apparaitront dans l'onglet Releases du depot."
