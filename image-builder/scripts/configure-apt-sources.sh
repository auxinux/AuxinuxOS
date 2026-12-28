#!/usr/bin/env bash
set -euo pipefail

ROOTFS="${1:?usage: configure-apt-sources.sh ROOTFS}"

# Architecture native de l'image (exportee par build-image.sh). Les depots
# AuxiNux sont declares pour elle seule; i386 n'existe qu'en amd64.
ARCH="${AUXINUX_ARCH:-$(dpkg --print-architecture 2>/dev/null || echo amd64)}"
# Racine du projet: le fichier de source Virtua est celui du paquet
# auxinuxos-release (packages/release/root), une seule copie.
PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

# ----------------------------------------------------------------------------
# Empreintes SHA-256 attendues des artefacts telecharges.
#
# A renseigner depuis une source de CONFIANCE hors-bande (release signee,
# annonce officielle), jamais en copiant simplement la valeur servie en ligne.
# Tant qu'une valeur reste "TODO", le telechargement correspondant ECHOUE
# (fail-closed), sauf bypass explicite via AUXINUX_ALLOW_UNVERIFIED=1.
#
# Justification: configure-apt-sources.sh execute en root, dans le chroot, des
# scripts distants qui posent les depots et les cles de tout l'OS (y compris le
# kernel). Sans verification, une compromission de l'hote/CDN injecte du code
# root dans chaque image.
# ----------------------------------------------------------------------------
# Mis a jour le 2026-09-13: le script distant passe de « Architectures: amd64 »
# a « Architectures: amd64 i386 ». La valeur n'est PAS recopiee aveuglement de
# ce qui est servi: le changement a ete fait sur le serveur, et `diff` confirme
# qu'une SEULE ligne differe de la version precedente (77c77).
# Mis a jour le 2026-10-25 (Edition ARM): la ligne devient « Architectures:
# ${ARCHITECTURES} », qui vaut TOUJOURS « amd64 i386 » sur un PC et « arm64 »
# sur une machine ARM64 (dpkg --print-architecture). Copie d'avant conservee
# sur le serveur: scripts/.install-auxinux-sources-DEB.sh.avant-arm64-20261025.
DEB_SOURCES_SHA256="86389b0a10a9a46040b8f024dae14c6ab3644034f3eb5ab1fe3f0aa609972a07"
AUXINUXOS_KEYRING_SHA256="963f569b4a74f9c76e0c56dd9fa288222b344ff6b102d26fc5eabf6e3ca3f410"

ALLOW_UNVERIFIED="${AUXINUX_ALLOW_UNVERIFIED:-0}"

# fetch_verified URL DEST EXPECTED_SHA256
fetch_verified() {
  local url="$1" dest="$2" expected="$3"
  sudo curl -fsSL "${url}" -o "${dest}"
  local actual
  actual="$(sha256sum "${dest}" | awk '{print $1}')"

  if [[ "${expected}" == "TODO" ]]; then
    if [[ "${ALLOW_UNVERIFIED}" == "1" ]]; then
      echo "AVERTISSEMENT: ${url}" >&2
      echo "  telecharge SANS verification (AUXINUX_ALLOW_UNVERIFIED=1)." >&2
      echo "  sha256 observe: ${actual}" >&2
      return 0
    fi
    echo "ERREUR: empreinte attendue non renseignee pour ${url}." >&2
    echo "  sha256 observe: ${actual}" >&2
    echo "  -> Renseignez la constante correspondante dans ce script depuis une" >&2
    echo "     source de confiance, ou relancez avec AUXINUX_ALLOW_UNVERIFIED=1" >&2
    echo "     pour ignorer la verification (NON recommande)." >&2
    exit 65
  fi

  if [[ "${actual}" != "${expected}" ]]; then
    echo "ERREUR: empreinte invalide pour ${url}" >&2
    echo "  attendu: ${expected}" >&2
    echo "  obtenu : ${actual}" >&2
    exit 65
  fi
}

sudo install -d -m 0755 "${ROOTFS}/usr/local/lib/auxinux" "${ROOTFS}/usr/share/keyrings"

