//! Section APPS: recherche, fiche detaillee, installation, desinstallation,
//! mise a jour.
//!
//! Priorite de source: Flathub d'abord. Si une application existe sur Flathub
//! ET en DEB, la source par defaut est Flathub mais l'utilisateur peut basculer
//! sur AuxiNux (DEB). Si elle n'existe PAS sur Flathub mais est disponible en
//! DEB, elle est affichee avec la source AuxiNux (DEB).
//!
//! Les metadonnees riches de la fiche (icone HD, captures, description) viennent
//! de l'API publique Flathub v2; les icones des tuiles viennent du cache
//! AppStream local de Flatpak (rapide, hors-ligne).

use serde_json::Value;

use crate::model::{
    ActionResult, AppDetails, AppEntry, AppStatus, SOURCE_DEB, SOURCE_FLATHUB,
};
use crate::progress;
use crate::util::run;

const MAX_DEB_RESULTS: usize = 60;

/// identifiers reach `pkexec auxi/apt-get/flatpak <id>` as argv. argv
/// means no shell injection, but an id starting with `-` would be read as an
/// apt/flatpak option. Accept only a plain package name or Flatpak app-id
/// and never a leading dash.
///
/// Un paquet DEB peut porter son architecture (« liblzma5:i386 », tel que le
/// liste la simulation d'apt): sans elle, la mise a jour d'un paquet i386
/// (Wine, Steam) etait refusee comme « identifiant invalide ».
fn is_safe_app_id(id: &str) -> bool {
    let (name, arch) = match id.split_once(':') {
        Some((n, a)) => (n, Some(a)),
        None => (id, None),
    };
    !name.is_empty()
        && id.len() <= 255
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
        && arch.is_none_or(|a| {
            !a.is_empty() && a.len() <= 16 && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// Colonnes d'une ligne de `flatpak ... --columns=application,...`, ou `None`
/// si la ligne n'est pas une application. Sans resultat, `flatpak search`
/// ecrit « No matches found » (traduit selon la langue) sur la sortie
/// standard, avec un code de retour nul: cette phrase s'affichait comme une
/// application, avec son bouton « Installer ».
fn flatpak_row(line: &str) -> Option<Vec<&str>> {
    if !line.contains('\t') {
        return None;
    }
    let cols: Vec<&str> = line.split('\t').map(str::trim).collect();
    let id = cols[0];
    (id.contains('.') && is_safe_app_id(id)).then_some(cols)
}

/// `apt-cache`. Il n'est plus detourne par la politique APT -- c'est une
/// commande de LECTURE SEULE, la masquer ne protegeait rien. Le chemin de
/// diversion reste teste pour les systemes installes avant ce changement, dont
/// la diversion n'est annulee qu'a la mise a jour de l'image.
fn apt_cache_bin() -> &'static str {
    if std::path::Path::new("/usr/lib/auxinux/apt-real/apt-cache").exists() {
        "/usr/lib/auxinux/apt-real/apt-cache"
    } else {
        "apt-cache"
    }
}

/// Icone d'une app Flatpak depuis le cache AppStream local (hors-ligne).
fn flatpak_icon_path(id: &str) -> String {
    let arch = std::env::consts::ARCH; // "x86_64"
    for size in ["128x128", "64x64"] {
        let p = format!(
            "/var/lib/flatpak/appstream/flathub/{arch}/active/icons/{size}/{id}.png"
        );
        if std::path::Path::new(&p).exists() {
            return format!("file://{p}");
        }
    }
    String::new()
}

fn flatpak_matches_deb(app: &AppEntry, deb_name: &str) -> bool {
    let deb = deb_name.to_lowercase();
    let id = app.id.to_lowercase();
    let name = app.name.to_lowercase();
    // Le nom, ou le DERNIER segment de l'identifiant (org.videolan.VLC ->
    // vlc). Pas une simple fin de chaine: le paquet « code » se fondait dans
    // la fiche de org.gnome.Geocode, « shell » dans celle de n'importe quel
    // « ...Shell », et le bouton DEB de cette fiche installait autre chose.
    name == deb || id.rsplit('.').next().map(|s| s == deb).unwrap_or(false)
}

/// Ensembles des applications deja installees: identifiants Flatpak d'un cote,
/// noms de paquets DEB de l'autre.
///
/// DEUX appels de commande pour une liste entiere. Interroger `flatpak info`
/// et `dpkg-query` fiche par fiche aurait coute jusqu'a 120 processus pour un
/// seul ecran de resultats.
fn installed_index() -> (
    std::collections::HashSet<String>,
    std::collections::HashSet<String>,
) {
    let mut flatpaks = std::collections::HashSet::new();
    let fp = run("flatpak", &["list", "--app", "--columns=application"]);
    if fp.ok {
        for line in fp.stdout.lines() {
            let id = line.trim();
            if !id.is_empty() {
                flatpaks.insert(id.to_string());
            }
        }
    }

    let mut debs = std::collections::HashSet::new();
    let dpkg = run("dpkg-query", &["-W", "-f=${Package} ${Status}\n"]);
    if dpkg.ok {
        for line in dpkg.stdout.lines() {
            if !line.contains("install ok installed") {
                continue;
            }
            if let Some(name) = line.split_whitespace().next() {
                if !name.is_empty() {
                    debs.insert(name.to_string());
                }
            }
        }
    }

    (flatpaks, debs)
}

/// Renseigne l'etat d'installation de chaque fiche d'une liste.
fn mark_installed(entries: &mut [AppEntry]) {
    if entries.is_empty() {
        return;
    }
    let (flatpaks, debs) = installed_index();
    for entry in entries.iter_mut() {
        entry.installed_flathub =
            entry.has_source(SOURCE_FLATHUB) && flatpaks.contains(&entry.id);
        entry.installed_deb = entry.has_source(SOURCE_DEB)
            && entry
                .deb_name
                .as_deref()
                .map(|n| debs.contains(n))
                .unwrap_or(false);
    }
}

pub fn search(query: &str) -> Vec<AppEntry> {
    search_with(query, &mut |_| {})
}

/// `search`, en annoncant chaque etape a `on_stage`: la recherche Flathub peut
/// prendre de longues secondes (premiere lecture de l'AppStream), et sans
/// nouvelles l'utilisateur croyait la fenetre figee.
pub fn search_with(query: &str, on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    let query = query.trim();
    if query.len() < 2 {
        return Vec::new();
    }

    let mut entries: Vec<AppEntry> = Vec::new();

    // --- Flathub (prioritaire) ---
    on_stage("Recherche sur Flathub…");
    let fp = run(
        "flatpak",
        &["search", "--columns=application,name,description,version", "--", query],
    );
    if fp.ok {
        for line in fp.stdout.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Some(cols) = flatpak_row(line) else { continue };
            let id = cols[0];
            entries.push(AppEntry {
                id: id.to_string(),
                name: cols.get(1).copied().unwrap_or(id).trim().to_string(),
                summary: cols.get(2).copied().unwrap_or("").trim().to_string(),
                version: cols.get(3).copied().unwrap_or("").trim().to_string(),
                sources: vec![SOURCE_FLATHUB.into()],
                default_source: SOURCE_FLATHUB.into(),
                icon: flatpak_icon_path(id),
                deb_name: None,
                installed_flathub: false,
                installed_deb: false,
            });
        }
    }

    // --- DEB (apt-cache search) ---
    // "--": un terme commencant par un tiret etait lu comme une option par
    // apt-cache.
    on_stage("Recherche dans les paquets DEB d'AuxiNux…");
    let deb = run(apt_cache_bin(), &["search", "--", query]);
    if deb.ok {
        let mut added = 0usize;
        for line in deb.stdout.lines() {
            if added >= MAX_DEB_RESULTS {
                break;
            }
            let Some((name, desc)) = line.split_once(" - ") else { continue };
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            if let Some(e) = entries.iter_mut().find(|e| flatpak_matches_deb(e, name)) {
                if !e.has_source(SOURCE_DEB) {
                    e.sources.push(SOURCE_DEB.into());
                }
                // Sans cette ligne, basculer la fiche sur DEB enverrait
                // l'app-id Flatpak a apt-get.
                e.deb_name.get_or_insert_with(|| name.to_string());
                continue;
            }
            entries.push(AppEntry {
                id: name.to_string(),
                name: name.to_string(),
                summary: desc.trim().to_string(),
                version: String::new(),
                sources: vec![SOURCE_DEB.into()],
                default_source: SOURCE_DEB.into(),
                icon: String::new(),
                deb_name: Some(name.to_string()),
                installed_flathub: false,
                installed_deb: false,
            });
            added += 1;
        }
    }

    on_stage("Vérification des applications déjà installées…");
    mark_installed(&mut entries);
    entries
}

/// Selection d'applications mises en avant a l'ouverture (Flathub + DEB si disponible).
pub fn featured() -> Vec<AppEntry> {
    featured_with(&mut |_| {})
}

/// `featured`, en annoncant chaque etape a `on_stage`.
pub fn featured_with(on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    // (flatpak_id, nom, resume, paquet_deb_candidat)
    let curated: &[(&str, &str, &str, &str)] = &[
        ("org.videolan.VLC",          "VLC",        "Lecteur multimédia universel",              "vlc"),
        ("org.mozilla.firefox",        "Firefox",    "Navigateur web respectueux de la vie privée","firefox"),
        ("org.gimp.GIMP",              "GIMP",       "Retouche et édition d'images",              "gimp"),
        ("org.kde.krita",              "Krita",      "Peinture numérique et illustration",         "krita"),
        ("org.libreoffice.LibreOffice","LibreOffice","Suite bureautique complète",                  "libreoffice"),
        ("com.obsproject.Studio",      "OBS Studio", "Enregistrement et streaming vidéo",          "obs-studio"),
        ("org.blender.Blender",        "Blender",    "Création 3D, animation, rendu",              "blender"),
        ("org.kde.kdenlive",           "Kdenlive",   "Montage vidéo non linéaire",                 "kdenlive"),
        ("org.audacityteam.Audacity",  "Audacity",   "Édition audio multipiste",                   "audacity"),
        ("org.inkscape.Inkscape",      "Inkscape",   "Dessin vectoriel",                           "inkscape"),
        ("org.signal.Signal",          "Signal",     "Messagerie chiffrée, vie privée",            "signal-desktop"),
        ("org.telegram.desktop",       "Telegram",   "Messagerie rapide",                          "telegram-desktop"),
    ];

    // Verification des paquets DEB en un seul appel apt-cache.
    let deb_candidates: Vec<&str> = curated.iter().map(|(_, _, _, d)| *d).collect();
    let mut args = vec!["show", "--no-all-versions"];
    args.extend(deb_candidates.iter().copied());
    on_stage("Vérification des paquets DEB disponibles…");
    let deb_out = run(apt_cache_bin(), &args);
    let mut available_debs: std::collections::HashSet<String> = std::collections::HashSet::new();
    for line in deb_out.stdout.lines() {
        if let Some(rest) = line.strip_prefix("Package:") {
            available_debs.insert(rest.trim().to_string());
        }
    }

    let mut entries: Vec<AppEntry> = curated
        .iter()
        .map(|(id, name, summary, deb)| {
            let mut sources = vec![SOURCE_FLATHUB.into()];
            let mut deb_name = None;
            if available_debs.contains(*deb) {
                sources.push(SOURCE_DEB.into());
                deb_name = Some((*deb).to_string());
            }
            AppEntry {
                id: id.to_string(),
                name: name.to_string(),
                summary: summary.to_string(),
                version: String::new(),
                sources,
                default_source: SOURCE_FLATHUB.into(),
                icon: flatpak_icon_path(id),
                deb_name,
                installed_flathub: false,
                installed_deb: false,
            }
        })
        .collect();
    on_stage("Vérification des applications déjà installées…");
    mark_installed(&mut entries);
    entries
}

pub fn list_installed() -> Vec<AppEntry> {
    list_installed_with(&mut |_| {})
}

/// `list_installed`, en annoncant chaque etape a `on_stage`.
pub fn list_installed_with(on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    let mut entries: Vec<AppEntry> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    // --- Applications Flatpak ---
    on_stage("Lecture des applications Flatpak…");
    let fp = run(
        "flatpak",
        &["list", "--app", "--columns=application,name,version,origin"],
    );
    if fp.ok {
        for line in fp.stdout.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Some(cols) = flatpak_row(line) else { continue };
            let id = cols[0];
            let name = cols.get(1).copied().unwrap_or(id).trim().to_string();
            seen.insert(name.to_lowercase());
            entries.push(AppEntry {
                id: id.to_string(),
                name,
                summary: format!("Flatpak — origine: {}", cols.get(3).copied().unwrap_or("").trim()),
                version: cols.get(2).copied().unwrap_or("").trim().to_string(),
                sources: vec![SOURCE_FLATHUB.into()],
                default_source: SOURCE_FLATHUB.into(),
                icon: flatpak_icon_path(id),
                deb_name: None,
                installed_flathub: false,
                installed_deb: false,
            });
        }
    }

    // --- Applications DEB installees (entrees de menu .desktop) ---
    // On resout le NOM DE PAQUET de chaque .desktop (l'id du fichier, ex.
    // org.kde.kate, n'est pas le paquet "kate") pour que install/remove/status
    // fonctionnent ensuite.
    on_stage("Lecture des applications du système (DEB)…");
    let pkg_map = desktop_package_map();
    if let Ok(rd) = std::fs::read_dir("/usr/share/applications") {
        for f in rd.flatten() {
            let path = f.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            if let Some(app) = parse_desktop(&path, &pkg_map) {
                if seen.insert(app.name.to_lowercase()) {
                    entries.push(app);
                }
            }
        }
    }

    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    // Cette liste ne contient que des applications installees, par
    // construction: inutile de relancer l'inventaire.
    for entry in entries.iter_mut() {
        entry.installed_flathub = entry.has_source(SOURCE_FLATHUB);
        entry.installed_deb = entry.has_source(SOURCE_DEB);
    }
    entries
}

