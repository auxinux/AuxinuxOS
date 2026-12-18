#!/usr/bin/env bash
#
# `auxi --yes --progress`: le chemin qu'emprunte le centre de controle.
#
# PANNE A L'ORIGINE DE CE TEST (2026-10-02): « Mettre a jour le systeme »
# echouait apres plusieurs minutes avec « Echec de l'operation » et rien
# d'autre. Le centre lance `pkexec auxi upgrade` sans terminal, entree standard
# fermee; `apt-get upgrade` sans -y posait « Continuer ? [O/n] », lisait une fin
# de fichier, repondait « Abandon. » et sortait en 1 -- sur la sortie standard,
# que l'interface ne lisait pas.
#
# apt-get et flatpak sont remplaces par des stubs qui consignent leurs
# arguments. Le faux apt-get reproduit le comportement reel: sans -y, il
# abandonne sur une entree fermee.
#
# Usage: bash tests/test-auxi-noninteractive.sh
set -uo pipefail

AUXI_BIN="${AUXI_BIN:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/packages/auxi-cli/auxi}"
if [[ ! -r "${AUXI_BIN}" ]]; then
  echo "auxi introuvable: ${AUXI_BIN}" >&2
  exit 66
fi

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT
CALLS="${WORK}/calls"

cat >"${WORK}/apt-get" <<STUB
#!/usr/bin/env bash
echo "apt-get \$* DEBIAN_FRONTEND=\${DEBIAN_FRONTEND:-}" >>"${CALLS}"
case " \$* " in
  *" -y "*) echo "Lecture des listes de paquets..."; exit 0 ;;
esac
# Comportement reel d'apt-get sans terminal: la question recoit une fin de
# fichier, la transaction est abandonnee, et tout part sur la sortie STANDARD.
printf 'Souhaitez-vous continuer ? [O/n] '
if read -r answer && [[ "\${answer}" =~ ^[OoYy] ]]; then exit 0; fi
echo "Abandon."
exit 1
STUB
chmod +x "${WORK}/apt-get"

FLATPAK_RC=0
# Sorties simulees de `flatpak search` et `flatpak remote-ls` (colonnes
# separees par des tabulations, comme hors terminal).
FLATPAK_SEARCH_OUT=""
FLATPAK_REMOTE_OUT=""
flatpak() {
  echo "flatpak $*" >>"${CALLS}"
  case "$1" in
    search) [[ -n "${FLATPAK_SEARCH_OUT}" ]] && printf '%s\n' "${FLATPAK_SEARCH_OUT}" ;;
    remote-ls) [[ -n "${FLATPAK_REMOTE_OUT}" ]] && printf '%s\n' "${FLATPAK_REMOTE_OUT}" ;;
  esac
  return "${FLATPAK_RC}"
}

# Charge les fonctions sans executer de commande (aucun argument: usage).
source "${AUXI_BIN}" >/dev/null
# Le harnais observe des codes de sortie: pas d'arret sur erreur ICI. Chaque
# cas remet en revanche `set -e` dans son sous-shell, comme dans le vrai
# script: c'est lui qui fait sortir `auxi` quand apt-get echoue.
set +e
apt_real() { echo "${WORK}/apt-get"; }
apt_cache() { echo "apt-cache $*" >>"${CALLS}"; }
require_root_for_deb() { return 0; }
# L'etape noyaux de osupdate a son propre test (test-auxi-kernel.sh): ici, on
# verifie seulement qu'elle est appelee.
kernel_update_channels() { echo "etape-noyaux" >>"${CALLS}"; }
# Installation DEB activee pour les cas 1 a 7; le cas 8 la coupe.
APPS_CONF="${WORK}/apps.conf"
printf 'DEB_APPS=1\n' >"${APPS_CONF}"

fail=0
check() {
  if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  ECHEC $1: attendu [$3] obtenu [$2]"; fail=1; fi
}
has() {
  if grep -qF -- "$2" "${CALLS}"; then echo "  OK   $1"; else echo "  ECHEC $1: [$2] absent de:"; sed 's/^/         /' "${CALLS}"; fail=1; fi
}
lacks() {
  if ! grep -qF -- "$2" "${CALLS}"; then echo "  OK   $1"; else echo "  ECHEC $1: [$2] present"; fail=1; fi
}

echo "== 1. Sans --yes, une entree fermee fait echouer (la panne d'origine) =="
: >"${CALLS}"
ASSUME_YES=0 PROGRESS=0
out="$( (set -e; run_upgrade) </dev/null 2>&1)"
check "code de sortie" "$?" "1"
check "la raison est sur la sortie standard" "$(grep -c 'Abandon.' <<<"${out}")" "1"

