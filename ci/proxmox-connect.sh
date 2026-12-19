#!/bin/sh
# Connecte Proxydash a un cluster Proxmox VE.
#
# Le secret du jeton n'est jamais affiche ni ecrit dans l'historique du
# shell : il est demande de facon invisible, puis transmis a l'API locale.
#
# Usage : ci/proxmox-connect.sh [endpoint]
# Exemple : ci/proxmox-connect.sh https://192.168.1.2:8006

set -e
ENDPOINT="${1:-https://192.168.1.2:8006}"
API="${PROXYDASH_API:-http://127.0.0.1:8099}"

printf "Endpoint du cluster [%s] : " "$ENDPOINT"
read -r ANSWER
[ -n "$ANSWER" ] && ENDPOINT="$ANSWER"

printf "Identifiant du jeton (ex. proxydash@pve!proxydash) : "
read -r TOKEN_ID
if [ -z "$TOKEN_ID" ]; then
    echo "Identifiant obligatoire." >&2
    exit 1
fi

printf "Secret du jeton : "
stty -echo 2>/dev/null || true
read -r SECRET
stty echo 2>/dev/null || true
echo
if [ -z "$SECRET" ]; then
    echo "Secret obligatoire." >&2
    exit 1
fi

echo "== test de la connexion"
python3 - "$API" "$ENDPOINT" "$TOKEN_ID" "$SECRET" <<'PY'
import json, sys, urllib.request

api, endpoint, token_id, secret = sys.argv[1:5]
corps = json.dumps({
    "endpoint": endpoint,
    "token_id": token_id,
    "secret": secret,
    "verify_tls": False,
}).encode()

def appeler(chemin, donnees=None):
    req = urllib.request.Request(api + chemin, data=donnees,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.loads(r.read().decode())

try:
    r = appeler("/api/proxmox/test", corps)
except Exception as e:
    print("  ECHEC :", e)
    sys.exit(1)

if not r.get("ok"):
    print("  ECHEC :", r.get("error"))
    sys.exit(1)

cluster = r.get("cluster") or {}
print("  Cluster :", cluster.get("name"), "| noeuds :", cluster.get("nodes"))

print("== enregistrement de la connexion")
r = appeler("/api/proxmox/connect", corps)
if not r.get("ok"):
    print("  ECHEC :", r.get("error"))
    sys.exit(1)
print("  Connexion enregistree" + ("" if r.get("persisted", True) else " (non persistee)"))
PY

echo "== etat de la connexion"
curl -s -m 15 "$API/api/proxmox/status"
echo
echo "== machines detectees"
curl -s -m 15 "$API/api/guests" | head -c 400
echo
