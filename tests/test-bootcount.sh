#!/usr/bin/env bash
#
# Repli de GRUB quand un noyau ne demarre pas du tout (0.7.0):
# packages/release/root/usr/lib/auxinux/auxinux-bootcount.
#
# Cote Linux: le compteur sur la partition EFI est remis a zero, le noyau en
# cours devient le « dernier qui a marche », le repli est efface quand le noyau
# qui avait echoue finit par demarrer ou qu'un nouveau noyau arrive. Cote GRUB:
# le code emis est verifie par grub-script-check s'il est present, puis son
# comportement est SIMULE (trois essais, repli, menu) en traduisant les quelques
# commandes GRUB utilisees.
#
# grub-editenv est simule s'il n'est pas installe (meme format de sortie).
#
# Usage: bash tests/test-bootcount.sh
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HELPER="${ROOT}/packages/release/root/usr/lib/auxinux/auxinux-bootcount"
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT
fail=0
check() {
  if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  FAIL $1: obtenu «$2», attendu «$3»"; fail=1; fi
}

if [[ "$(id -u)" -eq 0 ]]; then echo "a lancer SANS root (les chemins de test sont ignores en root)"; exit 77; fi

mkdir -p "${WORK}/bin" "${WORK}/esp" "${WORK}/run"
if ! command -v grub-editenv >/dev/null 2>&1; then
  cat >"${WORK}/bin/grub-editenv" <<'STUB'
#!/usr/bin/env bash
# Simulation: un fichier « nom=valeur » (le vrai est un bloc de 1024 octets).
f="$1"; shift; cmd="$1"; shift
case "${cmd}" in
  create) printf '# GRUB Environment Block\n' >"${f}" ;;
  list) grep -v '^#' "${f}" ;;
  set) for kv in "$@"; do k="${kv%%=*}"; sed -i "/^${k}=/d" "${f}"; echo "${kv}" >>"${f}"; done ;;
  unset) for k in "$@"; do sed -i "/^${k}=/d" "${f}"; done ;;
esac
STUB
  chmod +x "${WORK}/bin/grub-editenv"
fi
export PATH="${WORK}/bin:${PATH}"

UUID=11111111-2222-3333-4444-555555555555
export AUXINUX_ESP="${WORK}/esp" AUXINUX_RUN_DIR="${WORK}/run" AUXINUX_ESP_UUID="ABCD-1234"
export AUXINUX_GRUB_CFG="${WORK}/grub.cfg" AUXINUX_CMDLINE="${WORK}/cmdline"
ENV="${WORK}/esp/EFI/auxinux/bootcount.env"
cat >"${AUXINUX_GRUB_CFG}" <<EOF
menuentry 'AuxiNux OS' --class debian \$menuentry_id_option 'gnulinux-simple-${UUID}' {
	linux	/@/boot/vmlinuz-7.3.9-auxinuxos-amd64 root=UUID=${UUID} ro
}
submenu 'Options avancees' \$menuentry_id_option 'gnulinux-advanced-${UUID}' {
	menuentry 'AuxiNux OS, avec Linux 7.3.9' --class debian \$menuentry_id_option 'gnulinux-7.3.9-auxinuxos-amd64-advanced-${UUID}' {
		linux	/@/boot/vmlinuz-7.3.9-auxinuxos-amd64 root=UUID=${UUID} ro
	}
	menuentry 'AuxiNux OS, avec Linux 7.3.3' --class debian \$menuentry_id_option 'gnulinux-7.3.3-auxinuxos-amd64-advanced-${UUID}' {
		linux	/@/boot/vmlinuz-7.3.3-auxinuxos-amd64 root=UUID=${UUID} ro
	}
}
EOF
printf 'BOOT_IMAGE=/@/boot/vmlinuz root=UUID=x ro quiet panic=10\n' >"${AUXINUX_CMDLINE}"
ID_NEW="gnulinux-advanced-${UUID}>gnulinux-7.3.9-auxinuxos-amd64-advanced-${UUID}"
ID_OLD="gnulinux-advanced-${UUID}>gnulinux-7.3.3-auxinuxos-amd64-advanced-${UUID}"
val() { grub-editenv "${ENV}" list | sed -n "s/^$1=//p"; }