# ----------------------------------------------------------------------------
# Neutralise le /etc/apt/sources.list laisse par mmdebstrap.
#
# PANNE OBSERVEE LE 2026-09-12, a la premiere construction depuis le miroir
# AuxiNux: mmdebstrap ecrit un sources.list a l'ancienne
# (« deb https://dep.auxinux.ca/DEBIAN trixie main contrib ... ») qui ne porte
# AUCUNE restriction d'architecture. install-auxinux-sources-DEB.sh ne le
# desactive pas: il ne desactive que les sources contenant « debian.org », et
# dep.auxinux.ca n'y ressemble pas.
#
# Deux consequences:
#   1. chaque cible est declaree deux fois (« configured multiple times »);
#   2. surtout, des que i386 est ajoute comme architecture etrangere, apt
#      reclame dists/trixie/main/binary-i386/Packages au miroir -- qui repond
#      404, faute de miroiter i386 -- et `apt-get update` sort en erreur. La
#      construction s'arretait la, apres 45 minutes de bootstrap.
#
# Le fichier deb822 pose par le script officiel decrit exactement le meme
# miroir avec « Architectures: amd64 »: celui-ci est donc redondant. On le vide
# au lieu de le supprimer, pour qu'un lecteur comprenne ce qui s'est passe.
#
# CE BLOC DOIT RESTER AVANT install-auxinux-sources-DEB.sh: ce script fait son
# PROPRE `apt-get update` a la fin. Place apres lui, la neutralisation arrivait
# trop tard et la construction mourait dans le script distant -- constate sur
# la reprise du 2026-09-12.
if [[ -f "${ROOTFS}/etc/apt/sources.list" ]] &&
   grep -q 'dep\.auxinux\.ca' "${ROOTFS}/etc/apt/sources.list"; then
  sudo tee "${ROOTFS}/etc/apt/sources.list" >/dev/null <<'EOF'
# Volontairement vide.
#
# Les sources d'AuxiNuxOS sont dans /etc/apt/sources.list.d/ au format deb822.
# Le sources.list produit par mmdebstrap au bootstrap a ete neutralise ici
# (image-builder/scripts/configure-apt-sources.sh): il decrivait le meme miroir
# que auxinux-debian.sources, mais SANS restriction d'architecture, ce qui
# faisait echouer `apt-get update` des l'ajout de l'architecture i386 (le
# miroir ne porte pas binary-i386).
EOF
fi


fetch_verified \
  https://dep.auxinux.ca/scripts/install-auxinux-sources-DEB.sh \
  "${ROOTFS}/usr/local/lib/auxinux/install-auxinux-sources-DEB.sh" \
  "${DEB_SOURCES_SHA256}"
sudo chmod 0755 \
  "${ROOTFS}/usr/local/lib/auxinux/install-auxinux-sources-DEB.sh"

sudo chroot "${ROOTFS}" /usr/local/lib/auxinux/install-auxinux-sources-DEB.sh

# PC: i386 n'est plus declaree dans l'image depuis la 0.7.1 (Wine s'installe a
# la demande). Le script distant ecrit « Architectures: amd64 i386 », et apt
# telecharge alors l'index i386 (10 Mo) a CHAQUE mise a jour meme si dpkg ne
# connait pas i386 (mesure le 2026-12-28). Sans la ligne, apt suit les
# architectures de dpkg: `auxinux-assistant-apply --windows` ajoute i386 et
# l'index arrive avec elle.
if [[ "${ARCH}" == "amd64" ]]; then
  sudo sed -i '/^Architectures:/d' "${ROOTFS}/etc/apt/sources.list.d/auxinux-debian.sources"
fi

# Edition ARM: correction LOCALE du fichier ecrit par le script distant.
#
# Ce script est epingle par son sha256 et ecrit « Architectures: amd64 i386 »
# dans auxinux-debian.sources. On ne le modifie pas (il sert aussi les
# machines amd64, et toute modification changerait l'empreinte a verifier):
# en arm64 seulement, on remplace la ligne apres coup par l'architecture
# native. Sans cela, apt ne chercherait que binary-amd64 et binary-i386 et
# l'image arm64 ne trouverait aucun paquet Debian. En amd64, rien ne change.
# A RETIRER le jour ou le script distant ecrira l'architecture de la machine.
if [[ "${ARCH}" != "amd64" ]]; then
  DEB_SOURCES_FILE="${ROOTFS}/etc/apt/sources.list.d/auxinux-debian.sources"
  if [[ ! -f "${DEB_SOURCES_FILE}" ]]; then
    echo "ERREUR: ${DEB_SOURCES_FILE} absent apres install-auxinux-sources-DEB.sh" >&2
    exit 70
  fi
  sudo sed -i -E "s/^Architectures:.*/Architectures: ${ARCH}/" "${DEB_SOURCES_FILE}"
  if ! grep -qx "Architectures: ${ARCH}" "${DEB_SOURCES_FILE}"; then
    echo "ERREUR: ligne Architectures non corrigee dans ${DEB_SOURCES_FILE}" >&2
    exit 70
  fi