/// Construit une table {nom-de-fichier-.desktop-sans-extension -> paquet} via
/// une seule invocation `dpkg -S`.
///
/// Le motif porte sur les FICHIERS (c'est dpkg qui l'interprete, pas un
/// shell). Avec le dossier seul, dpkg repondait une ligne -- « paquet1,
/// paquet2, ...: /usr/share/applications » -- et la table restait VIDE: une
/// application installee portait le nom de son fichier .desktop
/// (« org.kde.dolphin ») au lieu de son paquet (« dolphin »), et la retirer
/// ou la mettre a jour echouait (audit du 2026-12-18).
fn desktop_package_map() -> std::collections::HashMap<String, String> {
    // Code 1 quand un seul motif ne trouve rien: la sortie reste bonne.
    parse_dpkg_search(&run("dpkg", &["-S", "/usr/share/applications/*.desktop"]).stdout)
}

/// Sortie de `dpkg -S`: « paquet1, paquet2: /chemin/foo.desktop ».
fn parse_dpkg_search(stdout: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in stdout.lines() {
        let Some((pkgs, path)) = line.split_once(": ") else { continue };
        let path = path.trim();
        if !path.starts_with('/') || !path.ends_with(".desktop") {
            continue;
        }
        let Some(stem) = std::path::Path::new(path).file_stem() else { continue };
        // « paquet:amd64 » sur un systeme multi-architecture.
        let pkg = pkgs.split(',').next().unwrap_or(pkgs).trim();
        let pkg = pkg.split(':').next().unwrap_or(pkg);
        if !pkg.is_empty() && !pkg.contains(' ') {
            map.insert(stem.to_string_lossy().to_string(), pkg.to_string());
        }
    }
    map
}

