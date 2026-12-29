#!/usr/bin/env bash
# Publie les paquets auxi et auxinux-center dans la suite APPS du depot
# AuxiNuxOS (https://dep.auxinux.ca/AUXINUXOS, suite APPS, composant main).
#
# POURQUOI LA SUITE APPS: elle est deja active sur toutes les installations
# (/etc/apt/sources.list.d/auxinux-apps.sources) et signee par la meme cle que
# le noyau. Une nouvelle version y est donc recue par la mise a jour du systeme
# (`auxi os upgrade`, boutons du centre de controle), sans rien configurer.
#
# La suite est geree par le script de publication d'AuxiNux Office, sur l'hote
# de depot: ~/auxinuxos-apps-pub/publish-repo.sh. Il est utilise TEL QUEL, comme
# il le documente (des .deb en arguments, --deploy): son pool local est
# cumulatif, donc auxinux-office (s'il est publie) reste indexe. On verifie, apres
# coup, que les trois paquets sont dans l'index.
#
# Comme publish-iso.sh: l'hote de build n'a pas de cle vers l'hote de depot, le
# transfert passe en flux par la machine qui lance ce script, et rien n'est
# publie sans --deploy.
#
# Usage:
#   publish-debs.sh --dir DOSSIER_DISTANT [--version V] [--arch ARCH] [--deploy]
#
#   --dir      dossier SUR l'hote de build qui contient auxi_<V>_all.deb et
#              auxinux-center_<V>_<ARCH>.deb (sortie de packages/build-debs.sh)
#   --version  version a publier (defaut: celle de packages/auxinux-center/Cargo.toml)
#   --arch     architecture du paquet auxinux-center et de l'index verifie
#              (binary-<ARCH>): amd64 (defaut) ou arm64 (Edition ARM)
#   --sans-edition  ne publie PAS auxinuxos-release (aucun n'est exige dans
#              le dossier): les outils d'abord, la nouvelle version d'AuxiNux
#              OS plus tard, avec son ISO validee (2026-11-12, 0.6.0: tant que
#              l'edition n'est pas en ligne, aucune machine ne monte de version)
#   --extra F  publie aussi le paquet F du dossier (ex. auxinux-shell_0.3.33_all.deb,
#              construit par tools/build-deb.sh du Shell); repetable. Meme regle:
#              plus recent que la version en ligne, sinon refus
#   --deploy   publie reellement; sans cette option, le script verifie et
#              affiche ce qu'il ferait
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# Hote de build: homedev depuis le 2026-12-16 (decision d'aporler: virtua-dev
# n'est plus utilise).
BUILD_HOST="${AUXINUX_BUILD_HOST:-homedev}"
REPO_HOST="${AUXINUX_REPO_HOST:-virtua-repo}"
PUB_DIR="${AUXINUX_APPS_PUB_DIR:-auxinuxos-apps-pub}"
BASE_URL="${AUXINUX_REPO_URL:-https://dep.auxinux.ca/AUXINUXOS}"

REMOTE_DIR=""
VERSION=""
ARCH="amd64"
DEPLOY=0
EDITION=1
EXTRA=()

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dir)     REMOTE_DIR="${2:?--dir demande un dossier}"; shift 2 ;;
    --version) VERSION="${2:?--version demande une version}"; shift 2 ;;
    --arch)    ARCH="${2:?--arch demande une architecture}"; shift 2 ;;
    --deploy)  DEPLOY=1; shift ;;
    --sans-edition) EDITION=0; shift ;;
    --extra)   EXTRA+=("${2:?--extra demande un fichier .deb}"); shift 2 ;;
    -h|--help) sed -n '2,38p' "$0"; exit 0 ;;
    *) echo "argument inconnu: $1" >&2; exit 64 ;;
  esac
done