echo "== 2. Le chemin du centre: auxi --yes --progress upgrade =="
: >"${CALLS}"
ASSUME_YES=1 PROGRESS=1
export DEBIAN_FRONTEND=noninteractive
( set -e; run_upgrade ) </dev/null >/dev/null 2>&1
check "reussit sans terminal" "$?" "0"
has "apt-get recoit -y" "apt-get -y "
has "fichiers de configuration modifies conserves" "Dpkg::Options::=--force-confold"
has "dpkg tranche seul quand il le peut" "Dpkg::Options::=--force-confdef"
has "lignes d'avancement sur la sortie standard" "APT::Status-Fd=1"
has "debconf sans question" "DEBIAN_FRONTEND=noninteractive"
has "flatpak sans tableau anime" "flatpak update -y --noninteractive"
unset DEBIAN_FRONTEND

echo "== 3. Un echec Flatpak n'empeche plus les correctifs DEB =="
: >"${CALLS}"
FLATPAK_RC=1
( set -e; run_upgrade ) </dev/null >/dev/null 2>&1
check "l'echec est rendu" "$?" "1"
has "apt-get upgrade a quand meme tourne" "upgrade --with-new-pkgs DEBIAN_FRONTEND"
FLATPAK_RC=0

echo "== 3b. Le systeme se met a jour avec ses NOUVEAUX paquets (noyau) =="
# PANNE (2026-10-07): `apt-get upgrade` simple met de cote (« kept back ») un
# kernel-auxinuxos qui tire un nouveau linux-image, et sort en 0.
: >"${CALLS}"
ASSUME_YES=1 PROGRESS=1
( set -e; run_upgrade ) </dev/null >/dev/null 2>&1
check "reussit" "$?" "0"
has "les index sont rafraichis d'abord" "update DEBIAN_FRONTEND"
has "upgrade accepte les nouveaux paquets tires" "upgrade --with-new-pkgs"
lacks "jamais de full-upgrade (qui retirerait des paquets)" "full-upgrade"
has "les noyaux d'essai suivent" "etape-noyaux"
check "update AVANT upgrade" \
  "$(grep '^apt-get' "${CALLS}" | grep -e ' update ' -e 'upgrade --with' | head -n1 | grep -c ' update ')" "1"

echo "== 3c. auxi osupdate: le systeme seul, quel que soit le reglage DEB =="
printf 'DEB_APPS=0\n' >"${APPS_CONF}"
: >"${CALLS}"
( set -e; run_osupdate ) </dev/null >/dev/null 2>&1
check "reussit avec DEB_APPS=0" "$?" "0"
has "upgrade --with-new-pkgs" "upgrade --with-new-pkgs"
lacks "aucune application Flatpak touchee" "flatpak"
printf 'DEB_APPS=1\n' >"${APPS_CONF}"

echo "== 3d. osupdate installe la version d'AuxiNux OS si elle manque =="
# Une machine d'avant le 2026-10-09 n'a pas auxinuxos-release, et
# `upgrade --with-new-pkgs` n'installe jamais un paquet que rien ne demande.
deb_installed() { return 1; }
: >"${CALLS}"
( set -e; run_osupdate ) </dev/null >/dev/null 2>&1
has "installe auxinuxos-release absent" "install -- auxinuxos-release"
deb_installed() { [[ "$1" == "auxinuxos-release" ]]; }
: >"${CALLS}"
( set -e; run_osupdate ) </dev/null >/dev/null 2>&1
lacks "deja installe: suit la mise a jour ordinaire" "install -- auxinuxos-release"
unset -f deb_installed
source <(sed -n '/^deb_installed()/,/^}/p' "${AUXI_BIN}")

echo "== 4. Le terminal garde son comportement sans --yes =="
: >"${CALLS}"
ASSUME_YES=0 PROGRESS=0
( set -e; run_install --deb vlc ) </dev/null >/dev/null 2>&1
lacks "aucun -y impose" " -y "
lacks "aucune ligne d'avancement imposee" "Status-Fd"

echo "== 5. Desinstallation depuis le centre (apt-get remove questionne toujours) =="
: >"${CALLS}"
ASSUME_YES=1 PROGRESS=1
( set -e; run_uninstall --deb vlc ) </dev/null >/dev/null 2>&1
check "reussit sans terminal" "$?" "0"
has "remove recoit -y" "apt-get -y "

