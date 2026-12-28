//! Section APPS: recherche, fiche detaillee, installation, desinstallation,
//! mise a jour.
//!
//! Priorite de source: Flathub d'abord. Si une application existe sur Flathub
//! ET en DEB, la source par defaut est Flathub mais l'utilisateur peut basculer
//! sur AuxiNux (DEB). Si elle n'existe PAS sur Flathub mais est disponible en
//! DEB, elle est affichee avec la source AuxiNux (DEB).
//!
//! Noms, icones, descriptions et captures viennent du catalogue local
//! (catalog.rs): ni la recherche ni les fiches n'interrogent le reseau. Seules
//! les captures d'ecran sont telechargees, a l'ouverture d'une fiche
//! (shots.rs).

use serde::{Deserialize, Serialize};

use crate::catalog::{self, Bi, Catalog, Category, Entry, Shot};
use crate::model::{ActionResult, AppEntry, AppStatus, Target, SOURCE_DEB, SOURCE_FLATHUB};
use crate::progress;
use crate::util::{run, run_c};

/// Paquets DEB sans fiche au catalogue (outils en ligne de commande...)
/// ajoutes a une recherche.
const MAX_DEB_RESULTS: usize = 60;
const MAX_RESULTS: usize = 200;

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

/// Repli pour un paquet absent du catalogue de Debian.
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