[[ -n "${REMOTE_DIR}" ]] || { echo "--dir est obligatoire" >&2; exit 64; }
case "${ARCH}" in
  amd64|arm64) ;;
  *) echo "architecture non prise en charge: ${ARCH} (amd64 ou arm64)" >&2; exit 64 ;;
esac
PACKAGES_URL="${BASE_URL}/dists/APPS/main/binary-${ARCH}/Packages"
if [[ -z "${VERSION}" ]]; then
  VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${SCRIPT_DIR}/auxinux-center/Cargo.toml" | head -n1)"
fi
[[ "${VERSION}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "version invalide: ${VERSION}" >&2; exit 64; }

# Version publiee d'un paquet dans l'index (vide si absent).
published_version() {
  awk -v p="$1" '
    $1 == "Package:" { cur = $2 }
    $1 == "Version:" && cur == p { print $2 }
  ' <<<"$2" | sort -V | tail -n1
}

# Edition d'AuxiNux OS du dossier (auxinuxos-release_<R>_<arch>.deb; « all »
# jusqu'au 2026-10-25, encore accepte; depuis le
# 2026-10-09): une par ISO, elle doit TOUJOURS etre plus recente que celle en
# ligne -- c'est elle qui annonce la nouvelle version aux machines installees.
declare -A WANT=([auxi]="${VERSION}" [auxinux-center]="${VERSION}" [auxinuxos-agent-update]="${VERSION}")
declare -A FILE=([auxi]="auxi_${VERSION}_all.deb" [auxinux-center]="auxinux-center_${VERSION}_${ARCH}.deb" [auxinuxos-agent-update]="auxinuxos-agent-update_${VERSION}_all.deb")
CANDIDATES=(auxi auxinux-center auxinuxos-agent-update)
RELEASE="(non publiee)"

# Un nom de fichier lu sur l'hote de construction (ls) finit dans des
# commandes executees sur l'hote du DEPOT, celui qui tient la cle de
# signature. Jamais sans controle: « auxinuxos-release_0.7.0+x$(cmd)_amd64.deb »
# y executait cmd (audit du 2026-12-18).
valid_deb_file() {
  [[ "$1" =~ ^[a-z0-9][a-z0-9.+-]*_[0-9][0-9A-Za-z.+~-]*_(amd64|arm64|all)\.deb$ ]]
}
if [[ "${EDITION}" -eq 1 ]]; then
  RELEASE_DEB="$(ssh "${BUILD_HOST}" "cd '${REMOTE_DIR}' && ls auxinuxos-release_*_${ARCH}.deb auxinuxos-release_*_all.deb 2>/dev/null; true" | sort -V | tail -n1)"
  [[ -n "${RELEASE_DEB}" ]] || { echo "ERREUR: aucun auxinuxos-release_*_${ARCH}.deb dans ${BUILD_HOST}:${REMOTE_DIR}" >&2; exit 66; }
  valid_deb_file "${RELEASE_DEB}" || { echo "ERREUR: nom de paquet inattendu sur ${BUILD_HOST}: ${RELEASE_DEB}" >&2; exit 65; }
  RELEASE="${RELEASE_DEB#auxinuxos-release_}"; RELEASE="${RELEASE%_*.deb}"
  WANT[auxinuxos-release]="${RELEASE}"; FILE[auxinuxos-release]="${RELEASE_DEB}"
  CANDIDATES+=(auxinuxos-release)
fi
# Paquets en plus (--extra): nom et version lus DANS le fichier.
for deb in "${EXTRA[@]}"; do
  [[ "${deb}" == */* ]] && { echo "--extra attend un nom de fichier du dossier, pas un chemin: ${deb}" >&2; exit 64; }
  valid_deb_file "${deb}" || { echo "--extra: nom de paquet invalide: ${deb}" >&2; exit 64; }
  read -r name ver <<<"$(ssh "${BUILD_HOST}" "cd '${REMOTE_DIR}' && printf '%s %s' \"\$(dpkg-deb -f '${deb}' Package)\" \"\$(dpkg-deb -f '${deb}' Version)\"")"
  [[ -n "${ver:-}" ]] || { echo "ERREUR: ${deb} illisible sur ${BUILD_HOST}:${REMOTE_DIR}" >&2; exit 66; }
  [[ "${name}" =~ ^[a-z0-9][a-z0-9.+-]*$ ]] || { echo "ERREUR: ${deb} annonce un nom de paquet invalide" >&2; exit 65; }
  WANT["${name}"]="${ver}"; FILE["${name}"]="${deb}"
  CANDIDATES+=("${name}")
done

echo "==> Index publie: ${PACKAGES_URL}"
INDEX="$(curl -fsS "${PACKAGES_URL}")" || { echo "index APPS illisible" >&2; exit 69; }
PKGS=()
for pkg in "${CANDIDATES[@]}"; do
  current="$(published_version "${pkg}" "${INDEX}")"
  echo "    ${pkg}: publie ${current:-(aucun)}, a publier ${WANT[${pkg}]}"
  if [[ -z "${current}" ]] || dpkg --compare-versions "${WANT[${pkg}]}" gt "${current}"; then
    PKGS+=("${pkg}")
  elif [[ "${pkg}" != auxinuxos-release && "${current}" == "${WANT[${pkg}]}" ]]; then
    # Une nouvelle edition ne change pas forcement le centre ni auxi.
    echo "      (deja en ligne: inchange)"
  else
    echo "ERREUR: ${pkg} ${WANT[${pkg}]} n'est pas plus recent que ${current} (deja publie)." >&2
    [[ "${pkg}" == auxinuxos-release ]] \
      && echo "  Construisez avec une nouvelle edition (AUXINUX_RELEASE=...+AAAAMMJJ.N)." >&2 \
      || echo "  Augmentez la version dans packages/auxinux-center/Cargo.toml (et la metainfo)." >&2
    exit 73
  fi
done
# auxinux-office est retire du depot pendant sa refonte (2026-10-22): son
# absence n'est une erreur que s'il ETAIT indexe avant cette publication.
OFFICE_AVANT="$(published_version auxinux-office "${INDEX}")"
[[ -n "${OFFICE_AVANT}" ]] \
  || echo "    auxinux-office: absent de l'index (retire pendant sa refonte)"

echo "==> Paquets sur ${BUILD_HOST}:${REMOTE_DIR}"
declare -A SHA
for pkg in "${PKGS[@]}"; do
  deb="${FILE[${pkg}]}"
  read -r name ver sha <<<"$(ssh "${BUILD_HOST}" \
    "cd '${REMOTE_DIR}' && printf '%s %s %s' \"\$(dpkg-deb -f '${deb}' Package)\" \"\$(dpkg-deb -f '${deb}' Version)\" \"\$(sha256sum '${deb}' | cut -d' ' -f1)\"")"
  [[ -n "${sha:-}" ]] || { echo "ERREUR: ${deb} introuvable sur ${BUILD_HOST}" >&2; exit 66; }
  [[ "${name}" == "${pkg}" && "${ver}" == "${WANT[${pkg}]}" ]] \
    || { echo "ERREUR: ${deb} annonce ${name} ${ver}" >&2; exit 65; }
  SHA["${pkg}"]="${sha}"
  echo "    ${deb}: sha256 ${sha}"
done

if [[ "${#PKGS[@]}" -eq 0 ]]; then
  # Tout est deja en ligne: ne pas relancer publish-repo.sh --deploy a vide.
  echo
  echo "Rien a publier: toutes les versions sont deja en ligne."
  exit 0
fi

if [[ "${DEPLOY}" -ne 1 ]]; then
  echo
  echo "Verifications passees. Relancez avec --deploy pour publier."
  exit 0
fi

echo "==> Transfert en flux (${BUILD_HOST} -> ici -> ${REPO_HOST}:~/${PUB_DIR}/incoming)"
ssh "${REPO_HOST}" "mkdir -p '${PUB_DIR}/incoming'"
ARGS=()
for pkg in "${PKGS[@]}"; do
  deb="${FILE[${pkg}]}"
  ssh "${BUILD_HOST}" "cat '${REMOTE_DIR}/${deb}'" \
    | ssh "${REPO_HOST}" "cat > '${PUB_DIR}/incoming/${deb}'"
  got="$(ssh "${REPO_HOST}" "sha256sum '${PUB_DIR}/incoming/${deb}' | cut -d' ' -f1")"
  if [[ "${got}" != "${SHA[${pkg}]}" ]]; then
    echo "ERREUR: empreinte differente apres transfert de ${deb}." >&2
    ssh "${REPO_HOST}" "rm -f '${PUB_DIR}/incoming/${deb}'"
    exit 65
  fi
  ARGS+=("incoming/${deb}")
done

echo "==> Index, signature et deploiement (publish-repo.sh, suite APPS)"
# Chaque argument est protege (%q): la ligne est relue par le shell distant.
ssh "${REPO_HOST}" "cd '${PUB_DIR}' && ./publish-repo.sh $(printf '%q ' "${ARGS[@]}")--deploy"

echo "==> Verification de l'index servi"
INDEX="$(curl -fsS "${PACKAGES_URL}")"
fail=0
for pkg in "${CANDIDATES[@]}"; do
  got="$(published_version "${pkg}" "${INDEX}")"
  echo "    ${pkg}: ${got:-(absent)}"
  [[ "${got}" == "${WANT[${pkg}]}" ]] || fail=1
done
# auxi est commun aux deux architectures, et le Center exige auxi de la MEME
# version: publier l'un sans l'autre bloque les mises a jour de l'autre
# architecture (Edition ARM bloquee de la 0.2.12 a la 0.2.21, vu le 2026-12-29).
for other in amd64 arm64; do
  [[ "${other}" != "${ARCH}" ]] || continue
  other_index="$(curl -fsS "${BASE_URL}/dists/APPS/main/binary-${other}/Packages" || true)"
  other_center="$(published_version auxinux-center "${other_index}")"
  if [[ -n "${other_center}" && "${other_center}" != "$(published_version auxi "${other_index}")" ]]; then
    echo "ATTENTION: ${other} est BLOQUE: auxinux-center ${other_center} y exige auxi ${other_center}." >&2
    echo "  Publiez aussi auxinux-center ${VERSION} pour ${other} (--arch ${other})." >&2
  fi
done
office="$(published_version auxinux-office "${INDEX}")"
echo "    auxinux-office: ${office:-(absent)}"
if [[ -n "${OFFICE_AVANT}" && -z "${office}" ]]; then
  echo "ERREUR: auxinux-office a disparu de l'index APPS" >&2; fail=1
fi

for pkg in "${PKGS[@]}"; do
  file="$(awk -v p="${pkg}" -v v="${WANT[${pkg}]}" '
    $1 == "Package:" { cur = $2; ver = "" }
    $1 == "Version:" { ver = $2 }
    $1 == "Filename:" && cur == p && ver == v { print $2 }
  ' <<<"${INDEX}" | head -n1)"
  [[ -n "${file}" ]] || { echo "ERREUR: ${pkg} ${WANT[${pkg}]} sans Filename dans l'index" >&2; fail=1; continue; }
  served="$(curl -fsS "${BASE_URL}/${file}" | sha256sum | cut -d' ' -f1)"
  echo "    ${BASE_URL}/${file}: sha256 ${served}"
  [[ "${served}" == "${SHA[${pkg}]}" ]] || { echo "ERREUR: ${file} servi differe de la source" >&2; fail=1; }
done

[[ "${fail}" -eq 0 ]] || exit 70
echo
echo "Publie dans la suite APPS: ${PKGS[*]} (edition ${RELEASE})."
echo "Les machines le recoivent par « auxi os upgrade » / le centre de controle."
