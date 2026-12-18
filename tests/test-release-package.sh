#!/usr/bin/env bash
#
# Paquet auxinuxos-release: la VERSION d'AuxiNux OS (une edition par ISO
# publiee) et les reglages du systeme installe.
#
# DEMANDE A L'ORIGINE (2026-10-09, aporler): quand une nouvelle version est
# publiee, la page Mises a jour doit l'annoncer et permettre d'y passer. Et
# un defaut latent trouve en chemin: /usr/lib/os-release appartient a
# base-files; une mise a jour de Debian aurait remis « Debian GNU/Linux 13 ».
#
# Construit les trois paquets avec un faux binaire du centre (AUXINUX_STRIP=0)
# et verifie leur contenu. L'installation reelle (detournement d'os-release,
# passage depuis la 0.2.2) est validee en VM.
#
# Usage: bash tests/test-release-package.sh
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
command -v dpkg-deb >/dev/null || { echo "dpkg-deb absent: test saute"; exit 0; }

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT

VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${ROOT}/packages/auxinux-center/Cargo.toml" | head -n1)"
printf '#!/bin/sh\necho "auxinux-center %s"\n' "${VERSION}" > "${WORK}/center"
chmod +x "${WORK}/center"

fail=0
check() {
  if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  ECHEC $1: attendu [$3] obtenu [$2]"; fail=1; fi
}
build() {
  AUXINUX_ARCH=amd64 AUXINUX_STRIP=0 AUXINUX_CENTER_BIN="${WORK}/center" AUXINUX_RELEASE="$1" \
    "${ROOT}/packages/build-debs.sh" --out "$2" >/dev/null 2>"${WORK}/err"
}

echo "== 1. Edition du jour, seconde ISO du meme jour =="
build "0.7.0+20261009.2" "${WORK}/out"
check "construit" "$?" "0"
DEB="${WORK}/out/auxinuxos-release_0.7.0+20261009.2_amd64.deb"
check "paquet d'edition present" "$([[ -f ${DEB} ]] && echo oui)" "oui"
field() { dpkg-deb -f "${DEB}" "$1"; }
check "version" "$(field Version)" "0.7.0+20261009.2"
check "resume lisible" "$(field Description | head -n1)" "AuxiNux OS 0.7.0, édition du 2026-10-09 (2)"
check "nouveautes = description longue" \
  "$(dpkg-deb -f "${DEB}" Description | tail -n +2 | grep -c 'Programmes Windows')" "1"
check "tire auxi et le centre de la livraison" \
  "$(field Depends | grep -c "auxi (>= ${VERSION}), auxinux-center (>= ${VERSION}), auxinuxos-agent-update (>= ${VERSION}), kernel-auxinuxos")" "1"
check "reprend kiorc au centre 0.2.2" "$(field Replaces)" "auxinux-center (<< 0.2.3)"
check "os-release porte l'edition" \
  "$(dpkg-deb --fsys-tarfile "${DEB}" | tar -xO ./usr/lib/os-release | grep -c '^BUILD_ID=20261009.2$')" "1"
check "os-release dit toujours AuxiNux OS" \
  "$(dpkg-deb --fsys-tarfile "${DEB}" | tar -xO ./usr/lib/os-release | grep -c '^PRETTY_NAME="AuxiNux OS ')" "1"
check "os-release nomme la variante pour AuxiPak" \
  "$(dpkg-deb --fsys-tarfile "${DEB}" | tar -xO ./usr/lib/os-release | grep -c '^VARIANT_ID=auxinuxos$')" "1"
for dep in "auxinux-shell (>= 0.3.33)" auxitext "auxipak (>= 1.0.11)" plymouth; do
  check "tire ${dep}" "$(field Depends | tr ',' '\n' | sed 's/^ *//' | grep -cxF "${dep}")" "1"
