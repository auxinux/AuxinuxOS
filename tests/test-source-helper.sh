#!/usr/bin/env bash
#
# auxinux-source-helper: l'assistant privilegie des depots APT du centre de
# controle. C'est lui qui s'execute en root: ses refus sont les seuls qui
# comptent.
#
# Audit du 2026-12-18:
#   - le corps d'un depot personnalise tenait sur UNE ligne dans le centre, et
#     l'exemple affiche (« Types: deb / URIs: ... / Suites: ... ») etait
#     accepte: apt ne lisait plus AUCUNE source;
#   - activer, desactiver et retirer passaient par `pkexec mv` / `pkexec rm`,
#     sans controle cote root; retirer un depot laissait sa cle de confiance.
#
# Le helper tourne ici hors root, sur des dossiers jetables, avec un faux
# apt-get (AUXINUX_SOURCES_DIR, AUXINUX_KEYRING_DIR, AUXINUX_APT_GET: ignores
# en root).
#
# Usage: bash tests/test-source-helper.sh
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HELPER="${ROOT}/packages/auxinux-center/helper/auxinux-source-helper"

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT
export AUXINUX_SOURCES_DIR="${WORK}/sources.list.d"
export AUXINUX_KEYRING_DIR="${WORK}/keyrings"
export AUXINUX_APT_GET="${WORK}/apt-get"
CALLS="${WORK}/calls"
mkdir -p "${AUXINUX_SOURCES_DIR}" "${AUXINUX_KEYRING_DIR}"

