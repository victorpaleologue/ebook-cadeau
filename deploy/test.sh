#!/usr/bin/env bash
# Essai du kit sur cette machine : sauvegarder → continuer → restaurer → démarrer, et un cadeau
# annulé reste annulé. Avec `caddy` dans le PATH : adresse du visiteur, limites, journaux sans code.
#
#   cargo build -p ebc-server -p ebc-shelf && deploy/test.sh
#
# Il faut `age` et Node ≥ 18. N'essaie ni TLS, ni systemd, ni un vrai hébergeur.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$here/..
bin=${EBC_BIN_DIR:-$root/target/debug}
tmp=$(mktemp -d)
pids=()
cleanup() {
  for pid in "${pids[@]:-}"; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
  rm -rf "$tmp"
}
trap cleanup EXIT
fail() { echo "ÉCHEC : $*" >&2; exit 1; }
port() { node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})'; }

core=$(port)
export EBC_DEV_MODE=1 EBC_BIND=127.0.0.1:$core EBC_PUBLIC_URL=http://127.0.0.1:$core
export EBC_TRUST_PROXY=1 EBC_PARTNERS=$root/crates/ebc-server/partners.dev.toml
# Le même secret avant et après : il n'est pas dans la sauvegarde.
EBC_CODE_SECRET=$("$bin/ebc-server" genkey); export EBC_CODE_SECRET

start() { # répertoire de données, journal
  EBC_DATA_DIR=$1 "$bin/ebc-server" 2>"$2" &
  pids+=($!); server=$!
  for _ in $(seq 100); do
    curl -fs "http://127.0.0.1:$core/healthz" >/dev/null && return
    sleep 0.1
  done
  cat "$2" >&2; fail "le service ne démarre pas"
}
stop() { kill "$server"; wait "$server" 2>/dev/null || true; }
status() { curl -s -o /dev/null -w '%{http_code}' -H 'X-Forwarded-For: 198.51.100.7' "http://127.0.0.1:$core/k/$1"; }
cat >"$tmp/api.mjs" <<'JS'
import { pathToFileURL } from 'node:url';
const { EbcPartner } = await import(pathToFileURL(process.argv[2]));
const [, , , base, method, path, body = ''] = process.argv;
const host = new URL(base).host;
const ebc = new EbcPartner({ partnerId: 'grande-enseigne', secrets: ['dev-secret-grande-enseigne-0123456789'], myHost: '127.0.0.1:8102', coreHost: host });
const answer = await fetch(base + path, { method, body: body || undefined, headers: { 'Content-Type': 'application/json', ...ebc.sign(method, path, body) } });
const text = await answer.text();
if (!answer.ok) { console.error(answer.status, text); process.exit(1); }
const json = JSON.parse(text);
console.log(json.id ?? '', json.code ?? '');
JS
api() { node "$tmp/api.mjs" "$root/crates/ebc-partner/samples/ebc-partner.mjs" "http://127.0.0.1:$core" "$@"; }
gift() { api POST /api/partner/v1/gifts "{\"order_ref\":\"$1\",\"book\":{\"title\":\"Candide\",\"isbn13\":\"9782070360024\"},\"recipient_name\":\"Sacha\",\"delivery\":{\"type\":\"reseller_redirect\",\"url\":\"http://127.0.0.1:8102/cadeau\"}}"; }

echo "1. un service, trois cadeaux, une sauvegarde"
data=$tmp/server; mkdir "$data"
start "$data" "$tmp/1.log"
read -r _ kept < <(gift GARDE); read -r before gone < <(gift AVANT); read -r after late < <(gift APRES)
api POST "/api/partner/v1/gifts/$before/cancel" >/dev/null
age-keygen -o "$tmp/key" 2>/dev/null
EBC_BACKUP_RECIPIENT=$(age-keygen -y "$tmp/key"); export EBC_BACKUP_RECIPIENT
export EBC_BACKUP_DIR=$tmp/backups EBC_BACKUP_SERVER_DATA=$data EBC_BACKUP_SHELF_DATA=$tmp/shelf
"$here/backup.sh"
archive=$(ls "$tmp"/backups/server-2*.tar.age)
if grep -aq "Sacha\|db.json" "$archive"; then fail "l'archive est lisible"; fi

echo "2. après la sauvegarde : une annulation, une copie du journal, puis le serveur est perdu"
api POST "/api/partner/v1/gifts/$after/cancel" >/dev/null
"$here/backup.sh" --log-only
[ "$(status "$late")" = 410 ] || fail "l'annulation n'a pas pris"
stop