/// Relit l'etat d'installation d'une seule fiche.
pub fn refresh_installed(entry: &mut AppEntry) {
    entry.installed_flathub = entry.has_source(SOURCE_FLATHUB) && run("flatpak", &["info", &entry.id]).ok;
    entry.installed_deb = entry.has_source(SOURCE_DEB)
        && run("dpkg-query", &["-W", "-f=${db:Status-Status}", entry.id_for(SOURCE_DEB)]).stdout == "installed";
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

/// Paquet DEB d'une application connue que le catalogue de Debian ne relie pas
/// a sa fiche Flathub (LibreOffice, Lutris...). Un seul appel a apt-cache, au
/// premier besoin.
fn popular_deb(flatpak: &str) -> Option<String> {
    static AVAILABLE: std::sync::OnceLock<std::collections::HashSet<String>> = std::sync::OnceLock::new();
    let deb = crate::popular::find(flatpak)?.deb;
    if deb.is_empty() {
        return None;
    }
    let available = AVAILABLE.get_or_init(|| {
        let mut args = vec!["show", "--no-all-versions"];
        args.extend(crate::popular::POPULAR.iter().map(|p| p.deb).filter(|d| !d.is_empty()));
        run_c(apt_cache_bin(), &args)
            .stdout
            .lines()
            .filter_map(|l| l.strip_prefix("Package: "))
            .map(str::to_string)
            .collect()
    });
    available.contains(deb).then(|| deb.to_string())
}

/// Fiche affichee pour une entree du catalogue.
fn from_catalog(e: &Entry) -> AppEntry {
    let mut sources = Vec::new();
    if !e.flatpak.is_empty() {
        sources.push(SOURCE_FLATHUB.to_string());
    }
    let deb = if e.deb.is_empty() { popular_deb(&e.flatpak) } else { Some(e.deb.clone()) };
    if deb.is_some() {
        sources.push(SOURCE_DEB.to_string());
    }
    let id = if e.flatpak.is_empty() { &e.deb } else { &e.flatpak };
    AppEntry {
        id: id.clone(),
        name: e.name.text().to_string(),
        summary: e.summary.text().to_string(),
        version: e.version.clone(),
        default_source: sources.first().cloned().unwrap_or_default(),
        sources,
        icon: e.icon(),
        deb_name: deb,
        verified: e.verified,
        ..Default::default()
    }
}

/// Telecharge le catalogue de Flathub s'il manque (premiere utilisation: il
/// n'est pas dans l'image). Sans mot de passe pour la session active.
fn ensure_flathub(on_stage: &mut dyn FnMut(&str)) -> std::sync::Arc<Catalog> {
    let catalog = catalog::load(on_stage);
    if catalog.has_flathub {
        return catalog;
    }
    download_catalog(on_stage);
    catalog::load(on_stage)
}

/// `flatpak update --appstream`: telecharge ou rafraichit le catalogue.
pub fn download_catalog(on_stage: &mut dyn FnMut(&str)) -> ActionResult {
    on_stage(t!(
        "Téléchargement du catalogue de Flathub (environ 50 Mo)…",
        "Downloading the Flathub catalogue (about 50 MB)…"
    ));
    let out = run("flatpak", &["update", "--appstream", "-y", "--noninteractive"]);
    if out.ok {
        ActionResult::ok(t!("Catalogue à jour", "Catalogue up to date"))
    } else {
        ActionResult::err(tf!(
            "Le catalogue de Flathub n'a pas pu être téléchargé: {}",
            "The Flathub catalogue could not be downloaded: {}",
            out.stderr.trim()
        ))
    }
}

/// Vrai si le catalogue de Flathub est sur la machine.
pub fn catalog_ready() -> bool {
    catalog::load(&mut |_| {}).has_flathub
}

/// Recherche dans le catalogue seul: assez rapide pour suivre la frappe.
pub fn quick_search(query: &str) -> Vec<AppEntry> {
    let catalog = catalog::load(&mut |_| {});
    let mut entries: Vec<AppEntry> =
        catalog.search(query).into_iter().take(MAX_RESULTS).map(from_catalog).collect();
    mark_installed(&mut entries);
    entries
}

pub fn search(query: &str) -> Vec<AppEntry> {
    search_with(query, &mut |_| {})
}

/// Recherche complete: catalogue (telecharge au besoin), puis les paquets DEB
/// qui n'y ont pas de fiche. Chaque etape est annoncee a `on_stage`.
pub fn search_with(query: &str, on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Vec::new();
    }
    let catalog = ensure_flathub(on_stage);
    let mut entries: Vec<AppEntry> =
        catalog.search(query).into_iter().take(MAX_RESULTS).map(from_catalog).collect();

    // "--": un terme commencant par un tiret etait lu comme une option par
    // apt-cache.
    on_stage(t!("Recherche dans les paquets DEB…", "Searching DEB packages…"));
    let deb = run(apt_cache_bin(), &["search", "--", query]);
    let mut known: std::collections::HashSet<String> =
        entries.iter().filter_map(|e| e.deb_name.clone()).collect();
    let mut added = 0usize;
    for line in deb.stdout.lines() {
        if added >= MAX_DEB_RESULTS {
            break;
        }
        let Some((name, desc)) = line.split_once(" - ") else { continue };
        let name = name.trim();
        if name.is_empty() || !known.insert(name.to_string()) {
            continue;
        }
        // Meme application, sous un nom que le catalogue ne relie pas.
        if let Some(e) = entries
            .iter_mut()
            .find(|e| !e.has_source(SOURCE_DEB) && flatpak_matches_deb(e, name))
        {
            e.sources.push(SOURCE_DEB.into());
            e.deb_name = Some(name.to_string());
            continue;
        }
        // Le paquet a une fiche au catalogue: elle a une icone et un vrai nom.
        entries.push(match catalog.deb(name).filter(|c| c.flatpak.is_empty()) {
            Some(c) => from_catalog(c),
            None => AppEntry {
                id: name.to_string(),
                name: name.to_string(),
                summary: desc.trim().to_string(),
                sources: vec![SOURCE_DEB.into()],
                default_source: SOURCE_DEB.into(),
                icon: catalog::theme_icon(name).unwrap_or_default(),
                deb_name: Some(name.to_string()),
                ..Default::default()
            },
        });
        added += 1;
    }

    mark_installed(&mut entries);
    entries
}

/// Fiche d'une application par son identifiant Flatpak ou son paquet.
pub fn entry(id: &str) -> Option<AppEntry> {
    let catalog = catalog::load(&mut |_| {});
    let mut found = [from_catalog(catalog.flatpak(id).or_else(|| catalog.deb(id))?)];
    mark_installed(&mut found);
    let [entry] = found;
    Some(entry)
}

/// Applications d'un rayon.
pub fn category_with(category: Category, on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    let catalog = ensure_flathub(on_stage);
    let mut entries: Vec<AppEntry> = catalog.category(category).into_iter().map(from_catalog).collect();
    mark_installed(&mut entries);
    entries
}

/// Selection d'applications mises en avant a l'ouverture.
pub fn featured() -> Vec<AppEntry> {
    featured_with(&mut |_| {})
}

