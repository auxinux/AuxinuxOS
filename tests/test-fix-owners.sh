#!/usr/bin/env bash
#
# auxinux-fix-owners: rend a root les dossiers du systeme que les ISO jusqu'a
# la 0.7.0-20261215 livraient au nom du compte de construction.
#
# FAILLE A L'ORIGINE (audit du 2026-12-18): `sudo rsync -a overlays/ rootfs/`
# recopiait le proprietaire du checkout sur /, /etc, /usr... L'UID 1000 etant
# le premier compte d'une machine installee, ce compte pouvait modifier le
# systeme sans mot de passe. Le cas critique est double: la reparation doit
# TOUT reprendre (un seul dossier oublie suffit), et ne RIEN toucher sur un
# systeme sain ni dans /usr/local.
#
# Hors root, les fichiers du faux systeme appartiennent a celui qui lance le
# test: c'est la signature de la faille (proprietaire attendu: 0). Le
# systeme sain est simule en declarant cet UID comme attendu. chown est
# remplace par un faux qui journalise (il faudrait etre root).
#
# Usage: bash tests/test-fix-owners.sh
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FIX="${ROOT}/packages/release/root/usr/lib/auxinux/auxinux-fix-owners"
[[ "${EUID}" -ne 0 ]] || { echo "hors root seulement"; exit 0; }
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT

fail=0
check() {
  if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  ECHEC $1: attendu [$3] obtenu [$2]"; fail=1; fi
}

SYS="${WORK}/sys"
mkdir -p "${SYS}/etc/default" "${SYS}/etc/xdg/autostart" "${SYS}/usr/share/applications" \
  "${SYS}/usr/local/bin" "${SYS}/var" "${SYS}/home/marie"
touch "${SYS}/etc/default/grub" "${SYS}/usr/share/applications/a.desktop" "${SYS}/usr/local/bin/outil"
ln -s grub "${SYS}/etc/default/lien"
chmod 775 "${SYS}" "${SYS}/etc" "${SYS}/usr" "${SYS}/usr/share" "${SYS}/etc/default" "${SYS}/usr/local"
cat >"${WORK}/chown" <<'STUB'
#!/bin/sh
printf '%s\n' "$@" >>"${CHOWN_LOG}"
STUB
chmod +x "${WORK}/chown"
export CHOWN_LOG="${WORK}/chown.log" AUXINUX_OWNERS_ROOT="${SYS}" AUXINUX_OWNERS_CHOWN="${WORK}/chown"

echo "== 1. Systeme sain: rien n'est signale, rien n'est touche =="
out="$(AUXINUX_OWNERS_EXPECT="$(id -u)" "${FIX}" check)"; rc=$?
check "check: code 0" "${rc}" "0"
check "check: aucune ligne" "${out}" ""
AUXINUX_OWNERS_EXPECT="$(id -u)" "${FIX}" repair >/dev/null; rc=$?
check "repair: code 0" "${rc}" "0"
check "repair: aucun chown" "$([[ -e ${CHOWN_LOG} ]] && echo oui || echo non)" "non"
check "repair: modes intacts" "$(stat -c %a "${SYS}/etc")" "775"

echo "== 2. Faille presente: signalee =="
out="$("${FIX}" check)"; rc=$?
check "check: code 1" "${rc}" "1"
check "/, /etc et /usr nommes" "$(grep -cx -e / -e /etc -e /usr <<<"${out}")" "3"
check "/etc/default nomme" "$(grep -cx /etc/default <<<"${out}")" "1"

echo "== 3. Reparation =="
"${FIX}" repair >/dev/null; rc=$?
check "repair: code 0" "${rc}" "0"
for d in "" /etc /usr /usr/share /etc/default; do
  check "${d:-/}: plus d'ecriture pour le groupe" "$(stat -c %a "${SYS}${d}")" "755"
done
for p in "${SYS}/" "${SYS}/etc" "${SYS}/usr" "${SYS}/var" "${SYS}/etc/default/grub" \
         "${SYS}/usr/share/applications/a.desktop" "${SYS}/etc/default/lien"; do
  # (Le faux chown ne change rien: /etc et /usr sont donc vus deux fois.)
  check "rendu a root: ${p#"${SYS}"}" "$(grep -qxF "${p}" "${CHOWN_LOG}" && echo oui || echo non)" "oui"
done
check "chown ne suit pas les liens (-h) et pose root:root" "$(grep -cx -- '-h' "${CHOWN_LOG}")/$(grep -cx '0:0' "${CHOWN_LOG}")" \
  "$(grep -cx -- '-h' "${CHOWN_LOG}")/$(grep -cx -- '-h' "${CHOWN_LOG}")"
check "/usr/local laisse a son proprietaire" "$(grep -c '/usr/local' "${CHOWN_LOG}")" "0"
check "/usr/local garde ses droits" "$(stat -c %a "${SYS}/usr/local")" "775"
check "les dossiers personnels ne sont pas concernes" "$(grep -c '/home' "${CHOWN_LOG}")" "0"

echo "== 4. Branchements =="
check "postinst d'auxinuxos-release" \
  "$(grep -c 'auxinux-fix-owners repair' "${ROOT}/packages/release/debian/postinst")" "1"
check "la construction ne recopie plus le proprietaire du checkout" \
  "$(grep -c -- '--chown=root:root --chmod=D0755,F0644' "${ROOT}/image-builder/build-image.sh")" "1"
check "plus de rsync -a des overlays" \
  "$(grep -c 'rsync -a "${PROJECT_DIR}/image-builder/overlays/"' "${ROOT}/image-builder/build-image.sh")" "0"
check "check-rootfs refuse une image au nom d'un compte ordinaire" \
  "$(grep -c "au lieu de '0:0 755'" "${ROOT}/image-builder/scripts/check-rootfs.sh")" "1"
check "argument inconnu refuse" "$("${FIX}" purge >/dev/null 2>&1; echo $?)" "64"

if [[ "${fail}" -eq 0 ]]; then echo "TOUS LES TESTS PASSENT"; else echo "ECHEC"; fi
exit "${fail}"
