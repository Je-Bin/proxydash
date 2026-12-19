#!/bin/sh
# Construit les artefacts de publication de Proxydash.
#
# Trois binaires sont produits :
#   - proxydash-x86_64-unknown-linux-musl  (Linux x86_64, statique)
#   - proxydash-aarch64-unknown-linux-musl  (Linux ARM64, statique)
#   - proxydash-macos-<arch>                (macOS)
#
# Les cibles Linux utilisent musl pour une liaison statique. Sans acces a
# musl.libc.org, les en-tetes C de musl sont lus dans le dossier indique par
# MUSL_INC (par defaut /tmp/muslinc) et clang sert de compilateur C : la
# cible Rust fournit l'assembleur et l'editeur de liens.
#
# L'archive des sources et le fichier SHA256SUMS sont produits ensuite.
#
# Usage : ci/construire.sh [version] [dossier de sortie]

set -e

RACINE=$(cd "$(dirname "$0")/.." && pwd)
cd "$RACINE"

VERSION="${1:-v1.0.0}"
SORTIE="${2:-dist}"

die() { echo "ERREUR : $*" >&2; exit 1; }
avoir() { command -v "$1" >/dev/null 2>&1 || die "$1 est necessaire."; }

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
    # Le cargo installe par rustup n'est pas dans le PATH des shells non interactifs.
    . "$HOME/.cargo/env"
fi

avoir cargo
avoir clang
avoir shasum
avoir zip

SYSROOT=$(rustc --print sysroot)
RESINC=$(clang -print-resource-dir)/include
MUSL_INC="${MUSL_INC:-/tmp/muslinc}"

if [ ! -d "$MUSL_INC" ]; then
    echo "ATTENTION : les en-tetes musl sont absents de $MUSL_INC."
    echo "Sans eux, les binaires Linux ne peuvent pas etre compiles ici."
fi

mkdir -p "$SORTIE"

construire_musl() {
    cible="$1"
    lld=$(find "$SYSROOT/lib/rustlib/$cible" -name "ld.lld" 2>/dev/null | head -1)
    if [ -z "$lld" ]; then
        lld=$(find "$SYSROOT/lib/rustlib" -name "ld.lld" 2>/dev/null | head -1)
    fi
    [ -n "$lld" ] || die "ld.lld introuvable : rustup target add $cible"
    echo "== construction $cible"
    CC=clang \
    CFLAGS="--target=$cible -nostdinc -isystem $MUSL_INC -isystem $RESINC" \
    RUSTFLAGS="-C link-arg=--target=$cible -C link-arg=-fuse-ld=$lld" \
        cargo build --release --target "$cible" --locked
    cp "target/$cible/release/proxydash" "$SORTIE/proxydash-$cible"
    chmod +x "$SORTIE/proxydash-$cible"
}

construire_musl x86_64-unknown-linux-musl
construire_musl aarch64-unknown-linux-musl

echo "== construction macOS"
cargo build --release --locked
cp target/release/proxydash "$SORTIE/proxydash-macos-$(uname -m)"
chmod +x "$SORTIE/proxydash-macos-$(uname -m)"

echo "== archive des sources"
rm -f "$SORTIE/proxydash-source-$VERSION.zip"
zip -r -X "$SORTIE/proxydash-source-$VERSION.zip" \
    Cargo.toml Cargo.lock CHANGELOG.md LICENSE README.md Dockerfile \
    docker-compose.yml config.example.toml .gitignore .github ci src static systemd \
    > /dev/null

echo "== sommes de controle"
rm -f "$SORTIE/SHA256SUMS"
( cd "$SORTIE" && shasum -a 256 proxydash-* > SHA256SUMS && cat SHA256SUMS )

echo
echo "Artefacts prets dans $SORTIE :"
ls -1 "$SORTIE"