/// `featured`, en annoncant chaque etape a `on_stage`. Ne telecharge rien:
/// ouvrir le centre ne doit pas contacter Flathub. Sans catalogue, la page
/// montre ces applications sans leur fiche complete, et propose de le
/// telecharger.
pub fn featured_with(on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    let catalog = catalog::load(on_stage);
    let mut entries: Vec<AppEntry> = crate::popular::FEATURED
        .iter()
        .filter_map(|(id, name)| {
            if let Some(e) = catalog.flatpak(id) {
                return Some(from_catalog(e));
            }
            // Retiree de Flathub depuis: ne plus la proposer.
            if catalog.has_flathub {
                return None;
            }
            let known = crate::popular::find(id)?;
            let deb = catalog.deb(known.deb);
            let summary = deb.map(|d| d.summary.clone()).unwrap_or_default();
            Some(AppEntry {
                id: id.to_string(),
                name: name.to_string(),
                // popular.rs n'est qu'en francais: en anglais, mieux vaut rien.
                summary: match summary.get(crate::lang::en()) {
                    _ if !crate::lang::en() && summary.fr.is_empty() && !known.summary.is_empty() => known.summary.into(),
                    text => text.into(),
                },
                sources: vec![SOURCE_FLATHUB.into()],
                default_source: SOURCE_FLATHUB.into(),
                icon: deb.map(Entry::icon).or_else(|| catalog::theme_icon(id)).unwrap_or_default(),
                ..Default::default()
            })
        })
        .collect();
    mark_installed(&mut entries);
    entries
}

pub fn list_installed() -> Vec<AppEntry> {
    list_installed_with(&mut |_| {})
}

/// Applications installees, triees par nom. Chaque etape est annoncee.
pub fn list_installed_with(on_stage: &mut dyn FnMut(&str)) -> Vec<AppEntry> {
    let catalog = catalog::load(on_stage);
    let mut entries: Vec<AppEntry> = Vec::new();

    on_stage(t!("Lecture des applications Flatpak…", "Reading Flatpak applications…"));
    let fp = run("flatpak", &["list", "--app", "--columns=application,name,version,size"]);
    for line in fp.stdout.lines() {
        let Some(cols) = flatpak_row(line) else { continue };
        let col = |i: usize| cols.get(i).copied().unwrap_or("").to_string();
        let mut entry = match catalog.flatpak(cols[0]) {
            Some(e) => from_catalog(e),
            None => AppEntry {
                id: col(0),
                name: col(1),
                icon: catalog::theme_icon(cols[0]).unwrap_or_default(),
                ..Default::default()
            },
        };
        // Cette fiche decrit l'application Flatpak installee, elle seule: son
        // equivalent DEB a sa propre fiche s'il est installe aussi.
        entry.sources = vec![SOURCE_FLATHUB.into()];
        entry.default_source = SOURCE_FLATHUB.into();
        entry.deb_name = None;
        entry.version = col(2);
        entry.size = localized_size(&col(3));
        entry.installed_flathub = true;
        entries.push(entry);
    }

    // On resout le NOM DE PAQUET de chaque .desktop (l'id du fichier, ex.
    // org.kde.kate, n'est pas le paquet "kate") pour que install/remove/status
    // fonctionnent ensuite.
    on_stage(t!("Lecture des applications du système (DEB)…", "Reading system applications (DEB)…"));
    let pkg_map = desktop_package_map();
    let packages = installed_packages();
    let mut seen = std::collections::HashSet::new();
    let mut files: Vec<_> = std::fs::read_dir("/usr/share/applications")
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
        .collect();
    files.sort();
    for path in files {
        let Some(mut app) = parse_desktop(&path, &pkg_map) else { continue };
        if !seen.insert(app.name.to_lowercase()) {
            continue;
        }
        if let Some((version, kib)) = packages.get(&app.id) {
            app.version = version.clone();
            app.size = format_bytes(kib * 1024);
        }
        app.installed_deb = true;
        entries.push(app);
    }

    entries.sort_by_cached_key(|e| catalog::fold(&e.name));
    entries
}