fi

# AuxiNuxOS kernel repository. Keep this local and pinned so the build cannot
# silently fall back to the retired /VIRTUA repository configuration.
fetch_verified \
  https://dep.auxinux.ca/AUXINUXOS/auxinuxos-archive-keyring.gpg \
  "${ROOTFS}/usr/share/keyrings/auxinuxos-archive-keyring.gpg" \
  "${AUXINUXOS_KEYRING_SHA256}"
sudo tee "${ROOTFS}/etc/apt/sources.list.d/auxinuxos-kernel.list" >/dev/null <<'EOF'
deb [signed-by=/usr/share/keyrings/auxinuxos-archive-keyring.gpg arch=amd64,arm64] https://dep.auxinux.ca/AUXINUXOS kernel main
EOF

# Applications AuxiNux (AuxiOffice, AuxiText -- l'editeur de texte de
# l'image --, AuxiPak, auxi, le centre, AuxiNux Shell). Meme depot racine que
# le noyau, meme cle de signature (AuxiNux Repository <repo@auxinux.ca>, 0E27
# 7CCF 3E14 E496 3499 3BC9 A042 4AF5 37AB 9980): aucune cle de plus a
# verifier. Actif: ces paquets sont installes dans l'image. La suite s'ecrit APPS, en MAJUSCULES: APT respecte la casse.
# Forme fixee par ceux qui publient le depot (2026-10-04).
sudo rm -f "${ROOTFS}/etc/apt/sources.list.d/auxinux-apps.sources.disabled"
sudo tee "${ROOTFS}/etc/apt/sources.list.d/auxinux-apps.sources" >/dev/null <<EOF
# Applications AuxiNux: AuxiOffice (AuxiWriter, AuxiSheet, AuxiPresent,
# AuxiDraw, AuxiPDF), AuxiText, AuxiPak, AuxiNux Shell, auxi et le centre.
Types: deb
URIs: https://dep.auxinux.ca/AUXINUXOS
Suites: APPS
Components: main
Architectures: ${ARCH}
Signed-By: /usr/share/keyrings/auxinuxos-archive-keyring.gpg
EOF

# AuxiNux Virtua Desktop (0.6.0, 2026-11-12): depot Virtua, suite virtua.
# MEME cle que le depot AuxiNux (verifiee plus haut par son empreinte): la
# source en ligne (dep.auxinux.ca/VIRTUA/virtua.sources) l'embarque en clair,
# on pointe le meme trousseau. Le NOM du fichier est celui de la consigne
# Virtua (« curl ... -o /etc/apt/sources.list.d/virtua.sources »): qui la
# suit remplace ce fichier au lieu d'en creer un second, ce qui donnerait
# deux Signed-By differents pour la meme source -- et un apt update en erreur.
# Le meme fichier est livre par auxinuxos-release (machines deja installees).
# amd64 seulement: le depot ne publie que cette architecture.
if [[ "${ARCH}" == "amd64" ]]; then
  sudo install -m 0644 "${PROJECT_DIR}/packages/release/root/etc/apt/sources.list.d/virtua.sources" \
    "${ROOTFS}/etc/apt/sources.list.d/virtua.sources"
else
  sudo rm -f "${ROOTFS}/etc/apt/sources.list.d/virtua.sources"
fi

