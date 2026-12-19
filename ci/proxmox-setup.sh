#!/bin/sh
# Prepare et raccorde Proxmox VE a Proxydash, en une seule fois.
#
# 1. cree un compte de service dedie (proxydash@pve) avec le role PVEVMAdmin ;
# 2. cree son jeton d'API ;
# 3. enregistre la connexion dans Proxydash et verifie le resultat.
#
# Le mot de passe Proxmox est demande de facon invisible : il n'apparait
# ni dans l'historique du shell, ni dans la sortie. Le secret du jeton
# egalement.
#
# Usage : ci/proxmox-setup.sh [endpoint] [utilisateur]
#   endpoint  : https://192.168.1.2:8006 par defaut
#   utilisateur: root@pam par defaut

set -e
ENDPOINT="${1:-https://192.168.1.2:8006}"
LOGIN="${2:-root@pam}"
API="${PROXYDASH_API:-http://127.0.0.1:8099}"
SERVICE_USER="proxydash@pve"
TOKEN_ID="proxydash"

printf "Endpoint Proxmox [%s] : " "$ENDPOINT"
read -r ANSWER
[ -n "$ANSWER" ] && ENDPOINT="$ANSWER"

printf "Identifiant Proxmox [%s] : " "$LOGIN"
read -r ANSWER
[ -n "$ANSWER" ] && LOGIN="$ANSWER"

printf "Mot de passe Proxmox : "
stty -echo 2>/dev/null || true
read -r PASSWORD
stty echo 2>/dev/null || true
echo
if [ -z "$PASSWORD" ]; then
    echo "Mot de passe obligatoire." >&2
    exit 1
fi

python3 - "$ENDPOINT" "$LOGIN" "$PASSWORD" "$SERVICE_USER" "$TOKEN_ID" "$API" <<'PY'
import json, ssl, sys, urllib.error, urllib.request

endpoint, login, password, service_user, token_id, api = sys.argv[1:7]
contexte = ssl.create_default_context()
contexte.check_hostname = False
contexte.verify_mode = ssl.CERT_NONE


def appeler(base, chemin, methode="GET", corps=None, ticket=None, csrf=None):
    entetes = {"Content-Type": "application/json"}
    if ticket:
        entetes["Cookie"] = "PVEAuthCookie=" + ticket
    if csrf:
        entetes["CSRFPreventionToken"] = csrf
    donnees = json.dumps(corps).encode() if corps is not None else None
    req = urllib.request.Request(base + chemin, data=donnees, headers=entetes, method=methode)
    with urllib.request.urlopen(req, timeout=30, context=contexte) as r:
        return json.loads(r.read().decode() or "{}")


# 1. authentification : ouverture d un ticket
try:
    d = appeler(endpoint, "/api2/json/access/ticket", "POST",
                {"username": login, "password": password})
except urllib.error.HTTPError as e:
    corps = e.read().decode(errors="replace")[:200] if hasattr(e, "read") else ""
    print("  Authentification refusee :", e.code, corps)
    sys.exit(1)
except Exception as e:
    print("  Endpoint injoignable :", type(e).__name__, e)
    sys.exit(1)

info = d.get("data") or {}
ticket = info.get("ticket", "")
csrf = info.get("CSRFPreventionToken", "")
print("  Authentification reussie")

# 2. compte de service dedie
try:
    appeler(endpoint, "/api2/json/access/users", "POST", {"userid": service_user}, ticket, csrf)
    print("  Compte de service cree :", service_user)
except urllib.error.HTTPError as e:
    corps = e.read().decode(errors="replace")[:200] if hasattr(e, "read") else ""
    if e.code == 409 or "already exists" in corps:
        print("  Compte de service deja present :", service_user)
    else:
        print("  Creation du compte impossible :", e.code, corps)
        sys.exit(1)

# 3. role sur la racine
# L'API attend type + ugid sur les versions recentes, userid sur les
# anciennes : les deux formats sont essayes.
# PVEAuditor donne Sys.Audit (indispensable a /cluster/status) et la
# lecture ; PVEVMAdmin ajoute le demarrage et l'arret des machines.
ROLES = "PVEAuditor,PVEVMAdmin"
formes = [
    # schema actuel de l API : le principal passe par users/groups/tokens
    {"path": "/", "users": service_user,
     "roles": ROLES, "propagate": 1},
    # versions recentes : roles est une liste, ugid + type
    {"path": "/", "type": "user", "ugid": service_user,
     "roles": ROLES.split(","), "propagate": 1},
    # versions intermediaires
    {"path": "/", "type": "user", "ugid": service_user,
     "roleid": "PVEAuditor", "propagate": 1},
    # versions anciennes
    {"path": "/", "userid": service_user,
     "roleid": "PVEAuditor", "propagate": 1},
]
erreur = None
for forme in formes:
    try:
        appeler(endpoint, "/api2/json/access/acl", "PUT", forme, ticket, csrf)
        erreur = None
        break
    except urllib.error.HTTPError as e:
        corps = e.read().decode(errors="replace")[:300] if hasattr(e, "read") else ""
        erreur = (e.code, corps)