/// Paquets DEB installes: nom -> (version, taille en Kio).
fn installed_packages() -> std::collections::HashMap<String, (String, u64)> {
    let out = run(
        "dpkg-query",
        &["-W", "-f=${db:Status-Status}\t${Package}\t${Version}\t${Installed-Size}\n"],
    );
    out.stdout
        .lines()
        .filter_map(|l| {
            let mut c = l.split('\t');
            (c.next()? == "installed").then_some(())?;
            let (name, version) = (c.next()?, c.next()?);
            let size = c.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            Some((name.to_string(), (version.to_string(), size)))
        })
        .collect()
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
    let french = !crate::lang::en();
    let final_name = if french && !name_fr.is_empty() { name_fr } else { name };
    if final_name.is_empty() {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let id = pkg_map.get(&stem).cloned().unwrap_or(stem);
    Some(AppEntry {
        id: id.clone(),
        name: final_name,
        summary: if french && !comment_fr.is_empty() { comment_fr } else { comment },
        version: String::new(),
        sources: vec![SOURCE_DEB.into()],
        default_source: SOURCE_DEB.into(),
        icon: catalog::theme_icon(&icon).unwrap_or_default(),
        deb_name: Some(id),
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// Fiche detaillee
// ---------------------------------------------------------------------------

/// Fiche complete d'une application, pour une source donnee.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppDetails {
    pub description: Bi,
    pub notes: Bi,
    pub version: String,
    /// Date de la derniere version, « 2026-12-08 ».
    pub released: String,
    pub license: String,
    pub homepage: String,
    pub developer: String,
    pub categories: Vec<Category>,
    pub shots: Vec<Shot>,
    /// Tailles deja mises en forme; vides si inconnues.
    pub download_size: String,
    pub installed_size: String,
}

/// Fiche du catalogue: immediate, sans aucune commande.
pub fn app_details(id: &str, source: &str) -> AppDetails {
    let catalog = catalog::current().unwrap_or_else(|| catalog::load(&mut |_| {}));
    let entry = if source == SOURCE_DEB { catalog.deb(id) } else { catalog.flatpak(id) };
    let Some(entry) = entry else { return AppDetails::default() };
    let d = catalog.details(entry);
    AppDetails {
        description: d.description,
        shots: d.shots,
        license: d.license,
        homepage: d.homepage,
        developer: entry.developer.clone(),
        categories: entry.categories.clone(),
        // Version, date et nouveautes decrivent l'edition de Flathub: Debian
        // stable a la sienne, souvent plus ancienne.
        version: if source == SOURCE_DEB { String::new() } else { entry.version.clone() },
        released: if source == SOURCE_DEB || d.released == 0 { String::new() } else { iso_date(d.released) },
        notes: if source == SOURCE_DEB { Bi::default() } else { d.notes },
        ..Default::default()
    }
}

/// `app_details`, complete par ce que seuls flatpak et apt savent: tailles,
/// version du paquet DEB, description d'un paquet sans fiche. Interroge
/// Flathub pour les tailles: a appeler apres avoir affiche la fiche.
pub fn complete_details(id: &str, source: &str) -> AppDetails {
    let mut d = app_details(id, source);
    if !is_safe_app_id(id) {
        return d;
    }
    if source == SOURCE_DEB {
        let show = run_c(apt_cache_bin(), &["show", "--no-all-versions", id]).stdout;
        let bytes = |key: &str| line_value(&show, key).parse::<u64>().unwrap_or(0);
        d.version = line_value(&show, "Version:");
        d.download_size = format_bytes(bytes("Size:"));
        d.installed_size = format_bytes(bytes("Installed-Size:") * 1024);
        if d.homepage.is_empty() {
            d.homepage = line_value(&show, "Homepage:");
        }
        if d.description.is_empty() {
            // Dans la langue de la session, cette fois: Debian traduit ses
            // descriptions de paquets.
            let own = deb_description(&run(apt_cache_bin(), &["show", "--no-all-versions", id]).stdout);
            let en = deb_description(&show);
            d.description = if own == en { Bi { fr: String::new(), en } } else { Bi { fr: own, en } };
        }
    } else {
        let info = run_c("flatpak", &["remote-info", "flathub", id]).stdout;
        d.download_size = localized_size(&line_value(&info, "Download:"));
        d.installed_size = localized_size(&line_value(&info, "Installed:"));
    }
    d
}

/// Taille en octets, dans la langue de l'interface; vide si nulle.
pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    let units = if crate::lang::en() { ["kB", "MB", "GB"] } else { ["ko", "Mo", "Go"] };
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < 2 {
        value /= 1000.0;
        unit += 1;
    }
    let text = if value < 10.0 { format!("{value:.1}") } else { format!("{value:.0}") };
    localized_size(&format!("{text} {}", units[unit]))
}

/// Taille ecrite par flatpak (« 108.3 MB », « 108,3 Mo », espace insecable),
/// dans la langue de l'interface.
fn localized_size(text: &str) -> String {
    let text = text.replace(['\u{a0}', '\u{202f}'], " ");
    let text = text.trim();
    if text.is_empty() || !text.starts_with(|c: char| c.is_ascii_digit()) {
        return String::new();
    }
    if crate::lang::en() {
        text.replace(',', ".").replace("Go", "GB").replace("Mo", "MB").replace("ko", "kB")
    } else {
        text.replace('.', ",").replace("GB", "Go").replace("MB", "Mo").replace("kB", "ko")
            .replace("bytes", "octets")
    }
}

/// Secondes depuis 1970 -> « 2026-12-08 » (calendrier gregorien, UTC).
fn iso_date(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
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

/// Description longue d'`apt-cache show`: les lignes d'un paragraphe sont
/// recollees, les listes et les lignes en retrait gardent leur forme.
fn deb_description(show: &str) -> String {
    let mut lines = show.lines().skip_while(|l| description_field(l).is_none());
    let Some(summary) = lines.next().and_then(description_field) else { return String::new() };
    let mut out = String::new();
    for line in lines.take_while(|l| l.starts_with(' ')) {
        let text = line.trim();
        if text == "." {
            out.push_str("\n\n");
        } else if line.starts_with("  ") || text.starts_with(['*', '-', '•']) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(text);
            out.push('\n');
        } else {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push(' ');
            }
            out.push_str(text);
        }
    }
    let out = out.trim();
    if out.is_empty() { summary.trim().to_string() } else { out.to_string() }
}

// ---------------------------------------------------------------------------
// Ouvrir une application
// ---------------------------------------------------------------------------

/// Ouvre une application installee. Le resultat ne dit que si elle a pu etre
/// lancee: elle vit ensuite sans le centre.
pub fn open(target: &Target) -> ActionResult {
    if !is_safe_app_id(&target.id) {
        return ActionResult::err(t!(
            "identifiant d'application invalide",
            "invalid application identifier"
        ));
    }
    if target.source != SOURCE_DEB {
        return crate::util::spawn("flatpak", &["run", &target.id]);
    }
    let files = run("dpkg", &["-L", &target.id]).stdout;
    let launcher = files
        .lines()
        .filter(|l| l.starts_with("/usr/share/applications/") && l.ends_with(".desktop"))
        .find(|l| parse_desktop(std::path::Path::new(l), &Default::default()).is_some());
    match launcher {
        Some(path) => crate::util::spawn("gio", &["launch", path]),
        None => ActionResult::err(tf!(
            "« {} » n'a pas de fenêtre à ouvrir: c'est un programme de terminal ou un composant.",
            "“{}” has no window to open: it is a terminal program or a component.",
            target.name
        )),
    }
}

/// Consequences d'une desinstallation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Removal {
    /// Autres paquets emportes avec celui-ci.
    pub also: Vec<String>,
    /// Elements du systeme touches: la desinstallation est alors refusee ici.
    pub blocked: Vec<String>,
}