echo "== 1. Sans partition EFI: rien =="
AUXINUX_ESP="${WORK}/absente" "${HELPER}" grub-snippet >"${WORK}/none.out"
check "aucun code GRUB (BIOS)" "$(wc -c <"${WORK}/none.out")" "0"
AUXINUX_ESP="${WORK}/absente" "${HELPER}" good 2>/dev/null
check "good sans EFI: sort sans erreur" "$?" "0"

echo "== 2. Code GRUB =="
"${HELPER}" grub-snippet >"${WORK}/snippet.cfg"
check "fichier cree sur la partition EFI" "$([[ -s "${ENV}" ]] && echo oui)" "oui"
check "compteur a 0" "$(val auxi_tries)" "0"
check "cherche la partition EFI par UUID" "$(grep -c 'search --no-floppy --fs-uuid --set=auxi_esp ABCD-1234' "${WORK}/snippet.cfg")" "1"
check "charge seulement ses variables" "$(grep -c 'load_env --skip-sig --file "${auxi_env}" auxi_tries auxi_good_entry auxi_fallback auxi_failed' "${WORK}/snippet.cfg")" "1"
check "un demarrage force (grub-reboot) n'est pas detourne" "$(grep -c 'boot_once' "${WORK}/snippet.cfg")" "1"
if command -v grub-script-check >/dev/null 2>&1; then
  grub-script-check "${WORK}/snippet.cfg"; check "grub-script-check" "$?" "0"
else
  echo "  (grub-script-check absent: syntaxe GRUB non verifiee ici)"
fi
"${HELPER}" grub-snippet >/dev/null
check "update-grub suivant: le fichier existant est garde" "$(val auxi_tries)" "0"

echo "== 3. Simulation de GRUB =="
# Traduction ligne a ligne du code emis: [ ] -> [[ ]] pour -ge, et les
# commandes search/load_env/save_env remplacees par des fonctions bash.
grub_boot() {
  # $1: entree par defaut choisie par 00_header; $2: boot_once
  local default="$1" boot_once="${2:-}" auxi_esp auxi_env auxi_tries="" auxi_good_entry="" auxi_fallback="" auxi_failed=""
  local timeout=5 timeout_style=hidden
  search() { eval "${3#--set=}=esp"; }
  load_env() { shift 3; local k; for k in "$@"; do eval "$k=\"\$(val $k)\""; done; }
  save_env() { shift 2; local k; for k in "$@"; do grub-editenv "${ENV}" set "$k=${!k}"; done; }
  local code
  code="$(sed -e 's/^set \([a-z_]*\)=/\1=/' -e 's/\bset \([a-z_]*\)=/\1=/' \
              -e 's/\[ -s "\${auxi_env}" \]/true/' \
              -e 's/^\(\s*\)set /\1/' "${WORK}/snippet.cfg")"
  eval "${code}"
  echo "${default}|${timeout_style}|${timeout}"
}

"${HELPER}" good 2>/dev/null
check "demarrage reussi: compteur a 0" "$(val auxi_tries)" "0"
AUXINUX_KERNEL=7.3.3-auxinuxos-amd64 "${HELPER}" good 2>/dev/null
check "dernier bon noyau = celui qui tourne" "$(val auxi_good_entry)" "${ID_OLD}"
check "etat lisible sans droits" "$(cat "${WORK}/run/bootcount" | head -n1)" "fallback=0"

# Un nouveau noyau (7.3.9) arrive: le hook du paquet efface tout repli.
"${HELPER}" clear
check "essai 1: le noyau par defaut" "$(grub_boot 0)" "0|hidden|5"
check "  compteur" "$(val auxi_tries)" "1"
check "essai 2: le noyau par defaut" "$(grub_boot 0)" "0|hidden|5"
check "essai 3: REPLI sur le dernier bon" "$(grub_boot 0)" "${ID_OLD}|hidden|5"
check "  repli retenu" "$(val auxi_fallback)/$(val auxi_failed)" "1/0"
check "grub-reboot (boot_once) n'est pas detourne" "$(grub_boot 0 true)" "0|hidden|5"
check "essai 5: menu affiche 30 s" "$(grub_boot 0)" "${ID_OLD}|menu|30"
check "  compteur plafonne" "$(grub_boot 0 >/dev/null; val auxi_tries)" "9"

