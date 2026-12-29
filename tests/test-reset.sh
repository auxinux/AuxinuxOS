#!/usr/bin/env bash
#
# Reinitialisation d'AuxiNux OS (`auxi reset`, 0.7.2): les parties sans BTRFS.
#
# Ce qui compte: les comptes repris (mot de passe, groupes par nom, shell qui
# existe), rien de l'ancienne personne dans un systeme efface, un echange de
# sous-volumes qui se defait au premier echec, et un menage qui ne supprime que
# ce qu'il a mis de cote. Le parcours complet se valide en VM (tests/README.md).
#
# Usage: bash tests/test-reset.sh
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export AUXINUX_RESET="${HERE}/packages/auxi-cli/auxinux-reset" LANG=C.UTF-8 LANGUAGE= PYTHONDONTWRITEBYTECODE=1

echo "== 1. auxi reset: questions et refus =="
fail=0
check() { if [[ "$2" == "$3" ]]; then echo "  OK   $1"; else echo "  ECHEC $1: attendu [$3] obtenu [$2]"; fail=1; fi; }
CALLS="$(mktemp)"; STUB="$(mktemp)"
trap 'rm -f "${CALLS}" "${STUB}"' EXIT
printf '#!/bin/sh\necho "$*" >>"%s"\n[ "$1" = erase ] && cat >>"%s"\nexit 0\n' "${CALLS}" "${CALLS}" >"${STUB}"
chmod +x "${STUB}"
source "${HERE}/packages/auxi-cli/auxi" >/dev/null
set +e
require_root_for_config() { return 0; }
RESET_HELPER="${STUB}"
ask() { : >"${CALLS}"; out="$( (set -e; run_reset "$1") <<<"$2" 2>&1)"; rc=$?; }
ask "" ""; check "sans version: usage" "${rc}" "64"
ask bidule ""; check "version inconnue: usage" "${rc}" "64"
ask keep "o"; check "un simple « o » ne suffit pas" "$(cat "${CALLS}")" ""
ask keep "REINITIALISER"; check "keep confirme" "$(cat "${CALLS}")" "keep"
ask erase "REINITIALISER"; check "erase exige son propre mot" "$(cat "${CALLS}")" ""
ask erase $'EFFACER\nMarie Tremblay\nmarie\nsecret\nautre'
check "mots de passe differents: refus" "${rc}:$(cat "${CALLS}")" "65:"
ask erase $'EFFACER\nMarie Tremblay\nmarie\nmot de passe\nmot de passe'
check "erase confirme, mot de passe par l'entree" "$(cat "${CALLS}")" \
  $'erase --user marie --full-name Marie Tremblay\nmot de passe'

echo "== 2. Programme de reinitialisation =="
python3 - <<'PY' || fail=1
import importlib.machinery, importlib.util, json, os, sys, tempfile, unittest
loader = importlib.machinery.SourceFileLoader("reset", os.environ["AUXINUX_RESET"])
spec = importlib.util.spec_from_loader("reset", loader)
reset = importlib.util.module_from_spec(spec)
loader.exec_module(reset)

BASE = {
    "passwd": "root:x:0:0:root:/root:/bin/bash\nsddm:x:113:113::/var/lib/sddm:/bin/false\n"
              "ancien:x:1000:1000:Ancien:/home/ancien:/bin/bash\nnobody:x:65534:65534::/:/usr/sbin/nologin\n",
    "shadow": "root:!:1::::::\nsddm:!:1::::::\nancien:$y$vieux:1::::::\nnobody:*:1::::::\n",
    "group": "root:x:0:\nsudo:x:27:ancien\nvideo:x:44:ancien,sddm\nsddm:x:113:\nancien:x:1000:\n",
    "gshadow": "root:*::\nsudo:*::ancien\nvideo:*::ancien,sddm\nsddm:!::\nancien:!::\n",
    "subuid": "ancien:100000:65536\n", "subgid": "ancien:100000:65536\n",
}
# Aujourd'hui: ancien supprime, marie et luc crees, docker installe, sddm a un autre numero.
NOW = {
    "passwd": "root:x:0:0:root:/root:/bin/bash\nsddm:x:120:121::/var/lib/sddm:/bin/false\n"
              "marie:x:1001:1001:Marie:/home/marie:/usr/bin/zsh\nluc:x:1002:1002:Luc:/home/luc:/bin/bash\n",
    "shadow": "root:$y$root:1::::::\nsddm:!:1::::::\nmarie:$y$marie:2::::::\nluc:$y$luc:3::::::\n",
    "group": "root:x:0:\nsudo:x:27:marie\nvideo:x:44:marie,luc\nsddm:x:121:\ndocker:x:990:marie\n"
             "marie:x:1001:\nluc:x:1002:\nfamille:x:1003:marie,luc\n",
    "gshadow": "root:*::\nsudo:*::marie\nvideo:*::marie,luc\nmarie:!::\nluc:!::\nfamille:!::marie,luc\n",
    "subuid": "marie:165536:65536\n", "subgid": "marie:165536:65536\n",
}