done
# 0.7.0: AuxiOffice, AuxiCorrect et AuxiMail ne sont plus exiges, seulement
# SUGGERES (autoremove ne les retire pas des machines qui les ont gardes).
for app in auxioffice auxicorrect auxi-mail; do
  check "n'exige plus ${app}" "$(field Depends | tr ',' '\n' | sed 's/^ *//' | grep -cxF "${app}")" "0"
  check "suggere ${app}" "$(field Suggests | tr ',' '\n' | sed 's/^ *//' | grep -cxF "${app}")" "1"
done

echo "== 1 quinquies. Paquet protege (0.7.0, apt direct actif) =="
check "Protected: yes" "$(field Protected)" "yes"
check "postinst: apt direct active une fois en passant a 0.7.0" \
  "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./postinst | grep -c "grep -qx 'APT_ENABLED=0'")" "1"
check "postinst: repli de GRUB (auxinux-bootcount) active" \
  "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./postinst | grep -c 'systemctl enable auxinux-bootcount.service')" "1"
check "repli de GRUB: script GRUB, service et hook dans le paquet" \
  "$(dpkg-deb -c "${DEB}" | grep -cE '\./(etc/grub.d/09_auxinux_bootcount|usr/lib/systemd/system/auxinux-bootcount.service|etc/kernel/postinst.d/zz-auxinux-bootcount|usr/lib/auxinux/auxinux-bootcount|etc/default/grub.d/51-auxinux-panic.cfg)$')" "5"
# Audit du 2026-12-18: les ISO livraient /, /etc et /usr au nom de l'UID 1000.
# Le paquet porte le correcteur et l'appelle a chaque configuration.
check "correcteur des proprietaires executable dans le paquet" \
  "$(dpkg-deb -c "${DEB}" | awk '$NF=="./usr/lib/auxinux/auxinux-fix-owners"{print $1, $2}')" "-rwxr-xr-x root/root"
check "postinst: proprietaires des dossiers du systeme corriges" \
  "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./postinst | grep -c '/usr/lib/auxinux/auxinux-fix-owners repair')" "1"
check "script GRUB executable dans le paquet" \
  "$(dpkg-deb -c "${DEB}" | awk '$NF=="./etc/grub.d/09_auxinux_bootcount"{print $1}')" "-rwxr-xr-x"

echo "== 1 quater. Cle du depot Brave pour Brave Origin (0.7.0) =="
# Empreinte de brave.com/linux (brave-browser-archive-keyring.gpg), deja
# verifiee par configure-apt-sources.sh jusqu'a la 0.5.0.
check "cle Brave livree, empreinte attendue" \
  "$(dpkg-deb --fsys-tarfile "${DEB}" | tar -xO ./usr/share/keyrings/auxinux-brave-archive-keyring.gpg | sha256sum | cut -d' ' -f1)" \
  "c85e85aa3d1783ffaa649ee8dbbc22af7f87192d304602d37e3018226b394788"
check "cle Brave: pas un conffile" "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./conffiles | grep -c keyrings)" "0"
check "aucun depot Brave livre" "$(dpkg-deb -c "${DEB}" | grep -c 'sources.list.d/brave')" "0"

echo "== 1 ter. Socle du bureau pour auxi check/repair (2026-10-26) =="
SOCLE="$(dpkg-deb --fsys-tarfile "${DEB}" | tar -xO ./usr/share/auxinuxos/socle-bureau.list)"
check "agent polkit de repli" "$(grep -cx polkit-kde-agent-1 <<<"${SOCLE}")" "1"
check "portail wlr" "$(grep -cx xdg-desktop-portal-wlr <<<"${SOCLE}")" "1"
check "applications KDE exclues" "$(grep -cxE 'dolphin|konsole|zenity' <<<"${SOCLE}")" "0"
check "noms seuls (ni commentaire de liste ni marqueur)" "$(grep -v '^#' <<<"${SOCLE}" | grep -c '[][ ]')" "0"