/// Paquets sans lesquels AuxiNux OS n'est plus lui-meme. dpkg en protege deja
/// une partie; les autres disparaissaient d'un clic avec une de leurs
/// dependances.
const CORE: [&str; 5] = ["auxinuxos-release", "auxinux-center", "auxinux-shell", "auxinux-cli", "auxi"];

/// Ce que retirerait la desinstallation d'un paquet DEB: apt emporte tout ce
/// qui en depend, parfois bien plus que prevu.
pub fn removal_preview(id: &str) -> Result<Removal, String> {
    if !is_safe_app_id(id) {
        return Err(t!("identifiant d'application invalide", "invalid application identifier").into());
    }
    let out = run_c(apt_get_bin(), &["-s", "remove", "--", id]);
    let all = removed_packages(&out.stdout);
    if all.is_empty() {
        return refused_removal(id, &out.stderr);
    }
    let protected = run("dpkg-query", &["-W", "-f=${Package} ${Essential} ${Protected}\n"]).stdout;
    let guarded = |p: &str| {
        CORE.contains(&p)
            || protected.lines().any(|l| l.split_once(' ').is_some_and(|(n, flags)| n == p && flags.contains("yes")))
    };
    Ok(Removal {
        blocked: all.iter().filter(|p| guarded(p)).cloned().collect(),
        also: all.into_iter().filter(|p| p != id).collect(),
    })
}

