#!/bin/sh
# Publie une version de Proxydash.
#
# Le script installe le workflow de publication dans .github/workflows/,
# pousse le code sur main, puis declenche la construction des binaires en
# poussant une branche vX.Y.Z : le workflow y cree le tag et la release.
#
# Deux facons de l'executer.
#
# 1. Avec git. Le depot doit avoir un remote et des identifiants qui
#    permettent de pousser (cle SSH ou jeton configure dans git) :
#
#        ci/publier.sh v1.0.0
#
# 2. Avec un jeton GitHub personnel. L'API est alors utilisee pour
#    installer le workflow, pousser la branche et mettre a jour la fiche du
#    depot (description, topics, page d'accueil) :
#
#        GITHUB_TOKEN=ghp_xxx ci/publier.sh v1.0.0
#
#    Le jeton a besoin de la portee "workflow" et de "administration:write"
#    sur le depot (ou de "repo" en mode classique). Dans ce mode, le code
#    doit deja etre pousse sur main.
#
# 3. Sans jeton ni git. Le script prepare tout ce qu'il faut pour publier
#    depuis l'interface web de GitHub : il compile les binaires, cree
#    l'archive des sources et les sommes de controle, puis affiche les
#    fichiers a joindre et l'adresse de la page de publication :
#
#        ci/publier.sh --preparer v1.0.1
#
#    La release se cree ensuite a cette adresse :
#        https://github.com/Je-Bin/proxydash/releases/new?tag=v1.0.1
#    Tag "v1.0.1", cible "main", titre "Proxydash 1.0.1", notes dans
#    ci/notes/v1.0.1.md, puis les fichiers produits par le script.
#
# Usage : ci/publier.sh [v1.0.0] | --preparer [v1.0.0]

set -e

if [ "$1" = "--help" ] || [ "$1" = "-h" ]; then
    sed -n '2,32p' "$0" | sed 's/^#\{0,1\} \{0,1\}//'
    exit 0
fi

PREPARER=0
if [ "$1" = "--preparer" ] || [ "$1" = "--prepare" ]; then
    PREPARER=1
    shift
fi

VERSION="${1:-v1.0.0}"
PROPRIETAIRE="${GITHUB_OWNER:-Je-Bin}"
DEPOT="${GITHUB_REPO:-proxydash}"
RACINE=$(cd "$(dirname "$0")/.." && pwd)
cd "$RACINE"

JETON="${GITHUB_TOKEN:-${GH_TOKEN:-}}"

DESCRIPTION="Tableau de bord de supervision pour services auto-heberges et Proxmox VE, ecrit en Rust : un binaire, un fichier TOML, serveur MCP integre."
TOPICS="dashboard,proxmox,pve,self-hosted,monitoring,rust,dashy-alternative,home-lab,mcp"
PAGE_ACCUEIL="https://github.com/$PROPRIETAIRE/$DEPOT#readme"

die() {
    echo "ERREUR : $*" >&2
    exit 1
}

avoir() {
    command -v "$1" >/dev/null 2>&1 || die "$1 est necessaire."
}

api() {
    methode="$1"
    chemin="$2"
    corps="${3:-}"
    if [ -n "$corps" ]; then
        curl -fsS -X "$methode" "https://api.github.com$chemin" \
            -H "Authorization: Bearer $JETON" \
            -H "Accept: application/vnd.github+json" \
            -H "X-GitHub-Api-Version: 2022-11-28" \
            -H "Content-Type: application/json" \
            --data "$corps"
    else
        curl -fsS -X "$methode" "https://api.github.com$chemin" \
            -H "Authorization: Bearer $JETON" \
            -H "Accept: application/vnd.github+json" \
            -H "X-GitHub-Api-Version: 2022-11-28"
    fi
}

# ---------------------------------------------------------------------------
# Mode API : jeton GitHub fourni
# ---------------------------------------------------------------------------