class Accounts(unittest.TestCase):
    def test_merge(self):
        out = reset.merge_accounts(NOW, BASE, {"/bin/bash"})
        users = {r[0]: r for r in reset.rows(out["passwd"])}
        self.assertEqual(set(users), {"root", "sddm", "nobody", "marie", "luc"})
        self.assertEqual(users["sddm"][2], "113", "les comptes du systeme gardent leur numero d'origine")
        self.assertEqual(users["marie"][6], "/bin/bash", "zsh n'existe pas dans le systeme d'origine")
        shadow = {r[0]: r[1] for r in reset.rows(out["shadow"])}
        self.assertEqual((shadow["marie"], shadow["luc"], shadow["root"]), ("$y$marie", "$y$luc", "$y$root"))
        self.assertNotIn("ancien", str(out))
        groups = {r[0]: r for r in reset.rows(out["group"])}
        self.assertEqual(groups["sudo"][3], "marie")
        self.assertEqual(groups["video"][3], "sddm,marie,luc")
        self.assertEqual(groups["famille"][2:], ["1003", "marie,luc"])
        self.assertNotIn("docker", groups)
        self.assertEqual({r[0]: r[3] for r in reset.rows(out["gshadow"])}["famille"], "marie,luc")
        self.assertEqual(out["subuid"], "marie:165536:65536\n")
        for text in out.values():       # une ligne par compte, jamais deux
            names = [r[0] for r in reset.rows(text)]
            self.assertEqual(len(names), len(set(names)))

    def test_merge_is_idempotent_on_itself(self):
        self.assertEqual(reset.merge_accounts(NOW, NOW, {"/bin/bash", "/usr/bin/zsh"})["group"],
                         NOW["group"])

    def test_strip(self):
        out = reset.strip_accounts(BASE)
        self.assertNotIn("ancien", str(out))
        self.assertIn("nobody:x:65534", out["passwd"])
        self.assertIn("video:x:44:sddm\n", out["group"])

    def test_new_user(self):
        reset.check_new_user("ancien", "Même nom qu'avant", BASE)
        for name in ("", "Marie", "1marie", "root", "sddm", "sudo", "auxinux", "a b", "x" * 33, "marie\n"):
            with self.assertRaises(reset.Refusal, msg=name):
                reset.check_new_user(name, "", BASE)
        with self.assertRaises(reset.Refusal):
            reset.check_new_user("marie", "Marie, bureau:3", BASE)