/// apt refuse la simulation. Le paquet d'edition, protege, exige le Shell et
/// les applications d'AuxiNux OS: c'est alors un element du systeme, a dire en
/// une phrase et non par les vingt lignes du solveur.
fn refused_removal(id: &str, stderr: &str) -> Result<Removal, String> {
    if stderr.contains(CORE[0]) {
        return Ok(Removal { blocked: vec![id.to_string()], ..Default::default() });
    }
    Err(stderr.lines().find(|l| l.starts_with("E: ")).unwrap_or(stderr.trim()).to_string())
}

fn removed_packages(simulation: &str) -> Vec<String> {
    simulation
        .lines()
        .filter_map(|l| l.strip_prefix("Remv ")?.split_whitespace().next())
        .map(str::to_string)
        .collect()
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
        return ActionResult::err(t!(
            "identifiant d'application invalide",
            "invalid application identifier"
        ));
    }
    let done = tf!("Installé: {id}", "Installed: {id}");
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

/// `delete_data`: efface aussi les reglages et documents internes d'une
/// application Flatpak (~/.var/app/ID). Sans effet pour un DEB, dont les
/// reglages sont dans le dossier personnel, meles a ceux des autres.
pub fn remove(id: &str, source: &str, delete_data: bool, on_line: &mut dyn FnMut(&str)) -> ActionResult {
    if !is_safe_app_id(id) {
        return ActionResult::err(t!(
            "identifiant d'application invalide",
            "invalid application identifier"
        ));
    }
    let done = tf!("Désinstallé: {id}", "Uninstalled: {id}");
    match source {
        SOURCE_FLATHUB | "flatpak" => {
            let mut args = vec!["uninstall", "-y", "--noninteractive"];
            if delete_data {
                args.push("--delete-data");
            }
            args.push(id);
            progress::user("flatpak", &args, on_line, &done)
        }
        _ => progress::auxi(&["uninstall", "--deb", id], on_line, &done),
    }
}

pub fn update_app(id: &str, source: &str, on_line: &mut dyn FnMut(&str)) -> ActionResult {
    if !is_safe_app_id(id) {
        return ActionResult::err(t!(
            "identifiant d'application invalide",
            "invalid application identifier"
        ));
    }
    let done = t!("Mise à jour terminée", "Update complete");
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
                t!(
                    "La recherche des mises à jour du système a échoué (dépôt illisible ou \
                     installation interrompue). Santé > « Vérifier l'intégrité » en donne la cause.",
                    "The search for system updates failed (unreadable repository or interrupted \
                     installation). Health > “Check integrity” gives the cause."
                )
                .into(),
            ),
            (true, false) => Some(
                t!(
                    "Les applications Flatpak n'ont pas pu être vérifiées (Flathub injoignable).",
                    "Flatpak applications could not be checked (Flathub unreachable)."
                )
                .into(),
            ),
            (false, false) => Some(
                t!(
                    "Aucune mise à jour n'a pu être vérifiée: ni le système (apt), ni les \
                     applications (Flathub).",
                    "No update could be checked: neither the system (apt) nor the applications \
                     (Flathub)."
                )
                .into(),
            ),
        }
    }
}