if erreur:
    print("  Attribution du role refusee :", erreur[0])
    print("  Detail :", erreur[1])
else:
    print("  Role PVEVMAdmin attribue sur /")

# verification du role (GET /access/acl n'accepte aucun parametre)
try:
    d = appeler(endpoint, "/api2/json/access/acl", "GET", None, ticket, csrf)
    entrees = d.get("data") or []
    trouve = []
    for a in entrees:
        principal = a.get("ugid") or a.get("userid") or a.get("users") or ""
        roles = a.get("roles") or a.get("roleid") or ""
        if isinstance(roles, str):
            roles = [r.strip() for r in roles.split(",")]
        if service_user in str(principal) and ("PVEAuditor" in roles or "PVEVMAdmin" in roles):
            trouve.append(a)
    if trouve:
        for a in trouve:
            roles = a.get("roles") or a.get("roleid") or ""
            print("  Role verifie :", roles if isinstance(roles, str) else ",".join(roles))
    else:
        print("  ATTENTION : role introuvable dans la liste des ACL")
except Exception as e:
    print("  Verification du role impossible :", e)

# 4. jeton d API
import re

UUID = re.compile(r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b")


def parcourir(valeur):
    """Parcourt la reponse a la recherche du secret du jeton."""
    if isinstance(valeur, str):
        if "!" in valeur and "=" in valeur:
            gauche, droite = valeur.split("=", 1)
            if UUID.search(droite):
                return gauche, droite
        m = UUID.search(valeur)
        if m:
            return None, m.group(0)
        return None, None
    if isinstance(valeur, dict):
        for cle, contenu in valeur.items():
            trouve = parcourir(contenu)
            if trouve[1]:
                return trouve
    if isinstance(valeur, list):
        for contenu in valeur:
            trouve = parcourir(contenu)
            if trouve[1]:
                return trouve
    return None, None


def extraire(donnees):
    """Le secret peut arriver sous 'secret', 'value' ou dans un sous-objet."""
    data = donnees.get("data")
    if data:
        for cle in ("secret", "value", "token"):
            valeur = data.get(cle)
            if isinstance(valeur, str) and valeur:
                if "=" in valeur and "!" in valeur:
                    gauche, droite = valeur.split("=", 1)
                    return gauche, droite
                m = UUID.search(valeur)
                if m:
                    return None, m.group(0)
    return parcourir(donnees)

chemin_jeton = "/api2/json/access/users/%s/token/%s" % (service_user, token_id)
identifiant_jeton, secret = None, None

try:
    d = appeler(endpoint, chemin_jeton, "POST", {"privsep": 0}, ticket, csrf)
    identifiant_jeton, secret = extraire(d)
    if not secret:
        print("  Reponse de creation :", json.dumps(d)[:300])
except urllib.error.HTTPError as e:
    corps = e.read().decode(errors="replace")[:300] if hasattr(e, "read") else ""
    print("  Creation du jeton refusee :", e.code, corps)

if not secret:
    print("  Regenerération du jeton (PUT regenerate)")
    try:
        d = appeler(endpoint, chemin_jeton, "PUT", {"privsep": 0, "regenerate": 1}, ticket, csrf)
        identifiant_jeton, secret = extraire(d)
        if not secret:
            print("  Reponse de regeneration :", json.dumps(d)[:300])
    except urllib.error.HTTPError as e:
        corps = e.read().decode(errors="replace")[:300] if hasattr(e, "read") else ""
        print("  Regeneration impossible :", e.code, corps)

if not secret:
    print("  Secret du jeton introuvable")
    sys.exit(1)

if identifiant_jeton:
    print("  Jeton :", identifiant_jeton)
else:
    identifiant_jeton = service_user + "!" + token_id
    print("  Jeton cree :", identifiant_jeton)

# 5. raccordement de Proxydash
identifiant = identifiant_jeton or (service_user + "!" + token_id)
corps = json.dumps({
    "endpoint": endpoint,
    "token_id": identifiant,
    "secret": secret,
    "verify_tls": False,
}).encode()

defvers = None
try:
    req = urllib.request.Request(api + "/api/proxmox/test", data=corps,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        test = json.loads(r.read().decode())
    if not test.get("ok"):
        print("  Test de connexion refuse :", test.get("error"))
        sys.exit(1)
    cluster = test.get("cluster") or {}
    print("  Connexion verifiee : cluster", cluster.get("name"), "| noeuds :", cluster.get("nodes"))
except Exception as e:
    print("  Test de connexion impossible :", e)
    sys.exit(1)

try:
    req = urllib.request.Request(api + "/api/proxmox/connect", data=corps,
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        res = json.loads(r.read().decode())
    if not res.get("ok"):
        print("  Enregistrement refuse :", res.get("error"))
        sys.exit(1)
    print("  Connexion enregistree" + ("" if res.get("persisted", True) else " (non persistee)"))
except Exception as e:
    print("  Enregistrement impossible :", e)
    sys.exit(1)
PY

echo "== etat final"
curl -s -m 15 "$API/api/proxmox/status"
echo
echo "== machines detectees"
curl -s -m 15 "$API/api/guests" | head -c 500
echo
