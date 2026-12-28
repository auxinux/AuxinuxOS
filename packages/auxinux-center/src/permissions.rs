//! Permissions des applications Flatpak (AuxiNux OS 0.7.0), a la maniere de
//! Flatseal.
//!
//! Pourquoi: Flatpak d'abord, c'est la promesse d'applications ISOLEES. Encore
//! faut-il voir ce que chacune s'autorise et pouvoir le retirer, sans
//! connaitre `flatpak override`.
//!
//! Choix:
//!   - seulement les permissions qu'une personne comprend (reseau, fichiers,
//!     peripheriques, son), pas les dizaines de cles de Flatpak;
//!   - les changements sont des surcharges PAR UTILISATEUR (`flatpak override
//!     --user`): aucune invite de mot de passe, rien d'impose aux autres
//!     comptes, et « Reinitialiser » revient exactement aux reglages de
//!     l'application;
//!   - l'etat affiche est l'etat EFFECTIF: permissions de l'application, puis
//!     surcharges du systeme, puis celles de l'utilisateur, dans l'ordre ou
//!     Flatpak les applique.
//!
//! Ce module ne depend pas de l'interface (`cargo test --no-default-features`).

use crate::lang::{text, Text};
use crate::model::ActionResult;
use crate::util::run;

/// Une permission montree dans le centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permission {
    pub label: Text,
    pub detail: Text,
    /// Cle de la section [Context] des metadonnees Flatpak.
    key: &'static str,
    /// Valeur dans cette cle (« network », « home »...).
    value: &'static str,
}

pub const PERMISSIONS: [Permission; 5] = [
    Permission {
        label: text("Réseau", "Network"),
        detail: text("Internet et le réseau local", "Internet and the local network"),
        key: "shared",
        value: "network",
    },
    Permission {
        label: text("Dossier personnel", "Home folder"),
        detail: text("Lire et modifier tous vos fichiers", "Read and change all your files"),
        key: "filesystems",
        value: "home",
    },
    Permission {
        label: text("Tous les fichiers du système", "All system files"),
        detail: text(
            "Y compris les disques et clés USB branchés",
            "Including connected disks and USB keys"
        ),
        key: "filesystems",
        value: "host",
    },
    Permission {
        label: text("Périphériques", "Devices"),
        detail: text("Webcam, manettes, clés de sécurité…", "Webcam, game controllers, security keys…"),
        key: "devices",
        value: "all",
    },
    Permission {
        label: text("Son et micro", "Sound and microphone"),
        detail: text("Lire du son et enregistrer le micro", "Play sound and record the microphone"),
        key: "sockets",
        value: "pulseaudio",
    },
];

/// Une application installee et l'etat de ses permissions.
#[derive(Clone, Debug, PartialEq)]
pub struct AppPerms {
    pub id: String,
    pub name: String,
    /// Une case par entree de PERMISSIONS: accordee (effective) ou non.
    pub granted: Vec<bool>,
    /// Vrai si l'utilisateur a des surcharges pour cette application
    /// (« Reinitialiser » n'est propose qu'alors).
    pub overridden: bool,
}

/// Valeurs d'une cle de la section [Context] d'un fichier de cles Flatpak
/// (`shared=network;ipc;`), dans l'ordre.
fn context_values(keyfile: &str, key: &str) -> Vec<String> {
    let mut in_context = false;
    let mut out = Vec::new();
    for line in keyfile.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_context = line == "[Context]";
            continue;
        }
        if !in_context {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                out.extend(v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from));
            }
        }
    }
    out
}

/// La valeur designe-t-elle cette permission? Les systemes de fichiers
/// portent un mode (« home:ro »): une lecture seule reste un acces.
fn same(value: &str, wanted: &str, key: &str) -> bool {
    if key == "filesystems" {
        value.split(':').next() == Some(wanted)
    } else {
        value == wanted
    }
}