echo "3. restauration avec le journal : rien de ce qui était annulé ne revit"
"$here/restore.sh" "$archive" "$tmp/key" "$tmp/restored" "$tmp/backups/server-log.tar.age"
EBC_DATA_DIR=$tmp/restored "$bin/ebc-server" check 2>/dev/null
start "$tmp/restored" "$tmp/2.log"
[ "$(status "$kept")" = 200 ] || fail "le cadeau gardé ne répond plus"
[ "$(status "$gone")" = 410 ] || fail "un cadeau annulé avant la sauvegarde revit"
[ "$(status "$late")" = 410 ] || fail "un cadeau annulé APRÈS la sauvegarde revit"

if command -v caddy >/dev/null; then
  echo "4. derrière Caddy : visiteurs distingués, tailles limitées, aucun code dans les journaux"
  front=$(port)
  sed -e "s#^ebk.example {#http://127.0.0.1:$front {#" -e "s#127.0.0.1:8080#127.0.0.1:$core#" \
    -e "s#/var/log/caddy#$tmp#" -e "s#^\temail .*#\tadmin off\n\tauto_https off#" \
    -e '/^etagere.example {/,$d' "$here/Caddyfile" >"$tmp/Caddyfile"
  caddy run --config "$tmp/Caddyfile" --adapter caddyfile 2>"$tmp/caddy.err" &
  pids+=($!)
  for _ in $(seq 100); do curl -fs "http://127.0.0.1:$front/healthz" >/dev/null && break; sleep 0.1; done
  through() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
  [ "$(through "http://127.0.0.1:$front/k/$kept")" = 200 ] || fail "la page ne passe pas par Caddy"
  head -c 300000 /dev/zero >"$tmp/big"
  code=$(through -X POST --data-binary "@$tmp/big" "http://127.0.0.1:$front/signaler")
  # Selon sa version, Caddy répond 413, ou 502 parce qu'il a coupé l'envoi.
  [[ $code = 413 || $code = 400 || $code = 502 ]] || fail "un formulaire de 300 Ko passe : $code"
  if grep -q "does not say who the client is" "$tmp/2.log"; then fail "l'adresse transmise n'est pas lisible"; fi
  stop
  through "http://127.0.0.1:$front/k/$kept" >/dev/null || true
  sleep 0.5
  [ -s "$tmp/ebk.log" ] || fail "aucun journal"
  if grep -qi "$kept" "$tmp/ebk.log" "$tmp/caddy.err"; then fail "un code est dans un journal de Caddy"; fi
  grep -q '"remote_ip"\|"remote_addr"' "$tmp/ebk.log" || fail "le journal ne donne pas l'adresse IP"
else
  echo "4. caddy absent : serveur frontal non essayé"
  stop
fi

echo "5. restauration SANS journal récent : le danger que dit INCIDENTS.md est réel"
"$here/restore.sh" "$archive" "$tmp/key" "$tmp/old"
start "$tmp/old" "$tmp/3.log"
[ "$(status "$gone")" = 410 ] || fail "un cadeau annulé avant la sauvegarde revit"
[ "$(status "$late")" = 200 ] || fail "l'essai ne montre plus le danger : relire INCIDENTS.md"
stop

echo "6. l'étagère : sauvegarde, restauration, vérification"
mkdir -p "$tmp/shelf"
shelf=$(port)
EBC_SHELF_DEV_MODE=1 EBC_SHELF_BIND=127.0.0.1:$shelf EBC_SHELF_PUBLIC_URL=http://127.0.0.1:$shelf \
  EBC_SHELF_DATA_DIR=$tmp/shelf EBC_SHELF_OPERATOR_EMAIL=a@exemple.fr EBC_CORE_URL=http://127.0.0.1:$core \
  EBC_SHELF_PARTNER_SECRET=dev-secret-etagere-0123456789 "$bin/ebc-shelf" 2>"$tmp/shelf.log" &
pids+=($!); server=$!
for _ in $(seq 100); do curl -fs "http://127.0.0.1:$shelf/healthz" >/dev/null && break; sleep 0.1; done
EBC_BACKUP_SERVER_DATA=$tmp/none "$here/backup.sh"
stop
"$here/restore.sh" "$(ls "$tmp"/backups/shelf-2*.tar.age)" "$tmp/key" "$tmp/shelf-restored"
EBC_SHELF_DATA_DIR=$tmp/shelf-restored "$bin/ebc-shelf" check
echo "OK"
