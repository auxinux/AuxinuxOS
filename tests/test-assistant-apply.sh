#!/usr/bin/env bash
#
# auxinux-assistant-apply: ce que l'assistant de premier demarrage execute en
# root pour installer la selection.
#
# auxi et auxinux-profile sont remplaces par des stubs qui consignent leurs
# appels (AUXINUX_ASSISTANT_TEST_ROOT, honore hors root seulement). Cas
# critiques: une application indisponible ne doit pas priver la personne des
# autres, et un identifiant commencant par un tiret ne doit jamais atteindre
# apt ou flatpak, ou il serait lu comme une option.
#
# Usage: bash tests/test-assistant-apply.sh
set -uo pipefail

HELPER="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/packages/auxinux-center/helper/auxinux-assistant-apply"
if [[ "${EUID}" -eq 0 ]]; then
  echo "a lancer SANS root: en root, le helper ignore les stubs (c'est voulu)" >&2
  exit 77
fi

T="$(mktemp -d)"
trap 'rm -rf "${T}"' EXIT
export AUXINUX_ASSISTANT_TEST_ROOT="${T}"
CALLS="${T}/calls"
mkdir -p "${T}/sources.list.d"

cat >"${T}/auxi" <<STUB
#!/usr/bin/env bash
echo "auxi \$*" >>"${CALLS}"
# Simule une application Flatpak indisponible sur Flathub.
[[ " \$* " == *" org.absent.App "* ]] && { echo "error: org.absent.App not found" >&2; exit 1; }
exit 0
STUB
cat >"${T}/auxinux-profile" <<STUB
#!/usr/bin/env bash
echo "auxinux-profile \$*" >>"${CALLS}"
STUB
chmod +x "${T}/auxi" "${T}/auxinux-profile"

fail=0
check() {
  if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  ECHEC $1: attendu [$3] obtenu [$2]"; fail=1; fi
}
reset() { : >"${CALLS}"; }

echo "== 1. Selection complete, avec Brave (Flatpak depuis le 2026-10-29) =="
reset
out="$(bash "${HELPER}" --profil gaming --flatpak com.brave.Browser --flatpak org.mozilla.thunderbird --flatpak com.usebottles.bottles 2>&1)"
check "code de sortie" "$?" "0"
check "quatre etapes annoncees" "$(grep -c '^auxinux-etape:' <<<"${out}")" "4"
check "premiere etape" "$(grep -m1 '^auxinux-etape:' <<<"${out}")" "auxinux-etape:1:4:Profil d'usage: gaming"
check "profil applique" "$(grep -c '^auxinux-profile set gaming$' "${CALLS}")" "1"
check "Brave installe en Flatpak" "$(grep -c 'install --flatpak com.brave.Browser' "${CALLS}")" "1"
check "un appel par Flatpak" "$(grep -c 'install --flatpak' "${CALLS}")" "3"
check "aucun appel apt" "$(grep -c -- '--deb' "${CALLS}")" "0"

echo "== 2. Brave Origin (0.7.0): depot officiel de Brave, en DEB =="
reset
bash "${HELPER}" --brave >/dev/null 2>&1
check "l'ancienne option --brave est refusee" "$?" "64"
check "rien n'a ete execute" "$(wc -l <"${CALLS}" | tr -d ' ')" "0"
SRC="${T}/sources.list.d/brave-browser-release.sources"
# Sans la cle livree par auxinuxos-release: echec, sans depot ni apt.
out="$(bash "${HELPER}" --brave-origin --flatpak org.videolan.VLC 2>&1)"
check "sans cle: echec rendu" "$?" "1"
check "sans cle: aucun depot ecrit" "$([[ -e ${SRC} ]] && echo oui || echo non)" "non"
check "sans cle: apt pas appele" "$(grep -c -- '--deb' "${CALLS}")" "0"
check "sans cle: VLC installe quand meme" "$(grep -c 'install --flatpak org.videolan.VLC' "${CALLS}")" "1"
check "sans cle: echec nomme" "$(grep -c 'Échec pour: brave-origin' <<<"${out}")" "1"
reset
printf 'cle' >"${T}/brave.gpg"
touch "${T}/sources.list.d/brave-browser-release.sources.disabled"
out="$(bash "${HELPER}" --brave-origin 2>&1)"
check "code de sortie" "$?" "0"
check "une seule etape" "$(grep -c '^auxinux-etape:' <<<"${out}")" "1"
check "depot ecrit" "$(grep -c '^URIs: https://brave-browser-apt-release.s3.brave.com$' "${SRC}")" "1"
check "depot signe par NOTRE cle (pas celle de brave-keyring)" "$(grep '^Signed-By:' "${SRC}")" "Signed-By: ${T}/brave.gpg"
check "ancien depot desactive retire" "$([[ -e ${SRC}.disabled ]] && echo oui || echo non)" "non"
check "index rafraichis AVANT l'installation" "$(sed -n 1p "${CALLS}")" "auxi --yes --progress update --deb"
check "brave-origin installe en DEB" "$(sed -n 2p "${CALLS}")" "auxi --yes --progress install --deb brave-origin"
# Depot deja ajoute a la main sous un autre nom: on n'en cree pas un second
# (deux Signed-By pour un meme depot = plus aucun apt update).
reset
rm -f "${SRC}"
printf 'deb [signed-by=/x.gpg] https://brave-browser-apt-release.s3.brave.com/ stable main\n' \
  >"${T}/sources.list.d/brave-a-la-main.list"