echo "== 1 bis. Ecran de demarrage (0.3.0) =="
check "quiet splash par grub.d" \
  "$(dpkg-deb --fsys-tarfile "${DEB}" | tar -xO ./etc/default/grub.d/50-auxinux-splash.cfg \
     | grep -c '^GRUB_CMDLINE_LINUX_DEFAULT="quiet splash ')" "1"
for f in auxinux.plymouth auxinux.script logo.png spinner.png entry.png bullet.png; do
  check "theme Plymouth: ${f}" \
    "$(dpkg-deb -c "${DEB}" | awk '{print $6}' | grep -cx "./usr/share/plymouth/themes/auxinux/${f}")" "1"
done
check "postinst choisit le theme auxinux" \
  "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./postinst | grep -c 'plymouth-set-default-theme auxinux')" "1"

echo "== 2. Reglages du systeme installe: dans le paquet, en conffiles =="
contents="$(dpkg-deb -c "${DEB}" | awk '{print $6}')"
for f in etc/xdg/mimeapps.list etc/xdg/kiorc etc/xdg/kscreenlockerrc etc/sddm.conf.d/10-auxinux.conf \
         etc/apt/apt.conf.d/80auxinux-snapshot etc/apt/apt.conf.d/20auxinux-periodic \
         etc/brave/policies/managed/auxinux-privacy.json etc/xdg/autostart/auxinux-color-sync.desktop; do
  check "contient /${f}" "$(grep -cx "./${f}" <<<"${contents}")" "1"
done
conffiles="$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./conffiles)"
check "chaque fichier de /etc est un conffile" \
  "$(grep -c '^\./etc/.*[^/]$' <<<"${contents}")" "$(wc -l <<<"${conffiles}" | tr -d ' ')"
check "os-release N'EST PAS un conffile (detourne)" "$(grep -c os-release <<<"${conffiles}")" "0"
check "hook initramfs executable" \
  "$(dpkg-deb -c "${DEB}" | awk '$6 == "./etc/initramfs-tools/hooks/auxinux-snapshot-overlay" {print $1}')" "-rwxr-xr-x"
check "synchro clair/sombre executable" \
  "$(dpkg-deb -c "${DEB}" | awk '$6 == "./usr/lib/auxinux/auxinux-color-sync" {print $1}')" "-rwxr-xr-x"
ctrl="$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -t | sort | tr '\n' ' ')"
check "scripts de maintenance" "${ctrl}" "./ ./conffiles ./control ./md5sums ./postinst ./postrm ./preinst ./triggers "
check "preinst detourne os-release de base-files" \
  "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./preinst | grep -c 'dpkg-divert --package auxinuxos-release --add --no-rename')" "1"

preinst="$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./preinst)"
check "preinst: plus de marqueur @CONFFILES@" "$(grep -c '@CONFFILES@' <<<"${preinst}")" "0"
check "preinst: met de cote les copies de l'image (ex. mimeapps.list)" \
  "$(grep -c '/etc/xdg/mimeapps.list' <<<"${preinst}")" "1"
check "preinst: syntaxe" "$(sh -n <<<"${preinst}" && echo ok)" "ok"

postinst="$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./postinst)"
check "postinst: coupe le hook apt de snapper (doublons)" \
  "$(grep -c 's/^DISABLE_APT_SNAPSHOT="no"/DISABLE_APT_SNAPSHOT="yes"/' <<<"${postinst}")" "1"
