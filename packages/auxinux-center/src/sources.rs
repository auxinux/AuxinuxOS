//! Section SOURCES: depots APT (activer/desactiver/ajouter/retirer), depots
//! connus (orientes vie privee/liberte), remotes Flatpak (activer/desactiver),
//! et politique APT maison (`auxi set apt=`).
//!
//! Securite: toute ecriture sous /etc passe par `pkexec` (agent polkit). Les
//! cles sont installees sous /etc/apt/keyrings avec `Signed-By` (jamais
//! apt-key). Les depots systeme (auxinux*) sont proteges contre la
//! suppression. Le depot de Brave ne l'est pas: depuis la 0.7.0, il n'existe
//! que si l'on a choisi Brave Origin dans l'assistant (qui l'ecrit), et le
//! retirer reste un choix de la personne.

use std::fs;
use std::path::Path;

use crate::model::{ActionResult, AptSource, FlatpakRemote, SourcePreset};
use crate::util::{run, run_pkexec};

const SOURCES_DIR: &str = "/etc/apt/sources.list.d";

/// Assistant privilegie. Tout ce qui s'execute en root vit dans ce fichier,
/// appartenant a root, avec sa propre action polkit: l'invite
/// d'authentification annonce « ajouter une source de logiciels » au lieu de
/// « executer bash », et plus aucun script n'est depose dans un repertoire
/// temporaire partage avant d'etre execute avec les privileges.
const SOURCE_HELPER: &str = "/usr/libexec/auxinux/auxinux-source-helper";

fn pretty_name(file: &str) -> String {
    file.trim_end_matches(".disabled")
        .trim_end_matches(".sources")
        .trim_end_matches(".list")
        .replace(['-', '_'], " ")
}

fn is_protected(base: &str) -> bool {
    base.to_ascii_lowercase().starts_with("auxinux")
}

/// Noms qu'un depot personnalise ne peut pas prendre: il ecraserait une source
/// du systeme ou la cle d'un depot connu. Meme liste que l'assistant
/// privilegie (`reserved_name`), qui fait foi: ici, le refus est seulement
/// immediat et lisible.
fn is_reserved_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("auxinux")
        || n.starts_with("debian")
        || matches!(n.as_str(), "virtua" | "brave-browser-release" | "vscode" | "docker" | "mozilla" | "mullvad" | "signal")
}

/// Nom de fichier de /etc/apt/sources.list.d transmis a l'assistant
/// privilegie (qui le revalide): un nom seul, jamais un chemin ni une option.
fn is_safe_source_file(file: &str) -> bool {
    let base = file.trim_end_matches(".disabled");
    !file.is_empty()
        && file.len() <= 150
        && !file.contains("..")
        && file.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && (base.ends_with(".list") || base.ends_with(".sources"))
}

const DEB822_KEYS: [&str; 7] = [
    "Types:",
    "URIs:",
    "Suites:",
    "Components:",
    "Architectures:",
    "Signed-By:",
    "Enabled:",
];

/// Un champ par ligne.
///
/// Le champ du centre tient sur UNE ligne, et son exemple separe les champs
/// par « / »: « Types: deb / URIs: https://… / Suites: trixie ». Ecrit tel
/// quel, apt lisait un type « deb / URIs: … », refusait TOUTES les sources et
/// plus aucune mise a jour ne passait (audit du 2026-12-18, reproduit avec
/// apt 3.0). Chaque nom de champ qui n'est pas en debut de ligne en commence
/// une; le separateur qui le precede (/ | ; ,) est retire.
pub fn normalize_sources_body(body: &str) -> String {
    let mut out = String::new();
    for raw in body.lines() {
        let mut rest = raw.trim();
        while !rest.is_empty() {
            // Prochain nom de champ APRES le debut, precede d'un blanc.
            let next = DEB822_KEYS
                .iter()
                .filter_map(|k| {
                    rest.match_indices(k)
                        .map(|(i, _)| i)
                        .find(|&i| i > 0 && rest[..i].ends_with(char::is_whitespace))
                })
                .min();
            let (line, tail) = match next {
                Some(i) => rest.split_at(i),
                None => (rest, ""),
            };
            let mut line = line.trim();
            if next.is_some() {
                // Le separateur tape AVANT le champ suivant: un mot fait
                // seulement de / | ; , -- ou un ; , | colle a la valeur. Une
                // barre qui termine une valeur (URL, suite « ./ ») reste.
                if let Some((head, last)) = line.rsplit_once(char::is_whitespace) {
                    if last.chars().all(|c| matches!(c, '/' | '|' | ';' | ',')) {
                        line = head.trim_end();
                    }
                }
                line = line.trim_end_matches(['|', ';', ',']).trim_end();
            }
            if !line.is_empty() {
                out.push_str(line);
                out.push('\n');
            }
            rest = tail;
        }
    }
    out
}

