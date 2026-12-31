#!/bin/sh
# Surveille le tableau de bord.
#
# Sans ce script, une panne du tableau de bord est silencieuse : les
# alertes des services partent par lui. Deux signaux sont surveilles :
# la reponse de /api/health et la fraicheur du fichier d'historique, qui
# n'est reecrit que si la supervision tourne.
#
# Variables d'environnement :
#   PROXYDASH_URL      adresse du tableau de bord (defaut 127.0.0.1:8080)
#   PROXYDASH_HISTORY  fichier d'historique
#   PROXYDASH_MAX_AGE  age maximum de l'historique, en secondes
#   NTFY_URL           serveur ntfy
#   NTFY_TOPIC         topic de l'alerte
#   NTFY_AUTH          fichier du mot de passe ntfy
set -eu

URL="${PROXYDASH_URL:-http://127.0.0.1:8080}"
HISTORY="${PROXYDASH_HISTORY:-/etc/proxydash/proxydash-history.json}"
MAX_AGE="${PROXYDASH_MAX_AGE:-3600}"
NTFY_URL="${NTFY_URL:-http://192.168.1.7:8090}"
NTFY_TOPIC="${NTFY_TOPIC:-ben-reseau}"
NTFY_AUTH="${NTFY_AUTH:-/root/.netadmin-ntfy-pass}"
LOG="${PROXYDASH_SURVEILLANCE_LOG:-/var/log/proxydash-surveillance.log}"

log() { echo "[$(date -Is)] $*" >> "$LOG" 2>/dev/null || true; }

# Le conteneur n'a pas curl : wget fait le meme travail.
fetch() { # url
  if command -v curl > /dev/null 2>&1; then
    curl -fsS -m 10 "$1" > /dev/null 2>&1
  else
    wget -q -T 10 -O /dev/null "$1"
  fi
}

notify() { # titre message priorite
  if [ ! -r "$NTFY_AUTH" ]; then
    log "alerte ignoree (pas de $NTFY_AUTH)"
    return 0
  fi
  if command -v curl > /dev/null 2>&1; then
    curl -s -m 15 -u "ben:$(cat "$NTFY_AUTH")" \
      -H "Title: $1" -H "Priority: ${3:-default}" -H "Tags: rotating_light" \
      -d "$2" "$NTFY_URL/$NTFY_TOPIC" > /dev/null 2>&1 || log "envoi ntfy impossible"
  else
    base64_password=$(printf 'ben:%s' "$(cat "$NTFY_AUTH")" | base64 | tr -d '\n')
    wget -q -T 15 --method=POST \
      --header="Authorization: Basic $base64_password" \
      --header="Title: $1" --header="Priority: ${3:-default}" \
      --header="Tags: rotating_light" \
      --body-data="$2" "$NTFY_URL/$NTFY_TOPIC" > /dev/null 2>&1 || log "envoi ntfy impossible"
  fi
}

probleme=""

if ! fetch "$URL/api/health"; then
  probleme="$probleme le tableau de bord ne repond pas sur $URL/api/health ;"
fi

if [ -f "$HISTORY" ]; then
  age=$(( $(date +%s) - $(stat -c %Y "$HISTORY") ))
  if [ "$age" -gt "$MAX_AGE" ]; then
    probleme="$probleme l'historique n'a pas ete reecrit depuis ${age}s ;"
  fi
else
  probleme="$probleme le fichier d'historique $HISTORY est absent ;"
fi

if [ -n "$probleme" ]; then
  log "probleme : $probleme"
  notify "Proxydash" "$probleme" "high"
  exit 1
fi

log "tableau de bord sain"
exit 0