class Files(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.top = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def dirs(self, *names):
        for n in names:
            os.makedirs(f"{self.top}/{n}")
            open(f"{self.top}/{n}/{n.split('/')[0]}", "w").close()

    def test_initial(self):
        self.assertIsNone(reset.find_initial(self.top))
        for number, text in ((1, "Avant AuxiNux OS 0.7.1"), (2, "Installation initiale AuxiNuxOS"),
                             (12, "Installation initiale AuxiNuxOS")):
            os.makedirs(f"{self.top}/@snapshots/{number}/snapshot/etc")
            open(f"{self.top}/@snapshots/{number}/snapshot/etc/passwd", "w").close()
            with open(f"{self.top}/@snapshots/{number}/info.xml", "w") as f:
                f.write(reset.snapshot_info(number, "2026-12-29 10:00:00", text))
        self.assertEqual(reset.find_initial(self.top), 2)

    def test_swap(self):
        self.dirs("@", "@home", "neuf", "home-neuf")
        reset.swap_all(self.top, [("@home", "@home.reset-x"), ("home-neuf", "@home"), ("@", "@.old"), ("neuf", "@")])
        self.assertTrue(os.path.exists(f"{self.top}/@/neuf"))
        self.assertTrue(os.path.exists(f"{self.top}/@home/home-neuf"))
        self.assertTrue(os.path.exists(f"{self.top}/@home.reset-x/@home"))

    def test_swap_undone_on_failure(self):
        self.dirs("@", "@home", "home-neuf")
        with self.assertRaises(OSError):     # « neuf » manque: le pire moment, « @ » deja mis de cote
            reset.swap_all(self.top, [("@home", "@home.reset-x"), ("home-neuf", "@home"), ("@", "@.old"), ("neuf", "@")])
        self.assertEqual(sorted(os.listdir(self.top)), ["@", "@home", "home-neuf"])
        self.assertTrue(os.path.exists(f"{self.top}/@/@"))
        self.assertTrue(os.path.exists(f"{self.top}/@home/@home"))

    def test_boot(self):
        os.makedirs(f"{self.top}/boot")
        for name in ("vmlinuz-7", "initrd.img-7"):
            with open(f"{self.top}/boot/{name}", "wb") as f:
                f.truncate(2_000_000)
        cfg = "menuentry {\n\tlinux\t/@/boot/vmlinuz-7 root=UUID=x rootflags=subvol=@\n\tinitrd\t/@/boot/initrd.img-7\n}\n"
        reset.check_boot(self.top, cfg)
        for bad in (cfg.replace("/@/", "/@.restore-20261229-101010/"), "", cfg.replace("vmlinuz-7", "vmlinuz-8")):
            with self.assertRaises(RuntimeError):
                reset.check_boot(self.top, bad)

    def test_session_open(self):
        root = "      3    0 root  -     769 user-early    ttyS0 no -\n      4  104 sddm  seat0 812 greeter tty1 no -\n"
        self.assertFalse(reset.session_open(""))
        self.assertFalse(reset.session_open(root))
        self.assertTrue(reset.session_open(root + "      5 1000 marie seat0 948 user tty1 no -\n"))

    def test_owners(self):
        """Etat d'origine d'avant le 2026-12-18: repare MEME sans mises a jour, sinon rien n'est mis en place."""
        with tempfile.TemporaryDirectory() as root:
            os.makedirs(f"{root}/etc"); os.makedirs(f"{root}/usr")
            self.assertEqual(reset.not_root(root, os.getuid()), [])
            self.assertEqual(reset.not_root(root, os.getuid() + 1), ["/", "/etc", "/usr"])
        calls = []

        class Fake(reset.Reset):
            def __init__(self, update):
                self.update, self.mode = update, "keep"

            def __getattribute__(self, name):
                if name in ("open_top", "create", "upgrade", "discard_root", "identity", "keep", "boot",
                            "undo_snapshot", "install_finish", "umount_root", "swap", "cleanup"):
                    return lambda *a, **k: calls.append(name)
                return super().__getattribute__(name)

            def chroot(self, *argv, **options):
                calls.append(("chroot", argv, options["data"]))

        saved = reset.read, reset.not_root, reset.free_space
        try:
            reset.read = lambda path: "SCRIPT" if path == reset.FIX_OWNERS else ""
            reset.free_space = lambda: 100 * reset.GIB
            reset.not_root = lambda root: []
            for update in (True, False):
                calls.clear()
                Fake(update).go()
                fix = ("chroot", ("/bin/sh", "-s", "repair"), "SCRIPT")
                self.assertIn(fix, calls)
                self.assertLess(calls.index(fix), calls.index("keep"))
                if update:  # upgrade() rend None ici: mises a jour impossibles, copie recommencee
                    self.assertLess(calls.index("discard_root"), calls.index(fix))
            reset.not_root = lambda root: ["/etc"]
            calls.clear()
            self.assertRaises(RuntimeError, Fake(False).go)
            self.assertNotIn("swap", calls)
            self.assertIn("cleanup", calls)
        finally:
            reset.read, reset.not_root, reset.free_space = saved

    def test_deletable(self):
        for name in ("@.rollback-20261229-101010", "@home.reset-20261229-101010", "@snapshots.restore-20261229-101010"):
            self.assertTrue(reset.DELETABLE.match(name), name)
        for name in ("@", "@home", "@snapshots", "@swap", "@data", "@home.reset-", "@home.reset-20261229-101010/x",
                     "../@home.reset-20261229-101010", "@photos.reset-20261229-101010"):
            self.assertFalse(reset.DELETABLE.match(name), name)


unittest.main(argv=["reset"], verbosity=0)
PY

if [[ "${fail}" -eq 0 ]]; then echo "TOUS LES TESTS PASSENT"; else echo "ECHEC"; exit 1; fi