pub fn scan_updates_with(on_stage: &mut dyn FnMut(&str)) -> UpdateScan {
    let mut entries: Vec<AppEntry> = Vec::new();

    let catalog = catalog::load(on_stage);
    // Flatpak apps with a newer commit on their remote.
    on_stage(t!(
        "Interrogation de Flathub (applications Flatpak)…",
        "Asking Flathub (Flatpak applications)…"
    ));
    let fp = run(
        "flatpak",
        &["remote-ls", "--updates", "--app", "--columns=application,name,version,download-size"],
    );
    if fp.ok {
        for line in fp.stdout.lines() {
            let Some(cols) = flatpak_row(line) else { continue };
            let col = |i: usize| cols.get(i).copied().unwrap_or("").to_string();
            let mut entry = match catalog.flatpak(cols[0]) {
                Some(e) => {
                    let notes = catalog.details(e).notes.text().to_string();
                    AppEntry { notes, ..from_catalog(e) }
                }
                None => AppEntry { id: col(0), name: col(1), ..Default::default() },
            };
            entry.sources = vec![SOURCE_FLATHUB.into()];
            entry.default_source = SOURCE_FLATHUB.into();
            entry.deb_name = None;
            entry.version = col(2);
            entry.size = localized_size(&col(3));
            entry.installed_flathub = true;
            entries.push(entry);
        }
    }

    // Upgradable DEB packages (simulated upgrade, read-only).
    //
    // --with-new-pkgs, comme `auxi osupdate`: sans lui, un kernel-auxinuxos qui
    // tire un nouveau linux-image est « kept back » et n'apparait pas du tout
    // (panne du 2026-10-07: le nouveau noyau n'etait jamais propose).
    on_stage(t!(
        "Calcul des mises à jour du système (paquets DEB)…",
        "Computing system updates (DEB packages)…"
    ));
    let apt_get_sim = run(apt_get_bin(), &["-s", "upgrade", "--with-new-pkgs"]);
    if apt_get_sim.ok {
        for line in apt_get_sim.stdout.lines() {
            let Some((pkg, rest)) = upgraded_package(line) else { continue };
            let version = rest
                .split_once('(')
                .and_then(|(_, r)| r.split_whitespace().next())
                .unwrap_or("");
            let old = rest.split_once('[').and_then(|(_, r)| r.split(']').next()).unwrap_or("");
            entries.push(AppEntry {
                id: pkg.to_string(),
                name: pkg.to_string(),
                // Version installee, a cote de la nouvelle.
                summary: old.to_string(),
                version: version.to_string(),
                sources: vec![SOURCE_DEB.into()],
                default_source: SOURCE_DEB.into(),
                deb_name: Some(pkg.to_string()),
                installed_deb: true,
                ..Default::default()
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
    fn dates_and_sizes_are_readable() {
        assert_eq!(iso_date(0), "1970-01-01");
        assert_eq!(iso_date(1_709_164_800), "2024-02-29");
        assert_eq!(iso_date(1_796_688_000), "2026-12-08");
        assert_eq!(format_bytes(0), "");
        assert_eq!(format_bytes(8_046_370), "8,0 Mo");
        assert_eq!(format_bytes(134_900_000), "135 Mo");
        assert_eq!(format_bytes(2_500_000_000), "2,5 Go");
        assert_eq!(localized_size("108.3\u{a0}MB"), "108,3 Mo");
        assert_eq!(localized_size("?"), "");
    }

    #[test]
    fn a_removal_says_everything_it_takes_away() {
        let sim = "Reading package lists...\nRemv vlc [3.0.21]\nRemv vlc-plugin-qt [3.0.21] []\nPurg x [1]\n";
        assert_eq!(removed_packages(sim), vec!["vlc", "vlc-plugin-qt"]);
        assert!(removal_preview("-oAPT::X=1").is_err());
        // Sortie reelle d'apt sur la 0.7.0 pour `apt-get -s remove auxinux-shell`.
        let refused = "E: Error, pkgProblemResolver::Resolve generated breaks\n   1. auxinuxos-release:amd64 is selected for install\n";
        assert_eq!(refused_removal("auxinux-shell", refused).unwrap().blocked, vec!["auxinux-shell"]);
        assert_eq!(refused_removal("x", "W: a\nE: Unable to locate package x\n").unwrap_err(), "E: Unable to locate package x");
    }

    #[test]
    fn deb_descriptions_are_reflowed() {
        let show = "Package: vlc\nDescription-fr: lecteur\n VLC lit\n tout.\n .\n Formats:\n  * MPEG\n  * DivX\nHomepage: x\n";
        assert_eq!(deb_description(show), "VLC lit tout.\n\nFormats:\n* MPEG\n* DivX");
        assert_eq!(deb_description("Package: x\nDescription: seul\n"), "seul");
        assert_eq!(deb_description("Package: x\n"), "");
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
            ..Default::default()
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