echo "== 6. Plusieurs elements en une transaction (assistant de premier demarrage) =="
: >"${CALLS}"
ASSUME_YES=1 PROGRESS=1
( set -e; run_install --flatpak org.mozilla.firefox org.videolan.VLC ) </dev/null >/dev/null 2>&1
check "reussit" "$?" "0"
has "les deux applications en un seul appel, deja installee = mise a jour" \
  "flatpak install -y --noninteractive --or-update flathub -- org.mozilla.firefox org.videolan.VLC"
: >"${CALLS}"
( set -e; run_install --deb brave-browser vlc ) </dev/null >/dev/null 2>&1
has "les deux paquets en un seul apt-get" "install -- brave-browser vlc"

echo "== 7. Options globales: avant la commande seulement =="
parse() {
  # Sous-shell: chaque cas repart d'un etat vierge.
  ( set -- "$@"; source "${AUXI_BIN}" >/dev/null 2>&1; echo "${ASSUME_YES}${PROGRESS} ${DEBIAN_FRONTEND:-}" )
}
check "--yes --progress" "$(parse --yes --progress)" "11 noninteractive"
check "--progress seul" "$(parse --progress)" "01 "
check "sans option" "$(parse)" "00 "
# `auxi rollback N --yes` confirme une restauration: ce --yes-la ne doit PAS
# etre lu comme l'option globale.
check "--yes apres la commande ignore" "$(parse help --yes)" "00 "

echo "== 8. Flatpak d'abord, DEB seulement si active et sans Flatpak =="
# PANNE (2026-10-06): `auxi install gimp` installait le DEB, parce que seul
# l'identifiant exact org.gimp.GIMP etait reconnu comme Flatpak.
GIMP_SEARCH=$'org.gimp.GIMP.Manual\tGIMP User Manual\tflathub\norg.gimp.GIMP\tGNU Image Manipulation Program\tflathub\norg.gimp.GIMP.Plugin.Resynthesizer\tResynthesizer\tflathub'
ASSUME_YES=1 PROGRESS=0
FLATPAK_SEARCH_OUT="${GIMP_SEARCH}"
for etat in 0 1; do
  printf 'DEB_APPS=%s\n' "${etat}" >"${APPS_CONF}"
  : >"${CALLS}"
  ( set -e; run_install gimp ) </dev/null >/dev/null 2>&1
  check "gimp (DEB_APPS=${etat}): reussit" "$?" "0"
  has "gimp (DEB_APPS=${etat}): le Flatpak org.gimp.GIMP, pas un greffon" "flatpak install -y --noninteractive flathub -- org.gimp.GIMP"
  lacks "gimp (DEB_APPS=${etat}): aucun apt-get" "apt-get"
done
check "nom affiche: OBS Studio" "$(pick_flatpak_id obs-studio <<<$'com.obsproject.Studio\tOBS Studio\tflathub')" "com.obsproject.Studio"
check "identifiant complet, casse ignoree" "$(pick_flatpak_id org.videolan.vlc <<<$'org.videolan.VLC\tVLC\tflathub')" "org.videolan.VLC"
check "une autre remote que flathub ne compte pas" "$(pick_flatpak_id vlc <<<$'org.videolan.VLC\tVLC\tautre' || echo aucun)" "aucun"
check "aucune correspondance approximative" "$(pick_flatpak_id gim <<<"${GIMP_SEARCH}" || echo aucun)" "aucun"

# Aucun Flatpak: DEB desactive -> refus avec suggestions; active -> DEB.
FLATPAK_SEARCH_OUT=$'org.example.Htop2\tHtop Deux\tflathub'
printf 'DEB_APPS=0\n' >"${APPS_CONF}"
: >"${CALLS}"
out="$( (set -e; run_install htop) </dev/null 2>&1)"
check "sans Flatpak, DEB desactive: refus" "$?" "1"
lacks "sans Flatpak, DEB desactive: aucun apt-get" "apt-get"
check "la suggestion est affichee" "$(grep -c 'org.example.Htop2' <<<"${out}")" "1"
check "la facon d'activer le DEB est dite" "$(grep -c 'auxi set deb=true' <<<"${out}")" "1"
printf 'DEB_APPS=1\n' >"${APPS_CONF}"
: >"${CALLS}"
( set -e; run_install htop ) </dev/null >/dev/null 2>&1
check "sans Flatpak, DEB active: reussit" "$?" "0"
has "sans Flatpak, DEB active: apt-get install htop" "install -- htop"