mode_api() {
    avoir curl
    avoir python3

    echo "== installation du workflow de publication par l'API"
    mkdir -p .github/workflows
    cp ci/release.yml .github/workflows/release.yml

    python3 - "$RACINE/.github/workflows/release.yml" > /tmp/proxydash-workflow.json <<'PY'
import base64, json, sys
contenu = base64.b64encode(open(sys.argv[1], "rb").read()).decode()
print(json.dumps({
    "message": "ci: workflow de publication",
    "content": contenu,
    "branch": "main",
}))
PY
    api POST "/repos/$PROPRIETAIRE/$DEPOT/contents/.github/workflows/release.yml" \
        "$(cat /tmp/proxydash-workflow.json)" > /dev/null
    echo "   .github/workflows/release.yml est en place"

    echo "== mise a jour de la fiche du depot"
    python3 - "$DESCRIPTION" "$TOPICS" "$PAGE_ACCUEIL" > /tmp/proxydash-fiche.json <<'PY'
import json, sys
description, topics, accueil = sys.argv[1], sys.argv[2], sys.argv[3]
print(json.dumps({
    "description": description,
    "topics": [t.strip() for t in topics.split(",") if t.strip()],
    "homepage": accueil,
}))
PY
    api PATCH "/repos/$PROPRIETAIRE/$DEPOT" "$(cat /tmp/proxydash-fiche.json)" > /dev/null
    echo "   description, topics et page d'accueil mis a jour"

    echo "== preparation de la branche $VERSION"
    sha=$(api GET "/repos/$PROPRIETAIRE/$DEPOT/git/ref/heads/main" \
        | python3 -c 'import json,sys; print(json.load(sys.stdin)["object"]["sha"])')
    api DELETE "/repos/$PROPRIETAIRE/$DEPOT/git/refs/heads/$VERSION" > /dev/null 2>&1 || true
    api POST "/repos/$PROPRIETAIRE/$DEPOT/git/refs" \
        "{\"ref\":\"refs/heads/$VERSION\",\"sha\":\"$sha\"}" > /dev/null
    echo "   branche $VERSION poussee sur le commit $sha"
}

# ---------------------------------------------------------------------------
# Mode git : push classique
# ---------------------------------------------------------------------------

mode_git() {
    avoir git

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
    echo "== mise a jour de la fiche du depot"
    if [ -n "$JETON" ]; then
        python3 - "$DESCRIPTION" "$TOPICS" "$PAGE_ACCUEIL" > /tmp/proxydash-fiche.json <<'PY'
import json, sys
description, topics, accueil = sys.argv[1], sys.argv[2], sys.argv[3]
print(json.dumps({
    "description": description,
    "topics": [t.strip() for t in topics.split(",") if t.strip()],
    "homepage": accueil,
}))
PY
        api PATCH "/repos/$PROPRIETAIRE/$DEPOT" "$(cat /tmp/proxydash-fiche.json)" > /dev/null
        echo "   description, topics et page d'accueil mis a jour"
    else
        echo "   ignored (aucun jeton fourni)"
    fi
}

mode_preparation() {
    avoir sh
    echo "== preparation de la publication $VERSION"
    sh ci/construire.sh "$VERSION"
    echo
    echo "== publication depuis l'interface web"
    echo "   adresse : https://github.com/$PROPRIETAIRE/$DEPOT/releases/new?tag=$VERSION"
    echo "   tag     : $VERSION (nouveau tag sur la branche main)"
    echo "   titre   : Proxydash $VERSION"
    echo "   notes   : ci/notes/$VERSION.md"
    echo "   fichiers a joindre :"
    ls -1 dist/proxydash-* dist/SHA256SUMS | sed 's/^/      /'
}

echo "== publication de Proxydash $VERSION"
if [ "$PREPARER" = "1" ]; then
    mode_preparation
    exit 0
fi
if [ -n "$JETON" ]; then
    mode_api
else
    mode_git
fi

echo
echo "La construction des binaires est lancee."
echo "Releases : https://github.com/$PROPRIETAIRE/$DEPOT/releases"
echo "Journal  : https://github.com/$PROPRIETAIRE/$DEPOT/actions"

# Attente de la release, si le jeton permet de la consulter.
if [ -n "$JETON" ]; then
    echo
    echo "== attente de la release $VERSION"
    i=0
    while [ "$i" -lt 60 ]; do
        i=$((i + 1))
        if api GET "/repos/$PROPRIETAIRE/$DEPOT/releases/tags/$VERSION" > /tmp/proxydash-release.json 2>/dev/null; then
            echo "   release publiee : https://github.com/$PROPRIETAIRE/$DEPOT/releases/tag/$VERSION"
            python3 -c "
import json
d = json.load(open('/tmp/proxydash-release.json'))
print('   nom     :', d.get('name'))
print('   tag     :', d.get('tag_name'))
print('   binaries:', ', '.join(a.get('name', '?') for a in d.get('assets', [])))
" 2>/dev/null || true
            exit 0
        fi
        sleep 10
    done
    echo "   la release n est pas encore visible, consultez le journal de la construction"
fi