# Le noyau de repli demarre.
AUXINUX_KERNEL=7.3.3-auxinuxos-amd64 "${HELPER}" good 2>"${WORK}/good.err"
check "repli: compteur a 0" "$(val auxi_tries)" "0"
check "  repli garde (le noyau 7.3.9 reste ecarte)" "$(val auxi_fallback)" "1"
check "  etat: noyau en echec nomme" "$(tr '\n' ' ' <"${WORK}/run/bootcount")" "fallback=1 running=7.3.3-auxinuxos-amd64 failed=7.3.9-auxinuxos-amd64 "
check "demarrages suivants: le dernier bon, sans menu" "$(grub_boot 0)" "${ID_OLD}|hidden|5"

# auxi check le signale.
export AUXI_BOOTCOUNT_STATUS="${WORK}/run/bootcount"
out="$(
  LANG=C.UTF-8 LANGUAGE= LC_ALL= LC_MESSAGES=
  source "${ROOT}/packages/auxi-cli/auxi" >/dev/null
  set +e
  # Seule la section 8 compte ici: le reste lit le vrai systeme.
  INTEG_LINES=()
  BOOTCOUNT_STATUS="${AUXI_BOOTCOUNT_STATUS}"
  eval "$(sed -n '/# 8. Repli de GRUB/,/^  fi$/p' "${ROOT}/packages/auxi-cli/auxi" | sed '1i f8() {' | sed '$a }')"
  f8
  printf '%s\n' "${INTEG_LINES[@]}"
)"
check "auxi check: attention, noyau nomme" "$(grep -c $'^attention\tdemarrage\t.*7.3.9-auxinuxos-amd64 n.a pas démarré' <<<"${out}")" "1"

# Choisi a la main dans le menu, le noyau 7.3.9 demarre finalement.
AUXINUX_KERNEL=7.3.9-auxinuxos-amd64 "${HELPER}" good 2>/dev/null
check "le noyau en echec demarre: repli efface" "$(val auxi_fallback)|$(val auxi_good_entry)" "|${ID_NEW}"
check "  etat" "$(head -n1 "${WORK}/run/bootcount")" "fallback=0"

echo "== 4. Medium live et instantane: rien n'est conclu =="
grub-editenv "${ENV}" set auxi_tries=2
printf 'BOOT_IMAGE=/@/boot/vmlinuz auxinux.snapshot=1\n' >"${AUXINUX_CMDLINE}"
"${HELPER}" good 2>/dev/null
check "instantane: compteur intact" "$(val auxi_tries)" "2"
printf 'boot=live components\n' >"${AUXINUX_CMDLINE}"
"${HELPER}" good 2>/dev/null
check "live: compteur intact" "$(val auxi_tries)" "2"

echo "== 5. Paquet =="
REL="${ROOT}/packages/release/root"
check "script GRUB executable, apres 00_header" "$([[ -x "${REL}/etc/grub.d/09_auxinux_bootcount" ]] && echo oui)" "oui"
check "hook des noyaux executable" "$([[ -x "${REL}/etc/kernel/postinst.d/zz-auxinux-bootcount" ]] && echo oui)" "oui"
check "panic=10" "$(grep -c 'GRUB_CMDLINE_LINUX="${GRUB_CMDLINE_LINUX} panic=10"' "${REL}/etc/default/grub.d/51-auxinux-panic.cfg")" "1"
check "service: good" "$(grep -c '^ExecStart=/usr/lib/auxinux/auxinux-bootcount good$' "${REL}/usr/lib/systemd/system/auxinux-bootcount.service")" "1"
check "postinst active le service" "$(grep -c 'systemctl enable auxinux-bootcount.service' "${ROOT}/packages/release/debian/postinst")" "1"
check "auxi kernel activate efface le repli" "$(grep -c '^ *kernel_clear_fallback$' "${ROOT}/packages/auxi-cli/auxi")" "2"

echo
if [[ "${fail}" == "0" ]]; then echo "TOUS LES TESTS PASSENT"; else echo "DES TESTS ECHOUENT"; exit 1; fi