/// Lit une entree .desktop et renvoie une AppEntry si c'est une application
/// visible (non NoDisplay). L'icone est le nom de theme ou un chemin.
fn parse_desktop(
    path: &std::path::Path,
    pkg_map: &std::collections::HashMap<String, String>,
) -> Option<AppEntry> {
    let content = std::fs::read_to_string(path).ok()?;
    let (mut name, mut name_fr) = (String::new(), String::new());
    let (mut comment, mut comment_fr) = (String::new(), String::new());
    let mut icon = String::new();
    let mut is_app = false;
    let mut hidden = false;
    let mut in_entry = false;

    for line in content.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_entry = l == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = l.strip_prefix("Type=") {
            is_app = v.trim() == "Application";
        } else if let Some(v) = l.strip_prefix("NoDisplay=") {
            if v.trim() == "true" { hidden = true; }
        } else if let Some(v) = l.strip_prefix("Hidden=") {
            if v.trim() == "true" { hidden = true; }
        } else if let Some(v) = l.strip_prefix("Name[fr]=") {
            name_fr = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("Name=") {
            name = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("Comment[fr]=") {
            comment_fr = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("Comment=") {
            comment = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("Icon=") {
            icon = v.trim().to_string();
        }
    }

    if !is_app || hidden {
        return None;
    }
    let final_name = if !name_fr.is_empty() { name_fr } else { name };
    if final_name.is_empty() {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let id = pkg_map.get(&stem).cloned().unwrap_or(stem);
    Some(AppEntry {
        id: id.clone(),
        name: final_name,
        summary: if !comment_fr.is_empty() { comment_fr } else { comment },
        version: String::new(),
        sources: vec![SOURCE_DEB.into()],
        default_source: SOURCE_DEB.into(),
        icon,
        deb_name: Some(id),
        installed_flathub: false,
        installed_deb: false,
    })
}

// ---------------------------------------------------------------------------
// Fiche detaillee
// ---------------------------------------------------------------------------

pub fn app_details(id: &str, source: &str) -> AppDetails {
    if source != SOURCE_DEB {
        if let Some(d) = flathub_details(id) {
            return d;
        }
    }
    deb_details(id)
}

fn flathub_details(id: &str) -> Option<AppDetails> {
    let url = format!("https://flathub.org/api/v2/appstream/{id}");
    let out = run("curl", &["-fsSL", "--max-time", "12", &url]);
    if !out.ok || out.stdout.trim().is_empty() {
        return None;
    }
    let v: Value = serde_json::from_str(&out.stdout).ok()?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();

    let version = v
        .get("releases")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .and_then(|r| r.get("version"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    let homepage = v
        .get("urls")
        .and_then(|u| u.get("homepage"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    let mut screenshots = Vec::new();
    if let Some(arr) = v.get("screenshots").and_then(|s| s.as_array()) {
        for sc in arr.iter().take(4) {
            if let Some(sizes) = sc.get("sizes").and_then(|z| z.as_array()) {
                let pick = sizes
                    .iter()
                    .find(|s| s.get("width").and_then(|w| w.as_str()) == Some("752"))
                    .or_else(|| sizes.iter().find(|s| s.get("width").and_then(|w| w.as_str()) == Some("624")))
                    .or_else(|| sizes.first());
                if let Some(p) = pick.and_then(|p| p.get("src")).and_then(|x| x.as_str()) {
                    screenshots.push(p.to_string());
                }
            }
        }
    }

    Some(AppDetails {
        name: if s("name").is_empty() { id.to_string() } else { s("name") },
        summary: s("summary"),
        description: strip_html(&s("description")),
        version,
        license: s("project_license"),
        homepage,
        icon: s("icon"),
        screenshots,
    })
}

/// Valeur d'un champ « Description: » ou « Description-fr: » (apt-cache show
/// donne la description TRADUITE sous ce second nom: en session francaise, la
/// fiche d'un paquet DEB restait sans resume ni description).
fn description_field(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("Description")?;
    let (lang, value) = rest.split_once(':')?;
    let lang_ok = lang.is_empty()
        || lang
            .strip_prefix('-')
            // « Description-md5: » est un condensat, pas un texte.
            .is_some_and(|l| !l.is_empty() && l != "md5" && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    lang_ok.then_some(value)
}

fn deb_details(id: &str) -> AppDetails {
    let out = run(apt_cache_bin(), &["show", id]);
    let mut summary = String::new();
    let mut description = String::new();
    let mut version = String::new();
    let mut homepage = String::new();
    if out.ok {
        let mut in_desc = false;
        for line in out.stdout.lines() {
            if let Some(rest) = description_field(line) {
                if summary.is_empty() {
                    summary = rest.trim().to_string();
                }
                in_desc = true;
                continue;
            }
            if let Some(rest) = line.strip_prefix("Version:") {
                if version.is_empty() {
                    version = rest.trim().to_string();
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("Homepage:") {
                homepage = rest.trim().to_string();
                continue;
            }
            if in_desc {
                if line.starts_with(' ') {
                    let t = line.trim();
                    description.push_str(if t == "." { "" } else { t });
                    description.push('\n');
                } else {
                    in_desc = false;
                }
            }
        }
    }
    AppDetails {
        name: id.to_string(),
        summary,
        description: description.trim().to_string(),
        version,
        license: String::new(),
        homepage,
        icon: String::new(),
        screenshots: vec![],
    }
}

/// Convertit la description HTML de Flathub en texte lisible.
fn strip_html(s: &str) -> String {
    let pre = s
        .replace("</p>", "\n\n")
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<li>", "• ")
        .replace("</li>", "\n");
    let mut out = String::new();
    let mut in_tag = false;
    for c in pre.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .trim()
        .to_string()
}

// ---------------------------------------------------------------------------
// Etat d'installation (pour des boutons contextuels)
// ---------------------------------------------------------------------------

pub fn app_status(id: &str, source: &str) -> AppStatus {
    if source == SOURCE_DEB {
        deb_status(id)
    } else {
        flatpak_status(id)
    }
}

fn flatpak_status(id: &str) -> AppStatus {
    let info = run("flatpak", &["info", id]);
    if !info.ok {
        return AppStatus { installed: false, update_available: false };
    }
    // --show-commit: le condensat seul. Le libelle « Commit: » de la sortie
    // complete est traduit: en session francaise, il n'etait jamais trouve.
    let installed_commit = run("flatpak", &["info", "--show-commit", id]).stdout.trim().to_string();
    let remote = run("flatpak", &["remote-info", "--show-commit", "flathub", id]);
    let update_available = if remote.ok {
        let rc = remote.stdout.trim();
        !rc.is_empty() && !installed_commit.is_empty() && rc != installed_commit
    } else {
        false
    };
    AppStatus { installed: true, update_available }
}

fn deb_status(id: &str) -> AppStatus {
    let q = run("dpkg-query", &["-W", "-f=${Status}", id]);
    let installed = q.ok && q.stdout.contains("install ok installed");
    if !installed {
        return AppStatus { installed: false, update_available: false };
    }
    let pol = crate::util::run_c(apt_cache_bin(), &["policy", id]);
    let inst = line_value(&pol.stdout, "Installed:");
    let cand = line_value(&pol.stdout, "Candidate:");
    let update_available = !inst.is_empty() && inst != "(none)" && !cand.is_empty() && cand != inst;
    AppStatus { installed: true, update_available }
}

/// Premiere valeur apres une cle "Cle:" dans une sortie texte (lignes trimmees).
fn line_value(text: &str, key: &str) -> String {
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(key) {
            return rest.trim().to_string();
        }
    }
    String::new()
}

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------

// Les trois operations transmettent chaque ligne de sortie a `on_line`, pour
// la barre de progression et le detail de l'interface (voir progress.rs).
// `--noninteractive` retire de la sortie de flatpak le tableau qu'il redessine
// en place, illisible ligne a ligne.

pub fn install(id: &str, source: &str, on_line: &mut dyn FnMut(&str)) -> ActionResult {
    if !is_safe_app_id(id) {
        return ActionResult::err("identifiant d'application invalide");
    }
    let done = format!("Installé: {id}");
    match source {
        SOURCE_FLATHUB | "flatpak" => progress::user(
            "flatpak",
            &["install", "-y", "--noninteractive", "flathub", id],
            on_line,
            &done,
        ),
        // --allow-deb: la personne a choisi DEB dans la liste de la page;
        // c'est l'autorisation, pour cette installation seulement (le
        // reglage `auxi set deb` ne gouverne plus que le repli DEB de
        // `auxi install NOM` en ligne de commande).
        _ => progress::auxi(&["install", "--deb", "--allow-deb", id], on_line, &done),
    }
}

pub fn remove(id: &str, source: &str, on_line: &mut dyn FnMut(&str)) -> ActionResult {
    if !is_safe_app_id(id) {
        return ActionResult::err("identifiant d'application invalide");
    }
    let done = format!("Désinstallé: {id}");
    match source {
        SOURCE_FLATHUB | "flatpak" => progress::user(
            "flatpak",
            &["uninstall", "-y", "--noninteractive", id],
            on_line,
            &done,
        ),
        _ => progress::auxi(&["uninstall", "--deb", id], on_line, &done),
    }
}

pub fn update_app(id: &str, source: &str, on_line: &mut dyn FnMut(&str)) -> ActionResult {
    if !is_safe_app_id(id) {
        return ActionResult::err("identifiant d'application invalide");
    }
    let done = "Mise à jour terminée";
    match source {
        SOURCE_FLATHUB | "flatpak" => progress::user(
            "flatpak",
            &["update", "-y", "--noninteractive", id],
            on_line,
            done,
        ),
        // update only the requested package, not the whole system. Le helper
        // n'accepte que des paquets deja installes (action polkit « Mettre a
        // jour AuxiNux OS »), quel que soit le reglage DEB.
        _ => progress::privileged(&[crate::updates::UPDATE_HELPER, "package", id], on_line, done),
    }
}

/// consolidated "what has an update" list across Flatpak and DEB, so
/// the UI can offer a single updates view instead of one fiche per app.
pub fn list_updates() -> Vec<AppEntry> {
    list_updates_with(&mut |_| {})
}

/// `list_updates`, en annoncant chaque etape a `on_stage`. L'interrogation de
/// Flathub passe par le reseau: c'est l'etape qui faisait croire a un gel.
pub fn list_updates_with(on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    scan_updates_with(on_stage).entries
}

/// Resultat d'une recherche de mises a jour, avec ce qui n'a PAS pu etre
/// verifie. Une liste vide ne veut « a jour » que si les deux recherches ont
/// abouti: apt en panne (source illisible, base verrouillee) ou Flathub
/// injoignable donnaient « le système est à jour » (audit du 2026-12-18).
pub struct UpdateScan {
    pub entries: Vec<AppEntry>,
    pub flatpak_ok: bool,
    pub deb_ok: bool,
}

impl UpdateScan {
    /// Ce qui n'a pas pu etre verifie, en clair; None si tout a abouti.
    pub fn warning(&self) -> Option<String> {
        match (self.deb_ok, self.flatpak_ok) {
            (true, true) => None,
            (false, true) => Some(
                "La recherche des mises à jour du système a échoué (dépôt illisible ou \
                 installation interrompue). Santé > « Vérifier l'intégrité » en donne la cause."
                    .into(),
            ),
            (true, false) => Some("Les applications Flatpak n'ont pas pu être vérifiées (Flathub injoignable).".into()),
            (false, false) => Some(
                "Aucune mise à jour n'a pu être vérifiée: ni le système (apt), ni les applications (Flathub)."
                    .into(),
            ),
        }
    }
}

pub fn scan_updates_with(on_stage: &mut dyn FnMut(&str)) -> UpdateScan {
    let mut entries: Vec<AppEntry> = Vec::new();

    // Flatpak apps with a newer commit on their remote.
    on_stage("Interrogation de Flathub (applications Flatpak)…");
    let fp = run(
        "flatpak",
        &["remote-ls", "--updates", "--app", "--columns=application,name,version"],
    );
    if fp.ok {
        for line in fp.stdout.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Some(cols) = flatpak_row(line) else { continue };
            let id = cols[0];
            entries.push(AppEntry {
                id: id.to_string(),
                name: cols.get(1).copied().unwrap_or(id).trim().to_string(),
                summary: "Mise à jour Flatpak disponible".into(),
                version: cols.get(2).copied().unwrap_or("").trim().to_string(),
                sources: vec![SOURCE_FLATHUB.into()],
                default_source: SOURCE_FLATHUB.into(),
                icon: flatpak_icon_path(id),
                deb_name: None,
                installed_flathub: false,
                installed_deb: false,
            });
        }
    }

    // Upgradable DEB packages (simulated upgrade, read-only).
    //
    // --with-new-pkgs, comme `auxi osupdate`: sans lui, un kernel-auxinuxos qui
    // tire un nouveau linux-image est « kept back » et n'apparait pas du tout
    // (panne du 2026-10-07: le nouveau noyau n'etait jamais propose).
    on_stage("Calcul des mises à jour du système (paquets DEB)…");
    let apt_get_sim = run(apt_get_bin(), &["-s", "upgrade", "--with-new-pkgs"]);
    if apt_get_sim.ok {
        for line in apt_get_sim.stdout.lines() {
            let Some((pkg, rest)) = upgraded_package(line) else { continue };
            let pkg = pkg.to_string();
            let version = rest
                .split_once('(')
                .and_then(|(_, r)| r.split_whitespace().next())
                .unwrap_or("")
                .to_string();
            entries.push(AppEntry {
                id: pkg.clone(),
                name: pkg.clone(),
                summary: "Mise à jour DEB disponible".into(),
                version,
                sources: vec![SOURCE_DEB.into()],
                default_source: SOURCE_DEB.into(),
                icon: String::new(),
                deb_name: Some(pkg),
                installed_flathub: false,
                installed_deb: false,
            });
        }
    }

    UpdateScan { entries, flatpak_ok: fp.ok, deb_ok: apt_get_sim.ok }
}

/// Ligne « Inst » d'une simulation apt qui MET A JOUR un paquet installe:
/// (paquet, reste de la ligne).
///
/// Formats:
///   Inst kernel-auxinuxos [7.2.5-…] (7.2.6-… AuxiNux:kernel [amd64])   mise a jour
///   Inst linux-image-7.2.6-auxinuxos-amd64 (7.2.6-… AuxiNux:kernel [amd64])   nouveau
/// Un paquet NOUVEAU (sans « [ancienne version] ») est tire par un autre: il
/// arrive avec lui. Le lister a part proposerait un bouton qui l'installerait
/// seul -- et que le reglage DEB refuserait, le paquet n'etant pas installe.
fn upgraded_package(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("Inst ")?;
    let (pkg, after) = rest.split_once(' ')?;
    if pkg.is_empty() || !after.trim_start().starts_with('[') {
        return None;
    }
    Some((pkg, rest))
}

/// The real apt-get binary (diverted by dpkg-divert), for read-only dry-run
/// queries. Falls back to the wrapper name if the divert is absent (dev).
fn apt_get_bin() -> &'static str {
    if std::path::Path::new("/usr/lib/auxinux/apt-real/apt-get").exists() {
        "/usr/lib/auxinux/apt-real/apt-get"
    } else {
        "apt-get"
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Audit du 2026-12-18: `dpkg -S /usr/share/applications/` rendait UNE
    /// ligne, pour le dossier, et la table restait vide.
    #[test]
    fn a_failed_update_search_is_never_called_up_to_date() {
        let scan = |deb_ok, flatpak_ok| UpdateScan { entries: vec![], deb_ok, flatpak_ok };
        assert!(scan(true, true).warning().is_none());
        assert!(scan(false, true).warning().unwrap().contains("système"));
        assert!(scan(true, false).warning().unwrap().contains("Flatpak"));
        assert!(scan(false, false).warning().is_some());
    }

    #[test]
    fn desktop_files_are_mapped_to_their_package() {
        let out = "dolphin: /usr/share/applications/org.kde.dolphin.desktop\n\
                   vlc:amd64: /usr/share/applications/vlc.desktop\n\
                   kde-cli-tools, kio: /usr/share/applications/org.kde.kioclient.desktop\n\
                   diversion by auxi from: /usr/bin/apt\n\
                   vim-common, btop, python3.13: /usr/share/applications\n";
        let map = parse_dpkg_search(out);
        assert_eq!(map.get("org.kde.dolphin").map(String::as_str), Some("dolphin"));
        assert_eq!(map.get("vlc").map(String::as_str), Some("vlc"), "architecture retiree");
        assert_eq!(map.get("org.kde.kioclient").map(String::as_str), Some("kde-cli-tools"));
        assert_eq!(map.len(), 3, "ni la ligne du dossier, ni un detournement");
    }

    #[test]
    fn package_ids_may_carry_an_architecture_but_never_an_option() {
        assert!(is_safe_app_id("org.videolan.VLC"));
        assert!(is_safe_app_id("libstdc++6"));
        assert!(is_safe_app_id("liblzma5:i386"));
        assert!(!is_safe_app_id("-oAPT::X=1"));
        assert!(!is_safe_app_id("vlc:"));
        assert!(!is_safe_app_id(":i386"));
        assert!(!is_safe_app_id("vlc:i386:x"));
        assert!(!is_safe_app_id("vlc:../x"));
        assert!(!is_safe_app_id("vlc firefox"));
        assert!(!is_safe_app_id(""));
    }

    #[test]
    fn translated_description_fields_are_read() {
        assert_eq!(description_field("Description: media player"), Some(" media player"));
        assert_eq!(description_field("Description-fr: lecteur multimédia"), Some(" lecteur multimédia"));
        assert_eq!(description_field("Description-pt_BR: x"), Some(" x"));
        assert_eq!(description_field("Description-md5: 0123abcd"), None, "un condensat n'est pas un resume");
        assert_eq!(description_field("Descriptionnaire: x"), None);
        assert_eq!(description_field("Depends: a"), None);
    }

    #[test]
    fn a_deb_package_only_joins_the_flatpak_card_of_the_same_application() {
        let card = |id: &str, name: &str| AppEntry {
            id: id.into(),
            name: name.into(),
            summary: String::new(),
            version: String::new(),
            sources: vec![SOURCE_FLATHUB.into()],
            default_source: SOURCE_FLATHUB.into(),
            icon: String::new(),
            deb_name: None,
            installed_flathub: false,
            installed_deb: false,
        };
        assert!(flatpak_matches_deb(&card("org.videolan.VLC", "VLC"), "vlc"));
        assert!(flatpak_matches_deb(&card("org.mozilla.firefox", "Firefox"), "firefox"));
        assert!(!flatpak_matches_deb(&card("org.gnome.Geocode", "Geocode"), "code"));
        assert!(!flatpak_matches_deb(&card("com.example.PowerShell", "PowerShell"), "shell"));
    }

    #[test]
    fn simulated_upgrade_lists_only_installed_packages() {
        let up = "Inst kernel-auxinuxos [7.2.5-auxinuxos-amd64.1] (7.2.6-auxinuxos-amd64.1 AuxiNux:kernel [amd64])";
        assert_eq!(upgraded_package(up).map(|(p, _)| p), Some("kernel-auxinuxos"));
        // Le nouveau noyau tire par kernel-auxinuxos: il arrive avec lui.
        let new = "Inst linux-image-7.2.6-auxinuxos-amd64 (7.2.6-auxinuxos-amd64.1 AuxiNux:kernel [amd64])";
        assert_eq!(upgraded_package(new), None);
        assert_eq!(upgraded_package("Conf kernel-auxinuxos (7.2.6 AuxiNux:kernel [amd64])"), None);
    }

    #[test]
    fn flatpak_rows_ignore_the_no_match_sentence() {
        assert!(flatpak_row("No matches found").is_none());
        assert!(flatpak_row("Aucune correspondance trouvée").is_none());
        assert!(flatpak_row("").is_none());
        assert!(flatpak_row("-x.y\tOption").is_none());
        assert_eq!(
            flatpak_row("org.gimp.GIMP\tGIMP\tRetouche\t3.0").unwrap(),
            vec!["org.gimp.GIMP", "GIMP", "Retouche", "3.0"]
        );
    }
}