/// A GPG key URL is only ever fetched, in root context, by the preset/custom
/// source scripts. Restrict it to a plain https URL over a conservative
/// character set so it can never break out of the `curl "<url>"` argument.
fn is_safe_key_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    !rest.is_empty()
        && rest.len() <= 512
        && rest.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/' | '~' | '%' | '?' | '=' | '&' | '+' | ':' | '@')
        })
}

/// A deb822 sources body is written verbatim into a file in root context.
/// Reject control characters and any line that could terminate the heredoc
/// the writer script uses. Only the small set of deb822
/// fields AuxiNuxOS understands is allowed.
fn is_safe_sources_body(body: &str) -> bool {
    if body.is_empty() || body.len() > 4096 {
        return false;
    }
    let allowed_keys = DEB822_KEYS;
    // Types, URIs et Suites sont obligatoires (l'assistant verifie aussi les
    // valeurs).
    for needed in ["Types:", "URIs:", "Suites:"] {
        if !body.lines().any(|l| l.trim_start().starts_with(needed)) {
            return false;
        }
    }
    for raw in body.lines() {
        let line = raw.trim_end();
        if line.is_empty() {
            continue;
        }
        if line.chars().any(|c| c.is_control() && c != '\t') {
            return false;
        }
        // Would terminate the writer's heredoc.
        if line.trim() == "AUXIEOF" {
            return false;
        }
        if !allowed_keys.iter().any(|k| line.starts_with(k)) {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Depots APT
// ---------------------------------------------------------------------------

pub fn list_apt_sources() -> Vec<AptSource> {
    let mut out: Vec<AptSource> = Vec::new();
    if let Ok(entries) = fs::read_dir(SOURCES_DIR) {
        for e in entries.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            let (kind, enabled) = if fname.ends_with(".sources") {
                ("deb822", deb822_enabled(&e.path()))
            } else if fname.ends_with(".sources.disabled") {
                ("deb822", false)
            } else if fname.ends_with(".list") {
                ("list", true)
            } else if fname.ends_with(".list.disabled") {
                ("list", false)
            } else {
                continue;
            };
            let base = fname.trim_end_matches(".disabled");
            out.push(AptSource {
                name: pretty_name(&fname),
                removable: !is_protected(base),
                file: fname,
                kind: kind.into(),
                enabled,
            });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn deb822_enabled(path: &Path) -> bool {
    match fs::read_to_string(path) {
        Ok(c) => !c
            .lines()
            .any(|l| l.trim().to_lowercase().replace(' ', "") == "enabled:no"),
        Err(_) => true,
    }
}

/// Source des noyaux en essai. Son interrupteur passe par `auxi kernel dev`
/// (voir kernel.rs) et non par un simple renommage: l'operation est suivie en
/// direct, et un echec du rafraichissement des index est montre au lieu d'etre
/// ignore.
pub fn is_kernel_dev_source(file: &str) -> bool {
    file.trim_end_matches(".disabled") == "auxinuxos-kernel-dev.sources"
}

pub fn set_apt_source_enabled(file: &str, enabled: bool) -> ActionResult {
    if file.contains('/') || file.contains("..") {
        return ActionResult::err(t!("nom de fichier invalide", "invalid file name"));
    }
    if !is_safe_source_file(file) {
        return ActionResult::err(t!("nom de fichier invalide", "invalid file name"));
    }
    // L'assistant privilegie renomme (ou remet « Enabled: yes ») et rafraichit
    // les listes: une seule authentification, sous l'action « sources de
    // logiciels », et le controle du nom est fait cote root.
    let out = run_pkexec(&[SOURCE_HELPER, if enabled { "enable" } else { "disable" }, file]);
    if out.ok {
        ActionResult::ok(if enabled { t!(
            "Dépôt activé",
            "Repository enabled"
        ) } else { t!("Dépôt désactivé", "Repository disabled") })
    } else {
        ActionResult::err(helper_error(&out.stderr))
    }
}

pub fn remove_apt_source(file: &str) -> ActionResult {
    if file.contains('/') || file.contains("..") {
        return ActionResult::err(t!("nom de fichier invalide", "invalid file name"));
    }
    let base = file.trim_end_matches(".disabled");
    if is_protected(base) {
        return ActionResult::err(t!(
            "Dépôt système protégé (non supprimable)",
            "System repository protected (cannot be removed)"
        ));
    }
    if !is_safe_source_file(file) {
        return ActionResult::err(t!("nom de fichier invalide", "invalid file name"));
    }
    let present = [format!("{SOURCES_DIR}/{base}"), format!("{SOURCES_DIR}/{base}.disabled")]
        .iter()
        .any(|f| Path::new(f).exists());
    if !present {
        return ActionResult::ok(t!("rien à retirer", "nothing to remove"));
    }
    // L'assistant retire aussi la cle du depot et son condensat epingle.
    let out = run_pkexec(&[SOURCE_HELPER, "remove", file]);
    if out.ok {
        ActionResult::ok(t!("Dépôt retiré", "Repository removed"))
    } else {
        ActionResult::err(helper_error(&out.stderr))
    }
}

// ---------------------------------------------------------------------------
// Depots connus (presets)
// ---------------------------------------------------------------------------

struct PresetDef {
    name: &'static str,
    desc: &'static str,
}

/// Libelles seuls. L'URL de la cle et le corps deb822 de chaque depot connu
/// sont definis DANS l'assistant privilegie: le centre ne transmet qu'un
/// identifiant, et ne peut donc pas faire telecharger une cle arbitraire en
/// root, meme si son propre code etait detourne.
fn preset_defs() -> Vec<(&'static str, PresetDef)> {
    vec![
        ("vscode", PresetDef {
            name: "Visual Studio Code",
            desc: t!(
                "Éditeur de code Microsoft, très populaire.",
                "Microsoft's code editor, very popular."
            ),
        }),
        ("docker", PresetDef {
            name: "Docker CE",
            desc: t!(
                "Moteur de conteneurs Docker (dépôt officiel).",
                "Docker container engine (official repository)."
            ),
        }),
        ("mozilla", PresetDef {
            name: "Mozilla Firefox",
            desc: t!(
                "Firefox officiel par Mozilla, mises à jour rapides.",
                "Official Firefox by Mozilla, fast updates."
            ),
        }),
        ("mullvad", PresetDef {
            name: "Mullvad VPN",
            desc: t!(
                "VPN axé vie privée, sans journaux, paiement anonyme possible.",
                "Privacy-focused VPN, no logs, anonymous payment possible."
            ),
        }),
        ("signal", PresetDef {
            name: "Signal Desktop",
            desc: t!(
                "Messagerie chiffrée de bout en bout, orientée vie privée.",
                "End-to-end encrypted messaging, privacy-focused."
            ),
        }),
    ]
}

pub fn list_source_presets() -> Vec<SourcePreset> {
    let mut out = Vec::new();
    for (id, d) in preset_defs() {
        let installed = Path::new(&format!("{SOURCES_DIR}/{id}.sources")).exists()
            || Path::new(&format!("{SOURCES_DIR}/{id}.sources.disabled")).exists();
        out.push(SourcePreset {
            id: id.to_string(),
            name: d.name.into(),
            description: d.desc.into(),
            installed,
        });
    }
    out
}

pub fn add_source_preset(preset: &str) -> ActionResult {
    let Some((id, d)) = preset_defs().into_iter().find(|(id, _)| *id == preset) else {
        return ActionResult::err(tf!("preset inconnu: {preset}", "unknown preset: {preset}"));
    };
    let out = run_pkexec(&[SOURCE_HELPER, "preset", id]);
    if out.ok {
        ActionResult::ok(tf!("Dépôt '{}' ajouté", "Repository '{}' added", d.name))
    } else {
        ActionResult::err(helper_error(&out.stderr))
    }
}

/// Message d'echec de l'assistant, ramene a sa derniere ligne utile: la sortie
/// de pkexec ajoute des lignes de refus d'autorisation qui noient la cause.
fn helper_error(stderr: &str) -> String {
    let msg = stderr
        .lines()
        .filter(|l| !l.trim().is_empty())
        .last()
        .unwrap_or("")
        .trim()
        .to_string();
    if msg.is_empty() {
        t!(
            "Ajout du dépôt impossible (authentification refusée ?)",
            "The repository could not be added (authentication refused?)"
        ).into()
    } else {
        msg
    }
}

pub fn add_custom_apt_source(name: &str, sources_body: &str, key_url: &str) -> ActionResult {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    if safe.is_empty() || safe.len() > 64 {
        return ActionResult::err(t!("nom invalide", "invalid name"));
    }
    if is_reserved_name(&safe) {
        return ActionResult::err(tf!(
            "« {safe} » est un nom réservé au système: choisissez-en un autre",
            "“{safe}” is a name reserved for the system: choose another one"
        ));
    }
    // Un champ par ligne, quelle que soit la facon dont il a ete tape.
    let normalized = normalize_sources_body(sources_body);
    let sources_body = normalized.as_str();
    // Pre-validation cote interface pour rendre l'erreur immediate et lisible.
    // Le controle qui FAIT FOI est celui de l'assistant privilegie: c'est lui
    // qui s'execute en root.
    if !is_safe_sources_body(sources_body) {
        return ActionResult::err(
            t!(
                "corps de dépôt invalide: Types, URIs et Suites sont obligatoires (champs \
                 deb822, sans caractère spécial)",
                "invalid repository body: Types, URIs and Suites are required (deb822 fields, no \
                 special character)"
            ),
        );
    }
    let key_trimmed = key_url.trim();
    if !key_trimmed.is_empty() && !is_safe_key_url(key_trimmed) {
        return ActionResult::err(t!(
            "URL de clé invalide (https:// requis)",
            "invalid key URL (https:// required)"
        ));
    }

    // argv, jamais un script: ni le corps ni l'URL ne sont interpretes par un
    // shell a un quelconque moment.
    let out = run_pkexec(&[SOURCE_HELPER, "custom", &safe, key_trimmed, sources_body]);
    if out.ok {
        ActionResult::ok(tf!("Dépôt '{safe}' ajouté", "Repository '{safe}' added"))
    } else {
        ActionResult::err(helper_error(&out.stderr))
    }
}

// ---------------------------------------------------------------------------
// Remotes Flatpak
// ---------------------------------------------------------------------------

pub fn list_flatpak_remotes() -> Vec<FlatpakRemote> {
    let out = run(
        "flatpak",
        &["remotes", "--show-disabled", "--columns=name,url,options"],
    );
    let mut remotes: Vec<FlatpakRemote> = Vec::new();
    if out.ok {
        for line in out.stdout.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            let name = cols.first().copied().unwrap_or("").trim().to_string();
            if name.is_empty() {
                continue;
            }
            let options = cols.get(2).copied().unwrap_or("");
            let enabled = !options.split(',').any(|o| o.trim() == "disabled");
            remotes.push(FlatpakRemote {
                name,
                url: cols.get(1).copied().unwrap_or("").trim().to_string(),
                enabled,
            });
        }
    }
    remotes
}

/// Un nom de remote transmis en argument a `flatpak`, en root pour ceux du
/// systeme: jamais une option.
fn is_safe_remote_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

/// Le remote appartient-il a l'installation du SYSTEME ? (`flatpak remotes`
/// liste aussi ceux de l'installation de l'utilisateur.)
fn is_system_remote(name: &str) -> bool {
    run("flatpak", &["remotes", "--system", "--show-disabled", "--columns=name"])
        .stdout
        .lines()
        .any(|l| l.trim() == name)
}

pub fn set_flatpak_remote_enabled(name: &str, enabled: bool) -> ActionResult {
    if !is_safe_remote_name(name) {
        return ActionResult::err(t!("nom de remote invalide", "invalid remote name"));
    }
    let flag = if enabled { "--enable" } else { "--disable" };
    // Un remote de l'installation de l'utilisateur (flatpak --user) se regle
    // sans privilege, et dans SON installation: en root, `remote-modify`
    // visait celle du systeme et echouait (« remote introuvable »), ou
    // reglait un remote homonyme qui n'etait pas celui affiche.
    let out = if is_system_remote(name) {
        run_pkexec(&["flatpak", "remote-modify", "--system", flag, name])
    } else {
        run("flatpak", &["remote-modify", "--user", flag, name])
    };
    if out.ok {
        ActionResult::ok(t!("Remote mis à jour", "Remote updated"))
    } else {
        ActionResult::err(out.stderr)
    }
}

// ---------------------------------------------------------------------------
// Politique APT maison (auxi)
// ---------------------------------------------------------------------------

/// Vrai quand APT direct est reactive (`auxi set apt=true`).
pub fn apt_wrapper_enabled() -> bool {
    fs::read_to_string("/etc/auxinux/apt.conf")
        .map(|c| c.lines().any(|l| l.trim() == "APT_ENABLED=1"))
        .unwrap_or(false)
}

pub fn set_apt_wrapper(enabled: bool) -> ActionResult {
    let val = if enabled { "apt=true" } else { "apt=false" };
    let out = run_pkexec(&["auxi", "set", val]);
    if out.ok {
        ActionResult::ok(t!("Politique APT mise à jour", "APT policy updated"))
    } else {
        ActionResult::err(out.stderr)
    }
}

/// Vrai quand l'installation d'APPLICATIONS en DEB est activee
/// (`auxi set deb=true`). Sans elle, le centre n'affiche que Flatpak.
pub fn deb_apps_enabled() -> bool {
    deb_apps_in(&fs::read_to_string("/etc/auxinux/apps.conf").unwrap_or_default())
}

fn deb_apps_in(conf: &str) -> bool {
    conf.lines().any(|l| l.trim() == "DEB_APPS=1")
}

pub fn set_deb_apps(enabled: bool) -> ActionResult {
    let val = if enabled { "deb=true" } else { "deb=false" };
    let out = run_pkexec(&["auxi", "set", val]);
    if out.ok {
        ActionResult::ok(if enabled {
            t!(
                "Installation DEB activée (Flatpak reste prioritaire)",
                "DEB installation enabled (Flatpak still comes first)"
            )
        } else {
            t!(
                "Installation DEB désactivée: Flatpak seulement",
                "DEB installation disabled: Flatpak only"
            )
        })
    } else {
        ActionResult::err(out.stderr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_dev_source_is_recognized_in_both_states() {
        assert!(is_kernel_dev_source("auxinuxos-kernel-dev.sources"));
        assert!(is_kernel_dev_source("auxinuxos-kernel-dev.sources.disabled"));
        assert!(!is_kernel_dev_source("auxinuxos-kernel.list"));
        assert!(!is_kernel_dev_source("auxinux-apps.sources"));
    }

    #[test]
    fn deb_apps_needs_the_explicit_line() {
        assert!(deb_apps_in("DEB_APPS=1\n"));
        assert!(!deb_apps_in("DEB_APPS=0\n"));
        assert!(!deb_apps_in(""), "fichier absent: Flatpak seulement");
        assert!(!deb_apps_in("#DEB_APPS=1\n"));
    }

    #[test]
    fn key_urls_must_be_https_and_shell_safe() {
        assert!(is_safe_key_url("https://packages.microsoft.com/keys/microsoft.asc"));
        assert!(!is_safe_key_url("http://example.tld/key.asc"));
        assert!(!is_safe_key_url("https://example.tld/$(id).asc"));
        assert!(!is_safe_key_url("https://example.tld/`id`"));
        assert!(!is_safe_key_url("https://example.tld/a\";id;\""));
        assert!(!is_safe_key_url("file:///etc/shadow"));
        assert!(!is_safe_key_url(""));
    }

    #[test]
    fn sources_body_accepts_only_known_deb822_fields() {
        let good = "Types: deb\nURIs: https://example.tld\nSuites: trixie\nComponents: main\n";
        assert!(is_safe_sources_body(good));
        assert!(!is_safe_sources_body("Types: deb\nrm -rf /\n"));
        assert!(!is_safe_sources_body("Types: deb\nAUXIEOF\n"));
        assert!(!is_safe_sources_body(""));
        assert!(!is_safe_sources_body(&"Types: deb\n".repeat(1000)));
    }

    /// Audit du 2026-12-18: l'exemple affiche par le centre, tape tel quel,
    /// rendait apt inutilisable.
    #[test]
    fn a_one_line_body_becomes_one_field_per_line() {
        let typed = "Types: deb / URIs: https://repo.example.net/debian / Suites: trixie / Components: main";
        let body = normalize_sources_body(typed);
        assert_eq!(
            body,
            "Types: deb\nURIs: https://repo.example.net/debian\nSuites: trixie\nComponents: main\n"
        );
        assert!(is_safe_sources_body(&body));
        // Sans separateur, avec d'autres separateurs, deja sur plusieurs lignes.
        assert_eq!(
            normalize_sources_body("Types: deb URIs: https://a.example.net/x | Suites: trixie; Components: main contrib"),
            "Types: deb\nURIs: https://a.example.net/x\nSuites: trixie\nComponents: main contrib\n"
        );
        let multi = "Types: deb\nURIs: https://a.example.net\nSuites: ./\n";
        assert_eq!(normalize_sources_body(multi), multi, "une suite « ./ » garde sa barre");
        assert_eq!(
            normalize_sources_body("Types: deb / URIs: https://a.example.net/x/ / Suites: ./"),
            "Types: deb\nURIs: https://a.example.net/x/\nSuites: ./\n",
            "la barre d'une URL ou d'une suite n'est pas un separateur"
        );
        // Un corps incomplet est refuse avant tout appel privilegie.
        assert!(!is_safe_sources_body("Types: deb\nURIs: https://a.example.net\n"));
        assert!(!is_safe_sources_body("Types: deb / URIs: https://a.example.net / Suites: trixie"));
    }

    #[test]
    fn reserved_names_and_unsafe_file_names_are_refused_before_pkexec() {
        for name in ["auxinux-debian", "AuxiNux-apps", "debian", "virtua", "docker", "brave-browser-release"] {
            assert!(is_reserved_name(name), "{name}");
            assert!(!add_custom_apt_source(name, "Types: deb\nURIs: https://a.example.net\nSuites: x\n", "").ok);
        }
        assert!(!is_reserved_name("mon-depot"));
        assert!(is_safe_source_file("docker.sources"));
        assert!(is_safe_source_file("netbird.list.disabled"));
        for file in ["", "-rf.list", ".cache.sources", "a/b.list", "x..list", "notes.txt", "a b.list"] {
            assert!(!is_safe_source_file(file), "{file}");
            assert!(!set_apt_source_enabled(file, true).ok, "{file}");
        }
        assert!(!is_safe_remote_name("--system"));
        assert!(!is_safe_remote_name(""));
        assert!(is_safe_remote_name("flathub-beta"));
        assert!(!set_flatpak_remote_enabled("--help", true).ok);
    }

    #[test]
    fn privileged_programs_are_always_absolute_paths() {
        use crate::util::{pkexec_args, root_program};
        assert_eq!(root_program("auxi"), Some("/usr/bin/auxi"));
        assert_eq!(root_program("/usr/libexec/auxinux/auxinux-source-helper"), Some("/usr/libexec/auxinux/auxinux-source-helper"));
        assert_eq!(root_program("mv"), None, "un nom nu inconnu serait cherche dans le PATH de la session");
        assert_eq!(pkexec_args(&["auxi", "set", "apt=true"]).unwrap(), vec!["/usr/bin/auxi", "set", "apt=true"]);
        assert!(pkexec_args(&["rm", "-f", "/etc/x"]).is_err());
        assert!(pkexec_args(&[]).is_err());
    }

    #[test]
    fn unknown_preset_is_refused_without_calling_the_helper() {
        let result = add_source_preset("../../etc/passwd");
        assert!(!result.ok);
        assert!(result.message.contains("preset inconnu"));
    }

    #[test]
    fn protected_system_sources_cannot_be_removed() {
        assert!(is_protected("auxinuxos-kernel.list"));
        assert!(!is_protected("brave-browser-release.sources"));
        assert!(!is_protected("docker.sources"));

        let result = remove_apt_source("auxinuxos-kernel.list");
        assert!(!result.ok);

        // Traversee de chemin refusee avant tout appel privilegie.
        assert!(!remove_apt_source("../../etc/passwd").ok);
        assert!(!set_apt_source_enabled("../../etc/passwd", false).ok);
    }
}