bash "${HELPER}" --brave-origin >/dev/null 2>&1
check "depot existant: code de sortie" "$?" "0"
check "depot existant: pas de second depot" "$([[ -e ${SRC} ]] && echo oui || echo non)" "non"
check "depot existant: brave-origin installe" "$(grep -c 'install --deb brave-origin' "${CALLS}")" "1"
rm -f "${T}/sources.list.d/brave-a-la-main.list"
reset
bash "${HELPER}" --deb vlc >/dev/null 2>&1
check "--deb: code de sortie" "$?" "0"
check "--deb: index rafraichis AVANT l'installation" "$(sed -n 1p "${CALLS}")" "auxi --yes --progress update --deb"
check "--deb: paquet installe" "$(sed -n 2p "${CALLS}")" "auxi --yes --progress install --deb vlc"

echo "== 3. Une application indisponible n'emporte pas les autres =="
reset
out="$(bash "${HELPER}" --flatpak org.absent.App --flatpak org.videolan.VLC 2>&1)"
check "echec rendu" "$?" "1"
check "la suivante est quand meme installee" "$(grep -c 'install --flatpak org.videolan.VLC' "${CALLS}")" "1"
check "l'echec est nomme" "$(grep -c 'Échec pour: org.absent.App' <<<"${out}")" "1"

echo "== 4. Arguments refuses AVANT toute action =="
reset
bash "${HELPER}" --flatpak --force-everything >/dev/null 2>&1
check "tiret initial refuse" "$?" "64"
bash "${HELPER}" --profil root >/dev/null 2>&1
check "profil inconnu refuse" "$?" "64"
bash "${HELPER}" --deb 'vlc;rm' >/dev/null 2>&1
check "caractere hors liste refuse" "$?" "64"
# « apt-get install sudo- » RETIRE sudo: jamais sous une invite « installer ».
bash "${HELPER}" --deb 'sudo-' >/dev/null 2>&1
check "tiret final refuse (retrait deguise)" "$?" "64"
check "rien n'a ete execute" "$(wc -l <"${CALLS}" | tr -d ' ')" "0"

echo "== 5. Couche Windows a la demande (0.7.1) =="
reset
bash "${HELPER}" --windows >/dev/null 2>&1
check "sans liste (Edition ARM): refuse" "$?" "64"
cat >"${T}/dpkg" <<STUB
#!/usr/bin/env bash
[[ "\$1" == --print-foreign-architectures ]] && { cat "${T}/arch" 2>/dev/null; exit 0; }
echo "dpkg \$*" >>"${CALLS}"
echo i386 >"${T}/arch"
STUB
chmod +x "${T}/dpkg"
printf '# commentaire\nwine\nwine32:i386\n' >"${T}/couche-windows.list"
out="$(bash "${HELPER}" --windows 2>&1)"
check "code de sortie" "$?" "0"
check "i386 declaree, PUIS index, PUIS paquets de la liste" "$(paste -sd'|' "${CALLS}")" \
  "dpkg --add-architecture i386|auxi --yes --progress update --deb|auxi --yes --progress install --deb wine wine32:i386"
check "une etape annoncee" "$(grep -c '^auxinux-etape:1:1:' <<<"${out}")" "1"
reset
bash "${HELPER}" --windows >/dev/null 2>&1
check "i386 deja declaree: pas redemandee" "$(grep -c '^dpkg' "${CALLS}")" "0"
reset
printf 'sudo-\n' >"${T}/couche-windows.list"
bash "${HELPER}" --windows >/dev/null 2>&1
check "liste abimee (retrait deguise): refusee" "$?" "64"
check "rien n'a ete execute" "$(wc -l <"${CALLS}" | tr -d ' ')" "0"

echo "== 6. Rien a faire =="
reset
check "sans argument" "$(bash "${HELPER}" 2>&1)" "Rien à installer."

if [[ "${fail}" -eq 0 ]]; then echo "TOUS LES TESTS PASSENT"; else echo "ECHEC"; fi
exit "${fail}"