# Noyaux en essai (suite kernel-dev). Livre DESACTIVE: c'est un choix de ceux
# qui veulent tester un noyau avant sa sortie, pas le cas general.
#
# ACTIVER LA SOURCE N'INSTALLE RIEN (corrige le 2026-10-07; ce commentaire
# affirmait le contraire). Le noyau d'essai est un paquet DISTINCT
# (kernel-auxinuxos-dev -> linux-image-<v>-dev-auxinuxos-amd64), qu'aucun paquet
# installe ne demande. On l'installe explicitement: `auxi kernel install
# VERSION`, ou la vue Noyau de la page Applications du centre de controle.
# Ensuite, la mise a jour du systeme suit les nouveaux noyaux d'essai.
# `auxi kernel dev on|off` renomme ce fichier.
sudo rm -f "${ROOTFS}/etc/apt/sources.list.d/auxinuxos-kernel-dev.sources"
sudo tee "${ROOTFS}/etc/apt/sources.list.d/auxinuxos-kernel-dev.sources.disabled" >/dev/null <<EOF
# Noyaux d'AuxiNuxOS en cours d'essai. Pour l'activer: sudo auxi kernel dev on,
# ou centre de controle, Applications > Noyau. Puis: auxi kernel list, et
# sudo auxi kernel install VERSION. En cas de probleme, choisir l'ancien noyau
# dans le menu GRUB « Options avancees », ou sudo auxi kernel activate VERSION.
Types: deb
URIs: https://dep.auxinux.ca/AUXINUXOS
Suites: kernel-dev
Components: main
Architectures: ${ARCH}
Signed-By: /usr/share/keyrings/auxinuxos-archive-keyring.gpg
EOF

# ----------------------------------------------------------------------------
# Architecture i386 (couche jeu): elle vient desormais du miroir AuxiNux.
#
# Le 2026-09-13, i386 a ete ajoute au miroir (drop-in systemd
# /etc/systemd/system/auxinux-depot-sync.service.d/10-arches.conf sur le
# serveur de depot: ARCHES=amd64,i386) et le script officiel de sources autorise
# maintenant « Architectures: amd64 i386 ». Verifie: l'index i386 servi par
# dep.auxinux.ca correspond au sha256 annonce par le fichier Release SIGNE PAR
# DEBIAN, et contient 67 026 paquets.
#
# Le depot deb.debian.org epingle a i386 qui se trouvait ici a donc ete retire.
# Il avait deux defauts que le miroir supprime: une divergence de version
# possible entre l'amd64 du miroir et l'i386 de Debian (apt refuse alors
# l'installation multiarch), et sa desactivation silencieuse par
# install-auxinux-sources-DEB.sh, qui desactive toute source contenant
# « debian.org ».
#
# Un reliquat peut trainer sur un rootfs reutilise: on le retire. amd64
# seulement: l'Edition ARM n'a jamais eu d'i386.
if [[ "${ARCH}" == "amd64" ]]; then
  sudo rm -f "${ROOTFS}/etc/apt/sources.list.d/debian-i386.sources" \
    "${ROOTFS}/etc/apt/sources.list.d/debian-i386.sources.disabled"
fi

# Aucun depot Brave dans l'image. Depuis la 0.7.0, Brave Origin (coche
# d'avance dans l'assistant, absent de Flathub) vient du depot officiel de
# Brave: auxinux-assistant-apply l'ecrit QUAND il est choisi, avec la cle que
# livre auxinuxos-release (/usr/share/keyrings/auxinux-brave-archive-keyring.gpg,
# empreinte verifiee par tests/test-release-package.sh). Livres jusqu'a la
# 0.5.0 (desactive) avec la cle de brave-keyring: un rootfs reutilise peut
# encore les porter, on les retire.
sudo rm -f "${ROOTFS}/etc/apt/sources.list.d/brave-browser-release.sources" \
  "${ROOTFS}/etc/apt/sources.list.d/brave-browser-release.sources.disabled" \
  "${ROOTFS}/usr/share/keyrings/brave-browser-archive-keyring.gpg"

# Le vrai apt-get: sur un rootfs reutilise, /usr/bin/apt-get est le wrapper
# d'auxi, qui renvoie `update` vers auxi.
APT_GET_BIN="apt-get"
if sudo test -x "${ROOTFS}/usr/lib/auxinux/apt-real/apt-get"; then
  APT_GET_BIN="/usr/lib/auxinux/apt-real/apt-get"
fi
sudo chroot "${ROOTFS}" "${APT_GET_BIN}" update