# Faux apt-get: `indextargets` echoue des qu'un fichier .sources contient le
# mot CASSE (une source qu'apt ne sait pas lire); `update` est consigne.
cat >"${AUXINUX_APT_GET}" <<STUB
#!/usr/bin/env bash
case " \$* " in
  *" indextargets "*) ! grep -qs CASSE "${AUXINUX_SOURCES_DIR}"/*.sources ;;
  *) echo "apt-get \$*" >>"${CALLS}" ;;
esac
STUB
chmod +x "${AUXINUX_APT_GET}"

fail=0
check() {
  if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  ECHEC $1: attendu [$3] obtenu [$2]"; fail=1; fi
}
helper() { : >"${CALLS}"; out="$(bash "${HELPER}" "$@" 2>&1)"; rc=$?; }
BON=$'Types: deb\nURIs: https://repo.example.net/debian\nSuites: trixie\nComponents: main'

echo "== 1. Depot personnalise valide =="
helper custom mon-depot "" "${BON}"
check "accepte" "${rc}" "0"
check "fichier ecrit" "$(cat "${AUXINUX_SOURCES_DIR}/mon-depot.sources")" "${BON}"
check "listes rafraichies" "$(grep -c 'apt-get update' "${CALLS}")" "1"
check "aucun fichier temporaire laisse" "$(ls -A "${AUXINUX_SOURCES_DIR}" | grep -c '^\.')" "0"

echo "== 2. Corps refuses AVANT toute ecriture =="
refuse() { # LIBELLE CORPS
  helper custom refuse "" "$2"
  check "$1: refuse" "${rc}" "65"
  check "$1: rien d'ecrit" "$([[ -e "${AUXINUX_SOURCES_DIR}/refuse.sources" ]] && echo oui || echo non)" "non"
}
refuse "l'exemple du centre, sur une ligne" "Types: deb / URIs: https://repo.example.net / Suites: trixie / Components: main"
refuse "sans URIs" $'Types: deb\nSuites: trixie\nComponents: main'
refuse "sans Suites" $'Types: deb\nURIs: https://repo.example.net\nComponents: main'
refuse "sans Components (suite ordinaire)" $'Types: deb\nURIs: https://repo.example.net\nSuites: trixie'
refuse "type inconnu" $'Types: rpm\nURIs: https://repo.example.net\nSuites: trixie\nComponents: main'
refuse "URI file://" $'Types: deb\nURIs: file:///srv/depot\nSuites: trixie\nComponents: main'
refuse "champ en double" $'Types: deb\nURIs: https://a.example.net\nURIs: https://b.example.net\nSuites: trixie\nComponents: main'
refuse "champ inconnu" $'Types: deb\nURIs: https://repo.example.net\nSuites: trixie\nComponents: main\nTrusted: yes'
refuse "Signed-By relatif" $'Types: deb\nURIs: https://repo.example.net\nSuites: trixie\nComponents: main\nSigned-By: cle.asc'
helper custom a-plat "" $'Types: deb\nURIs: https://repo.example.net/x\nSuites: ./'
check "depot a plat (suite en /) sans Components: accepte" "${rc}" "0"
rm -f "${AUXINUX_SOURCES_DIR}/a-plat.sources"

echo "== 3. Noms reserves au systeme =="
for nom in auxinux-debian virtua debian docker Brave-Browser-Release; do
  helper custom "${nom}" "" "${BON}"
  check "${nom}: refuse" "${rc}" "65"
done
helper custom "../evil" "" "${BON}"
check "traversee de chemin refusee" "${rc}" "65"

echo "== 4. apt ne lit plus ses sources: le depot est retire, l'ancien remis =="
# Le corps passe la validation mais apt le refuse (CASSE dans une suite).
helper custom mon-depot "" $'Types: deb\nURIs: https://repo.example.net/debian\nSuites: CASSE\nComponents: main'
check "refuse" "${rc}" "65"
check "le dit" "$(grep -c "apt refuse ce depot" <<<"${out}")" "1"
check "l'ancienne version est remise" "$(cat "${AUXINUX_SOURCES_DIR}/mon-depot.sources")" "${BON}"
helper custom neuf "" $'Types: deb\nURIs: https://repo.example.net/debian\nSuites: CASSE\nComponents: main'
check "nouveau depot refuse par apt: retire" "$([[ -e "${AUXINUX_SOURCES_DIR}/neuf.sources" ]] && echo oui || echo non)" "non"
check "aucune sauvegarde laissee" "$(ls -A "${AUXINUX_SOURCES_DIR}" | grep -c '^\.')" "0"

echo "== 5. Desactiver, activer =="
helper disable mon-depot.sources
check "disable: sort en 0" "${rc}" "0"
check "fichier renomme" "$(ls "${AUXINUX_SOURCES_DIR}")" "mon-depot.sources.disabled"
check "listes rafraichies" "$(grep -c 'apt-get update' "${CALLS}")" "1"
helper disable mon-depot.sources
check "deja desactive: sort en 0" "${rc}" "0"
helper enable mon-depot.sources.disabled
check "enable (nom .disabled accepte)" "$(ls "${AUXINUX_SOURCES_DIR}")" "mon-depot.sources"
printf 'Types: deb\nURIs: https://x.example.net\nSuites: trixie\nComponents: main\nEnabled: no\n' \
  >"${AUXINUX_SOURCES_DIR}/coupe.sources"
helper enable coupe.sources
check "« Enabled: no » devient yes" "$(grep -c '^Enabled: yes$' "${AUXINUX_SOURCES_DIR}/coupe.sources")" "1"
helper enable absent.sources
check "depot absent: refuse" "${rc}" "65"
for mauvais in "../../etc/passwd" "/etc/shadow" "x.sources/../y" ".cache.sources" "notes.txt" "-rf.list"; do
  helper disable "${mauvais}"
  check "nom « ${mauvais} » refuse" "${rc}" "65"
done

echo "== 6. Retirer =="
: >"${AUXINUX_KEYRING_DIR}/mon-depot.asc"; : >"${AUXINUX_KEYRING_DIR}/mon-depot.asc.sha256"
: >"${AUXINUX_KEYRING_DIR}/autre.asc"
helper remove mon-depot.sources
check "remove: sort en 0" "${rc}" "0"
check "fichier retire" "$([[ -e "${AUXINUX_SOURCES_DIR}/mon-depot.sources" ]] && echo oui || echo non)" "non"
check "cle et condensat retires avec lui" "$(ls "${AUXINUX_KEYRING_DIR}")" "autre.asc"
printf 'x\n' >"${AUXINUX_SOURCES_DIR}/auxinux-debian.sources"
: >"${AUXINUX_KEYRING_DIR}/auxinux-debian.asc"
helper remove auxinux-debian.sources
check "source du systeme: refuse" "${rc}" "65"
check "elle est toujours la" "$([[ -e "${AUXINUX_SOURCES_DIR}/auxinux-debian.sources" ]] && echo oui || echo non)" "oui"
printf 'x\n' >"${AUXINUX_SOURCES_DIR}/brave-browser-release.sources"
: >"${AUXINUX_KEYRING_DIR}/brave-browser-release.asc"
helper remove brave-browser-release.sources
check "Brave: retirable (choix de la personne)" "${rc}" "0"
check "sa cle (posee par l'assistant) n'est pas touchee" "$([[ -e "${AUXINUX_KEYRING_DIR}/brave-browser-release.asc" ]] && echo oui || echo non)" "oui"

echo "== 7. En root, les surcharges de test sont ignorees =="
check "garde EUID presente" "$(grep -c 'if \[\[ "${EUID}" -ne 0 \]\]; then' "${HELPER}")" "1"

echo
if [[ "${fail}" -eq 0 ]]; then echo "TOUS LES TESTS PASSENT"; else echo "ECHEC"; exit 1; fi