# Le postinst lui-meme, sur une copie de /etc/default/snapper.
mkdir -p "${WORK}/fakeroot/etc/default"
printf 'SNAPPER_CONFIGS="root"\nDISABLE_APT_SNAPSHOT="no"\n' > "${WORK}/fakeroot/etc/default/snapper"
mkdir -p "${WORK}/fakeroot/etc/auxinux"
sed "s|/etc/default/snapper|${WORK}/fakeroot/etc/default/snapper|g; s|/etc/auxinux/apt.conf|${WORK}/fakeroot/etc/auxinux/apt.conf|g; s|systemctl|true|" <<<"${postinst}" > "${WORK}/postinst"
printf 'APT_ENABLED=0\n' >"${WORK}/fakeroot/etc/auxinux/apt.conf"
sh "${WORK}/postinst" configure
check "postinst: DISABLE_APT_SNAPSHOT passe a yes" "$(grep -c '^DISABLE_APT_SNAPSHOT="yes"$' "${WORK}/fakeroot/etc/default/snapper")" "1"
check "postinst: le reste intact" "$(grep -c '^SNAPPER_CONFIGS="root"$' "${WORK}/fakeroot/etc/default/snapper")" "1"
check "postinst: 1re installation, apt.conf intact" "$(cat "${WORK}/fakeroot/etc/auxinux/apt.conf")" "APT_ENABLED=0"
sh "${WORK}/postinst" configure 0.7.0+20261215
check "postinst: depuis 0.7.0, apt=false respecte" "$(cat "${WORK}/fakeroot/etc/auxinux/apt.conf")" "APT_ENABLED=0"
sh "${WORK}/postinst" configure 0.6.0+20261112
check "postinst: depuis 0.6.0, apt direct active" "$(cat "${WORK}/fakeroot/etc/auxinux/apt.conf")" "APT_ENABLED=1"

echo "== 3. Kiorc quitte le paquet du centre =="
CDEB="${WORK}/out/auxinux-center_${VERSION}_amd64.deb"
check "plus de /etc/xdg/kiorc dans auxinux-center" "$(dpkg-deb -c "${CDEB}" | grep -c 'etc/xdg/kiorc')" "0"
check "icone carree du centre livree" \
  "$(dpkg-deb -c "${CDEB}" | grep -c ' ./usr/share/icons/hicolor/scalable/apps/auxinux-center.svg$')" "1"
check "le .desktop du centre utilise son icone" \
  "$(dpkg-deb --fsys-tarfile "${CDEB}" | tar -xO ./usr/share/applications/ca.auxinux.Center.desktop | grep -cx 'Icon=auxinux-center')" "1"

echo "== 3 quater. AuxiNux Virtua Desktop (0.6.0) =="
check "amd64: recommande Virtua Desktop et QEMU (pas exige: depot livre par ce paquet)" \
  "$(dpkg-deb -f "${DEB}" Recommends)" "auxinux-virtua-desktop, qemu-system-x86, qemu-utils, ovmf, swtpm, freerdp3-x11"
check "amd64: Virtua n'est PAS dans Depends (retiendrait la version)" \
  "$(dpkg-deb -f "${DEB}" Depends | grep -c virtua)" "0"
check "amd64: source du depot Virtua livree" \
  "$(dpkg-deb -c "${DEB}" | grep -c ' ./etc/apt/sources.list.d/virtua.sources$')" "1"
check "amd64: source Virtua = conffile" \
  "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./conffiles | grep -cx /etc/apt/sources.list.d/virtua.sources)" "1"
check "source Virtua: meme trousseau que le depot AuxiNux" \
  "$(dpkg-deb --fsys-tarfile "${DEB}" | tar -xO ./etc/apt/sources.list.d/virtua.sources | grep -cx 'Signed-By: /usr/share/keyrings/auxinuxos-archive-keyring.gpg')" "1"
check "control sans ligne vide" "$(dpkg-deb --ctrl-tarfile "${DEB}" | tar -xO ./control | grep -c '^$')" "0"