/// Etat effectif d'une permission: celle de l'application, puis chaque
/// couche de surcharges dans l'ordre (« !valeur » retire, « valeur » ajoute).
fn effective(perm: &Permission, base: &str, overrides: &[&str]) -> bool {
    let mut on = context_values(base, perm.key).iter().any(|v| same(v, perm.value, perm.key));
    for layer in overrides {
        for v in context_values(layer, perm.key) {
            if let Some(neg) = v.strip_prefix('!') {
                if same(neg, perm.value, perm.key) {
                    on = false;
                }
            } else if same(&v, perm.value, perm.key) {
                on = true;
            }
        }
    }
    on
}

/// Etat complet d'une application, a partir de ses metadonnees et des
/// surcharges systeme puis utilisateur.
fn app_perms(id: &str, name: &str, base: &str, system: &str, user: &str) -> AppPerms {
    AppPerms {
        id: id.to_string(),
        name: if name.trim().is_empty() { id.to_string() } else { name.trim().to_string() },
        granted: PERMISSIONS.iter().map(|p| effective(p, base, &[system, user])).collect(),
        overridden: user.lines().any(|l| l.contains('=') && !l.trim_start().starts_with('#')),
    }
}

/// Meme regle que les identifiants d'applications ailleurs dans le centre:
/// jamais de tiret initial (il serait lu comme une option de flatpak).
fn safe_id(id: &str) -> bool {
    id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id.len() <= 255
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Applications Flatpak installees (systeme et utilisateur), avec leurs
/// permissions. Une application n'apparait qu'une fois, meme installee aux
/// deux endroits.
pub fn list() -> Result<Vec<AppPerms>, String> {
    let out = run("flatpak", &["list", "--app", "--columns=application,name"]);
    if !out.ok {
        return Err(if out.stderr.trim().is_empty() {
            t!(
                "lecture des applications Flatpak impossible",
                "the Flatpak applications could not be read"
            ).into()
        } else {
            out.stderr.trim().to_string()
        });
    }
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for line in out.stdout.lines() {
        let mut cols = line.split('\t');
        let id = cols.next().unwrap_or("").trim();
        let name = cols.next().unwrap_or("");
        if !safe_id(id) || !seen.insert(id.to_string()) {
            continue;
        }
        let base = run("flatpak", &["info", "--show-permissions", id]).stdout;
        let system = run("flatpak", &["override", "--show", id]).stdout;
        let user = run("flatpak", &["override", "--user", "--show", id]).stdout;
        apps.push(app_perms(id, name, &base, &system, &user));
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
}

/// Option de `flatpak override` qui accorde ou retire une permission.
fn override_flag(perm: &Permission, allow: bool) -> String {
    let opt = match (perm.key, allow) {
        ("shared", true) => "--share",
        ("shared", false) => "--unshare",
        ("filesystems", true) => "--filesystem",
        ("filesystems", false) => "--nofilesystem",
        ("devices", true) => "--device",
        ("devices", false) => "--nodevice",
        ("sockets", true) => "--socket",
        (_, _) => "--nosocket",
    };
    format!("{opt}={}", perm.value)
}

/// Accorde ou retire une permission, pour cet utilisateur seulement.
pub fn set(app_id: &str, perm: usize, allow: bool) -> ActionResult {
    let Some(p) = PERMISSIONS.get(perm) else {
        return ActionResult::err(t!("permission inconnue", "unknown permission"));
    };
    if !safe_id(app_id) {
        return ActionResult::err(t!(
            "identifiant d'application invalide",
            "invalid application identifier"
        ));
    }
    let flag = override_flag(p, allow);
    let out = run("flatpak", &["override", "--user", &flag, app_id]);
    if out.ok {
        ActionResult::ok(format!(
            "{}: {} {}",
            app_id,
            p.label,
            if allow { t!("autorisé", "allowed") } else { t!("retiré", "removed") }
        ))
    } else {
        ActionResult::err(out.stderr.trim().to_string())
    }
}

/// Retire toutes les surcharges de l'utilisateur: l'application retrouve les
/// permissions que ses auteurs ont declarees.
pub fn reset(app_id: &str) -> ActionResult {
    if !safe_id(app_id) {
        return ActionResult::err(t!(
            "identifiant d'application invalide",
            "invalid application identifier"
        ));
    }
    let out = run("flatpak", &["override", "--user", "--reset", app_id]);
    if out.ok {
        ActionResult::ok(tf!(
            "{app_id}: permissions d'origine rétablies",
            "{app_id}: original permissions restored"
        ))
    } else {
        ActionResult::err(out.stderr.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX: &str = "[Context]\n\
        shared=network;ipc;\n\
        sockets=x11;wayland;pulseaudio;pcsc;cups;\n\
        devices=all;\n\
        filesystems=xdg-download;/run/.heim_org.h5l.kcm-socket;\n\
        \n\
        [Session Bus Policy]\n\
        org.freedesktop.FileManager1=talk\n";

    fn idx(label: &str) -> usize {
        PERMISSIONS.iter().position(|p| p.label.get() == label).unwrap()
    }

    #[test]
    fn reads_the_permissions_the_application_declares() {
        let a = app_perms("org.mozilla.firefox", "Firefox", FIREFOX, "", "");
        assert!(a.granted[idx("Réseau")]);
        assert!(a.granted[idx("Son et micro")]);
        assert!(a.granted[idx("Périphériques")]);
        assert!(!a.granted[idx("Dossier personnel")]);
        assert!(!a.granted[idx("Tous les fichiers du système")]);
        assert!(!a.overridden);
    }

    #[test]
    fn user_overrides_win_over_system_ones_and_the_application() {
        let system = "[Context]\nfilesystems=home:ro;\n";
        let user = "[Context]\nshared=!network;\nfilesystems=!home;\n";
        let a = app_perms("org.mozilla.firefox", "Firefox", FIREFOX, system, user);
        assert!(!a.granted[idx("Réseau")], "retire par l'utilisateur");
        assert!(!a.granted[idx("Dossier personnel")], "ajoute par le systeme, retire par l'utilisateur");
        assert!(a.overridden);
        // Sans la couche utilisateur, l'ajout du systeme (meme en lecture
        // seule) compte.
        let b = app_perms("org.mozilla.firefox", "Firefox", FIREFOX, system, "");
        assert!(b.granted[idx("Dossier personnel")]);
        assert!(!b.overridden);
    }

    #[test]
    fn other_sections_and_similar_values_are_not_confused() {
        let base = "[Session Bus Policy]\nshared=network;\n[Context]\nfilesystems=home/Documents;xdg-home;\n";
        let a = app_perms("x.y", "", base, "", "");
        assert!(!a.granted[idx("Réseau")], "shared hors de [Context]");
        assert!(!a.granted[idx("Dossier personnel")], "home/Documents n'est pas home");
        assert_eq!(a.name, "x.y", "sans nom, l'identifiant");
    }

    #[test]
    fn override_flags_are_those_of_flatpak() {
        let flags: Vec<String> = PERMISSIONS
            .iter()
            .flat_map(|p| [override_flag(p, true), override_flag(p, false)])
            .collect();
        assert_eq!(
            flags,
            vec![
                "--share=network", "--unshare=network",
                "--filesystem=home", "--nofilesystem=home",
                "--filesystem=host", "--nofilesystem=host",
                "--device=all", "--nodevice=all",
                "--socket=pulseaudio", "--nosocket=pulseaudio",
            ]
        );
    }

    #[test]
    fn unsafe_ids_never_reach_flatpak() {
        assert!(!safe_id("--system"));
        assert!(!safe_id("org.x;rm"));
        assert!(!safe_id(""));
        assert!(safe_id("org.mozilla.firefox"));
        assert!(!set("--user", 0, true).ok);
        assert!(!reset("-x").ok);
        assert!(!set("org.mozilla.firefox", 99, true).ok);
    }
}
