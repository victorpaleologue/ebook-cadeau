#!/usr/bin/env bash
# Sauvegarde chiffrée des données d'eBook Cadeau, service en marche.
#
#   ebc-backup              une archive par service (db.json, fichiers, journal), puis ménage
#   ebc-backup --log-only   seulement le journal des opérations du service central
#
# Réglages (/etc/ebc/backup.env) :
#   EBC_BACKUP_RECIPIENT   clé publique `age1…` : ce serveur chiffre et ne peut pas relire
#   EBC_BACKUP_DIR         où écrire (défaut /var/backups/ebc)
#   EBC_BACKUP_DAYS        durée de conservation (défaut 30 jours : celle promise au contrat)
#   EBC_BACKUP_SERVER_DATA, EBC_BACKUP_SHELF_DATA   répertoires de données (défaut /var/lib/…)
#   EBC_BACKUP_PUSH        commande qui copie un fichier hors du serveur ; reçoit son chemin
#
# La clé des codes (/etc/ebc/code-secret) n'est JAMAIS dans l'archive : base et clé réunies
# donnent tous les codes. Elle se garde ailleurs, hors ligne.
set -euo pipefail
umask 077

: "${EBC_BACKUP_RECIPIENT:?clé publique age manquante (age-keygen, sur une autre machine)}"
out=${EBC_BACKUP_DIR:-/var/backups/ebc}
days=${EBC_BACKUP_DAYS:-30}
server=${EBC_BACKUP_SERVER_DATA:-/var/lib/ebc-server}
shelf=${EBC_BACKUP_SHELF_DATA:-/var/lib/ebc-shelf}
stamp=$(date -u +%Y%m%dT%H%M%SZ)
mkdir -p "$out"
work=$(mktemp -d "$out/.work.XXXXXX")
trap 'rm -rf "$work"' EXIT

# Chiffre $1 (répertoire) vers $2 : le nom définitif n'apparaît qu'une fois tout écrit.
seal() {
  tar -C "$1" -cf - . | age -r "$EBC_BACKUP_RECIPIENT" -o "$2.part"
  sync "$2.part"
  mv "$2.part" "$2"
  if [ -n "${EBC_BACKUP_PUSH:-}" ]; then
    # Mots séparés voulus : « scp -q -i … » ; le fichier est ajouté à la fin.
    # shellcheck disable=SC2086
    $EBC_BACKUP_PUSH "$2"
  fi
}

copy_log() {
  # Les mois archivés d'abord, puis le fichier courant : rien ne manque entre les deux.
  find "$server" -maxdepth 1 -name 'audit-*.log' -exec cp -p {} "$1/" \;
  if [ -f "$server/audit.log" ]; then cp -p "$server/audit.log" "$1/"; fi
}

if [ "${1:-}" = "--log-only" ]; then
  [ -d "$server" ] || exit 0
  mkdir "$work/log"
  copy_log "$work/log"
  # Un seul exemplaire, remplacé : le journal ne fait que grandir.
  seal "$work/log" "$out/server-log.tar.age"
  exit 0
fi

done_any=0
if [ -f "$server/db.json" ]; then
  mkdir "$work/server"
  # db.json est remplacé d'un coup : la copie est toujours entière. Le journal vient APRÈS :
  # il contient alors tout ce que la base connaît.
  cp -p "$server/db.json" "$work/server/"
  if [ -d "$server/files" ]; then cp -a "$server/files" "$work/server/"; fi
  if [ -f "$server/initialised" ]; then cp -p "$server/initialised" "$work/server/"; fi
  copy_log "$work/server"
  seal "$work/server" "$out/server-$stamp.tar.age"
  done_any=1
fi
if [ -f "$shelf/db.json" ]; then
  mkdir "$work/shelf"
  # Un livre est écrit avant la fiche qui le nomme : la base d'abord, les fichiers ensuite.
  cp -p "$shelf/db.json" "$work/shelf/"
  cp -a "$shelf/files" "$work/shelf/"
  if [ -f "$shelf/deliveries.jsonl" ]; then cp -p "$shelf/deliveries.jsonl" "$work/shelf/"; fi
  seal "$work/shelf" "$out/shelf-$stamp.tar.age"
  done_any=1
fi
if [ "$done_any" = 0 ]; then
  echo "aucune donnée à sauvegarder : $server, $shelf" >&2
  exit 1
fi

# Une donnée effacée doit disparaître aussi des sauvegardes.
find "$out" -maxdepth 1 -type f \( -name 'server-2*.tar.age' -o -name 'shelf-2*.tar.age' \) \
  -mtime "+$((days - 1))" -delete
echo "sauvegarde $stamp écrite dans $out"