# --deb explicite, DEB desactive: nouveau paquet refuse, paquet installe mis a
# jour (chemin du centre), paquets de l'assistant acceptes.
printf 'DEB_APPS=0\n' >"${APPS_CONF}"
deb_installed() { [[ "$1" == "auxioffice" ]]; }
: >"${CALLS}"
( set -e; run_install --deb vlc ) </dev/null >/dev/null 2>&1
check "--deb d'un paquet nouveau, DEB desactive: refus" "$?" "1"
lacks "--deb refuse: aucun apt-get" "apt-get"
( set -e; run_install --deb auxioffice ) </dev/null >/dev/null 2>&1
check "--deb d'un paquet installe (mise a jour): accepte" "$?" "0"
: >"${CALLS}"
( set -e; AUXI_DEB_SYSTEME=1 run_install --deb brave-browser ) </dev/null >/dev/null 2>&1
check "--deb de l'assistant: accepte" "$?" "0"
has "--deb de l'assistant: apt-get install" "install -- brave-browser"

# --allow-deb (2026-10-26): DEB permis pour CETTE commande seulement.
printf 'DEB_APPS=0\n' >"${APPS_CONF}"
: >"${CALLS}"
( set -e; run_install --deb --allow-deb vlc gimp ) </dev/null >/dev/null 2>&1
check "--deb --allow-deb, DEB desactive: accepte" "$?" "0"
has "--allow-deb: les paquets nommes, une transaction" "install -- vlc gimp"
lacks "--allow-deb n'est pas passe a apt" "allow-deb"
: >"${CALLS}"
( set -e; run_install --allow-deb --deb vlc ) </dev/null >/dev/null 2>&1
check "--allow-deb avant --deb: accepte aussi" "$?" "0"
check "le reglage n'est pas change" "$(cat "${APPS_CONF}")" "DEB_APPS=0"
: >"${CALLS}"
( set -e; run_install --deb vlc ) </dev/null >/dev/null 2>&1
check "commande suivante sans --allow-deb: refus" "$?" "1"
FLATPAK_SEARCH_OUT=""
: >"${CALLS}"
( set -e; run_install --allow-deb htop ) </dev/null >/dev/null 2>&1
check "sans --deb: Flatpak d'abord, puis DEB permis cette fois" "$?" "0"
has "  -> apt-get install htop" "install -- htop"
out="$( (set -e; run_install --deb vlc) </dev/null 2>&1)"
check "le refus indique --allow-deb" "$(grep -c -- '--allow-deb' <<<"${out}")" "1"

# La recherche ne liste les DEB que si leur installation est activee.
: >"${CALLS}"
( set -e; run_search gimp ) </dev/null >/dev/null 2>&1
lacks "recherche, DEB desactive: pas d'apt-cache" "apt-cache search"
printf 'DEB_APPS=1\n' >"${APPS_CONF}"
: >"${CALLS}"
( set -e; run_search gimp ) </dev/null >/dev/null 2>&1
has "recherche, DEB active: apt-cache aussi" "apt-cache search -- gimp"

echo "== 9. Nettoyage: autoremove (2026-10-26) =="
ASSUME_YES=1 PROGRESS=0
: >"${CALLS}"
( set -e; run_autoremove ) </dev/null >/dev/null 2>&1
check "autoremove reussit sans terminal" "$?" "0"
has "DEB: apt-get autoremove --purge, sans question" "apt-get -y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold autoremove --purge"
has "Flatpak: environnements inutilises" "flatpak uninstall --unused -y --noninteractive"
: >"${CALLS}"
( set -e; run_autoremove --deb ) </dev/null >/dev/null 2>&1
has "--deb: apt seulement" "autoremove --purge"
lacks "--deb: pas de Flatpak" "flatpak uninstall"
: >"${CALLS}"
( set -e; run_autoremove --flatpak ) </dev/null >/dev/null 2>&1
has "--flatpak: Flatpak seulement" "flatpak uninstall --unused"
lacks "--flatpak: pas d'apt" "apt-get"
: >"${CALLS}"
( set -e; run_autoremove firefox ) </dev/null >/dev/null 2>&1
check "autoremove avec un nom de paquet: refuse" "$?" "64"
check "  rien n'est lance" "$(wc -l <"${CALLS}" | tr -d ' ')" "0"

