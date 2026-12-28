#!/usr/bin/env bash
# Remet une sauvegarde dans un répertoire VIDE. N'écrase jamais rien, ne démarre rien.
#
#   restore.sh <archive.tar.age> <clé-privée-age> <répertoire> [journal]
#
# `journal`, pour le service central : le journal le plus récent que l'on ait — un répertoire
# (l'ancien /var/lib/ebc-server) ou l'archive server-log.tar.age. Sans lui, ce qui a été annulé
# depuis la sauvegarde pourrait revivre : lire INCIDENTS.md, « Restaurer ».
set -euo pipefail
umask 077

if [ $# -lt 3 ]; then
  sed -n '2,9p' "$0" >&2
  exit 2
fi
archive=$1 identity=$2 target=$3 log=${4:-}
if [ -e "$target" ] && [ -n "$(ls -A "$target")" ]; then
  echo "$target n'est pas vide : choisir un répertoire neuf" >&2
  exit 1
fi
mkdir -p "$target"
chmod 700 "$target"
age -d -i "$identity" "$archive" | tar -C "$target" -xf - --no-same-owner
[ -f "$target/db.json" ] || { echo "l'archive ne contient pas de db.json" >&2; exit 1; }

if [ -n "$log" ]; then
  newer=$log
  if [ -f "$log" ]; then
    newer=$(mktemp -d)
    trap 'rm -rf "$newer"' EXIT
    age -d -i "$identity" "$log" | tar -C "$newer" -xf - --no-same-owner
  fi
  last() { tail -qn 1 "$1/audit.log" 2>/dev/null | sed -n 's/^{"seq":\([0-9]*\),.*/\1/p'; }
  have=$(last "$target") found=$(last "$newer")
  if [ "${found:-0}" -ge "${have:-0}" ] && [ -f "$newer/audit.log" ]; then
    rm -f "$target"/audit*.log
    find "$newer" -maxdepth 1 -name 'audit*.log' -exec cp {} "$target/" \;
    echo "journal repris jusqu'à la ligne $found (la sauvegarde s'arrêtait à ${have:-0})"
  else
    echo "le journal donné est plus ancien que celui de la sauvegarde : ignoré" >&2
  fi
fi
find "$target" -type d -exec chmod 700 {} +
find "$target" -type f -exec chmod 600 {} +
echo "restauré dans $target ; suite : INCIDENTS.md, « Restaurer »"
