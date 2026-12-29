#!/usr/bin/env bash
#
# `auxi snapshots delete NUMERO...` (0.7.0; plusieurs a la fois en 0.7.2):
# supprimer des points de restauration depuis la page Restauration du centre.
#
# Ce qui compte, ce sont les REFUS: l'etat d'origine (le recours ultime), le
# point le plus recent (« sauf la derniere », aporler, 2026-12-29) et
# l'instantane sur lequel la machine a demarre ne partent jamais; un « pre »
# emporte son « post ». snapper est simule.
#
# Usage: bash tests/test-snapshot-delete.sh
set -uo pipefail

export LANG=C.UTF-8 LANGUAGE= LC_ALL= LC_MESSAGES=
AUXI_BIN="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/packages/auxi-cli/auxi"
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT
CALLS="${WORK}/calls"
export AUXI_PROC_CMDLINE="${WORK}/cmdline"
printf 'BOOT_IMAGE=/@/boot/vmlinuz root=UUID=x rootflags=subvol=@ rw\n' >"${AUXI_PROC_CMDLINE}"

source "${AUXI_BIN}" >/dev/null
set +e
require_root_for_config() { return 0; }
snapshots_available() { return 0; }
# Ordre des colonnes de snapper 0.10 (Debian 13), lu par l'en-tete.
snapper() {
  case " $* " in
    *" list "*)
      cat <<'CSV'
config,subvolume,number,default,active,type,pre-number,date,user,used-space,cleanup,description,userdata
root,/,0,no,yes,single,,,root,,,current,
root,/,1,no,no,single,,2026-12-01 10:00:00,root,,,Installation initiale AuxiNuxOS,important=yes
root,/,5,no,no,pre,,2026-12-10 10:00:00,root,,number,apt install vlc,auxi=1
root,/,6,no,no,post,5,2026-12-10 10:01:00,root,,number,,auxi=1
root,/,7,no,no,single,,2026-12-11 10:00:00,root,,,Avant essai pilote,auxi=1
root,/,8,no,no,pre,,2026-12-12 10:00:00,root,,number,apt upgrade,auxi=1
root,/,9,no,no,post,8,2026-12-12 10:01:00,root,,number,,auxi=1
CSV
      ;;
    *) echo "snapper $*" >>"${CALLS}" ;;
  esac
}

fail=0
check() {
  if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  ECHEC $1: attendu [$3] obtenu [$2]"; fail=1; fi
}
run() { : >"${CALLS}"; out="$( (set -e; run_snapshot_list "$@") </dev/null 2>&1)"; rc=$?; }

echo "== 1. Point manuel =="
run delete 7
check "accepte" "${rc}" "0"
check "snapper delete 7 seul" "$(cat "${CALLS}")" "snapper -c root delete 7"

echo "== 2. Un « pre » emporte son « post » =="
run delete 5
check "accepte" "${rc}" "0"
check "snapper delete 5 6" "$(cat "${CALLS}")" "snapper -c root delete 5 6"

echo "== 3. Refus =="
run delete 1
check "etat d'origine refuse" "${rc}" "65"
check "etat d'origine: rien supprime" "$(cat "${CALLS}")" ""
run delete 42
check "inconnu refuse" "${rc}" "69"
run delete 0
check "0 (la racine courante) refuse" "${rc}" "64"
run delete 7x
check "numero invalide refuse" "${rc}" "64"
printf 'BOOT_IMAGE=/@snapshots/7/snapshot/boot/vmlinuz rootflags=subvol=@snapshots/7/snapshot auxinux.snapshot=1\n' >"${AUXI_PROC_CMDLINE}"
run delete 7
check "instantane demarre refuse" "${rc}" "65"
check "instantane demarre: rien supprime" "$(cat "${CALLS}")" ""
run delete 5
check "un autre reste supprimable" "${rc}" "0"
# Audit du 2026-12-18: « 07 » designait le meme instantane sans etre refuse,
# et demarre sur le « post » 6, supprimer le « pre » 5 emportait le 6.
run delete 07
check "instantane demarre refuse aussi sous la forme 07" "${rc}" "65"
check "07: rien supprime" "$(cat "${CALLS}")" ""
printf 'BOOT_IMAGE=/@snapshots/6/snapshot/boot/vmlinuz rootflags=subvol=@snapshots/6/snapshot auxinux.snapshot=1\n' >"${AUXI_PROC_CMDLINE}"
run delete 5
check "le « pre » dont le « post » est demarre est refuse" "${rc}" "65"
check "paire demarree: rien supprime" "$(cat "${CALLS}")" ""
run delete 00
check "00 refuse comme 0" "${rc}" "64"
run bidule
check "sous-commande inconnue" "${rc}" "64"

echo "== 4. Plusieurs points =="
printf 'BOOT_IMAGE=/@/boot/vmlinuz root=UUID=x rootflags=subvol=@ rw\n' >"${AUXI_PROC_CMDLINE}"
run delete 7 5
check "accepte" "${rc}" "0"
check "une seule commande, paire comprise" "$(cat "${CALLS}")" "snapper -c root delete 7 5 6"
run delete 7 07 5 6
check "doublons ecartes" "$(cat "${CALLS}")" "snapper -c root delete 7 5 6"
run delete 8
check "le plus recent est refuse" "${rc}" "65"
run delete 5 7 8
check "le plus recent dans une liste: refus" "${rc}" "65"
check "le plus recent dans une liste: rien ne part" "$(cat "${CALLS}")" ""
run delete 5 1
check "l'etat d'origine dans une liste: refus" "${rc}" "65"
check "l'etat d'origine dans une liste: rien ne part" "$(cat "${CALLS}")" ""
run delete 5 abc
check "un numero invalide dans une liste: refus" "${rc}" "64"
check "numero invalide: rien ne part" "$(cat "${CALLS}")" ""
run delete
check "sans numero: usage" "${rc}" "64"

if [[ "${fail}" -eq 0 ]]; then echo "TOUS LES TESTS PASSENT"; else echo "ECHEC"; exit 1; fi