echo "== 3 ter. Agent des mises a jour (2026-11-12) =="
GDEB="${WORK}/out/auxinuxos-agent-update_${VERSION}_all.deb"
check "paquet de l'agent construit" "$([[ -f ${GDEB} ]] && echo oui)" "oui"
check "agent: architecture all" "$(dpkg-deb -f "${GDEB}" Architecture)" "all"
check "agent: version de la livraison" "$(dpkg-deb -f "${GDEB}" Version)" "${VERSION}"
check "agent: programme executable" \
  "$(dpkg-deb -c "${GDEB}" | grep -c '^-rwxr-xr-x .* ./usr/libexec/auxinux/auxinuxos-agent-update$')" "1"
check "agent: service utilisateur" \
  "$(dpkg-deb -c "${GDEB}" | grep -c ' ./usr/lib/systemd/user/auxinuxos-agent-update.service$')" "1"
check "agent: ACTIF par defaut (lien graphical-session.target.wants)" \
  "$(dpkg-deb -c "${GDEB}" | grep -c 'graphical-session.target.wants/auxinuxos-agent-update.service -> ../auxinuxos-agent-update.service')" "1"
check "agent: tire le helper du centre" \
  "$(dpkg-deb -f "${GDEB}" Depends | tr ',' '\n' | sed 's/^ *//' | grep -cxF "auxinux-center (>= ${VERSION})")" "1"

echo "== 3 bis. Edition par architecture (Edition ARM, 2026-10-25) =="
check "paquet d'edition amd64 (plus « all »)" "$(dpkg-deb -f "${DEB}" Architecture)" "amd64"
AUXINUX_ARCH=arm64 AUXINUX_STRIP=0 AUXINUX_CENTER_BIN="${WORK}/center" AUXINUX_RELEASE="0.7.0+20261009.2" \
  "${ROOT}/packages/build-debs.sh" --out "${WORK}/arm" >/dev/null 2>"${WORK}/err"
ADEB="${WORK}/arm/auxinuxos-release_0.7.0+20261009.2_arm64.deb"
check "paquet d'edition arm64 construit" "$([[ -f ${ADEB} ]] && echo oui)" "oui"
check "architecture arm64" "$(dpkg-deb -f "${ADEB}" Architecture)" "arm64"
check "arm64: aucune recommandation Virtua (amd64 seulement)" "$(dpkg-deb -f "${ADEB}" Recommends)" ""
check "arm64: pas de source Virtua" "$(dpkg-deb -c "${ADEB}" | grep -c virtua.sources)" "0"
check "arm64: control sans ligne vide" "$(dpkg-deb --ctrl-tarfile "${ADEB}" | tar -xO ./control | grep -c '^$')" "0"
# 0.7.0: AuxiText et AuxiPak exiges; AuxiOffice et AuxiCorrect suggeres;
# AuxiMail (absent en arm64) ni l'un ni l'autre.
check "arm64: tire AuxiText et AuxiPak" \
  "$(dpkg-deb -f "${ADEB}" Depends | tr ',' '\n' | grep -cE 'auxitext|auxipak')" "2"
check "arm64: suggere AuxiOffice et AuxiCorrect" \
  "$(dpkg-deb -f "${ADEB}" Suggests | tr ',' '\n' | grep -cE 'auxioffice|auxicorrect')" "2"
check "arm64: pas d'AuxiMail (absent en arm64)" \
  "$(dpkg-deb -f "${ADEB}" Depends Suggests | tr ',' '\n' | grep -c 'auxi-mail')" "0"
check "arm64: noyau, Shell et Plymouth tires" \
  "$(dpkg-deb -f "${ADEB}" Depends | tr ',' '\n' | grep -cE 'kernel-auxinuxos|auxinux-shell|plymouth')" "3"

echo "== 4. Editions refusees =="
for bad in "0.6.0+20261009" "0.7.0" "0.7.0+2026109" "0.7.0+20261009-2"; do
  build "${bad}" "${WORK}/bad"
  check "« ${bad} » refusee" "$?" "65"
done

echo
if [[ "${fail}" == "0" ]]; then echo "TOUS LES TESTS PASSENT"; else echo "DES TESTS ECHOUENT"; exit 1; fi