echo "== 10. Noms donnes a apt: jamais un motif, jamais un retrait deguise (audit du 2026-12-18) =="
# apt-get prend « paquet- » pour un RETRAIT, et un nom inconnu pour un motif
# (« bash* », « ^lib »): `auxi install --deb` pouvait retirer ou installer
# autre chose que ce qui etait ecrit.
printf 'DEB_APPS=1\n' >"${APPS_CONF}"
ASSUME_YES=1 PROGRESS=0
for nom in 'sudo-' 'bash*' '^lib' 'lib.*' 'a|b' 'x?' '[abc]' 'vlc$'; do
  check "nom « ${nom} » refuse" "$(deb_arg_ok "${nom}" && echo accepte || echo refuse)" "refuse"
done
for nom in vlc libstdc++6 liblzma5:i386 python3.13 g++ 0ad; do
  check "nom « ${nom} » accepte" "$(deb_arg_ok "${nom}" && echo accepte || echo refuse)" "accepte"
done
: >"${CALLS}"
( set -e; run_install --deb 'sudo-' ) </dev/null >/dev/null 2>&1
check "install --deb sudo-: refuse" "$?" "64"
lacks "  apt-get n'est pas lance" "apt-get"
: >"${CALLS}"
( set -e; run_uninstall --deb 'lib*' ) </dev/null >/dev/null 2>&1
check "uninstall --deb lib*: refuse" "$?" "64"
lacks "  apt-get n'est pas lance" "apt-get"
: >"${CALLS}"
( set -e; run_uninstall --deb vlc ) </dev/null >/dev/null 2>&1
has "un nom exact: motifs d'apt coupes" "-o APT::Cmd::Pattern-Only=true remove -- vlc"

echo "== 11. Un nom que plusieurs applications Flatpak portent n'en choisit aucune =="
DEUX=$'org.gnome.Calculator\tCalculator\tflathub\norg.kde.kcalc\tKCalc\tflathub\nio.elementary.calculator\tCalculator\tflathub'
check "« calculator »: deux applications, aucune choisie" "$(pick_flatpak_id calculator <<<"${DEUX}" || echo aucun)" "aucun"
check "l'identifiant complet reste sans ambiguite" "$(pick_flatpak_id org.gnome.Calculator <<<"${DEUX}")" "org.gnome.Calculator"
check "un nom porte par une seule application" "$(pick_flatpak_id kcalc <<<"${DEUX}")" "org.kde.kcalc"

echo "== 12. Desinstallation sans option: le DEB seulement si le paquet existe =="
# Le harnais remplace deja deb_installed (cas 3d): on la remet apres.
avant_12="$(declare -f deb_installed)"
deb_installed() { [[ "$1" == htop ]]; }
FLATPAK_RC=1
: >"${CALLS}"
( set -e; run_uninstall htop ) </dev/null >/dev/null 2>&1
check "paquet DEB installe: retire" "$?" "0"
has "  par apt-get remove" "remove -- htop"
: >"${CALLS}"
out="$( (set -e; run_uninstall org.example.Absente) </dev/null 2>&1)"
check "ni Flatpak ni DEB sous ce nom: echec dit" "$?" "1"
lacks "  apt-get ne recoit pas un identifiant Flatpak" "apt-get"
check "  le message nomme l'element" "$(grep -c 'org.example.Absente' <<<"${out}")" "1"
FLATPAK_RC=0
eval "${avant_12}"

echo "== 13. Depots tiers: l'hote reel d'une adresse (identite, port, casse, suite) =="
APT_ETC="${WORK}/apt-etc"
mkdir -p "${APT_ETC}/sources.list.d"
printf 'deb [signed-by=/x arch=amd64] https://deb.debian.org:x@evil.example/debian stable main\n' >"${APT_ETC}/sources.list.d/piege.list"
printf 'types: deb\nuris: https://un.example.net/a\n https://deux.example.net/b\nsuites: stable\n' >"${APT_ETC}/sources.list.d/suite.sources"
printf 'Types: deb\nURIs: https://DEP.AUXINUX.CA:443/DEBIAN\nSuites: trixie\n\nTypes: deb\nURIs: https://coupe.example.net\nSuites: x\nEnabled: no\n' >"${APT_ETC}/sources.list.d/auxinux-debian.sources"
check "les trois hotes tiers, et eux seuls" "$(third_party_sources | cut -f2 | tr '\n' ' ')" "evil.example deux.example.net un.example.net "
rm -rf "${APT_ETC}"

if [[ "${fail}" -eq 0 ]]; then
  echo "test-auxi-noninteractive: OK"
else
  echo "test-auxi-noninteractive: ECHEC"
fi
exit "${fail}"
