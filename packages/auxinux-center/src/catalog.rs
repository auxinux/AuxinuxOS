//! Catalogue des applications: noms, icones, descriptions FR/EN, captures,
//! categories et nouveautes, sans aucune requete au reseau.
//!
//! Deux sources, deja sur la machine:
//! - l'AppStream de Flathub (/var/lib/flatpak/appstream/flathub), telecharge
//!   par « Actualiser les listes »;
//! - le DEP-11 de Debian (/var/lib/apt/lists/*dep11*), telecharge par
//!   `apt update` depuis que le paquet `appstream` est dans l'image.
//!
//! Elles sont FUSIONNEES par identifiant AppStream. Deux gains: la fiche
//! Flathub sait quel paquet DEB est la meme application (avant: une devinette
//! sur le nom), et le francais de Debian, bien plus fourni, comble les fiches
//! que Flathub n'a qu'en anglais. Les applications les plus demandees ont en
//! plus un texte ecrit par AuxiNux (popular.rs).
//!
//! Lire ces fichiers (54 Mo de XML, 23 Mo de YAML) prend quelques secondes: le
//! resultat est garde dans ~/.cache/auxinux-center, refait seulement quand une
//! source change. C'est ce qui rend la recherche instantanee, la ou
//! `flatpak search` relisait tout le XML a chaque fois (jusqu'a 1 min 50
//! mesurees dans une VM chargee).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};

/// A changer avec la forme des fichiers du cache: les anciens sont refaits.
const FORMAT: u32 = 1;
const MAX_SHOTS: usize = 6;

/// Texte en francais et en anglais; chaine vide si la langue manque.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bi {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fr: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub en: String,
}

impl Bi {
    /// Texte dans la langue voulue, ou dans l'autre s'il manque.
    pub fn get(&self, english: bool) -> &str {
        let (first, second) = if english { (&self.en, &self.fr) } else { (&self.fr, &self.en) };
        if first.is_empty() { second } else { first }
    }

    /// Texte dans la langue de l'interface.
    pub fn text(&self) -> &str {
        self.get(crate::lang::en())
    }

    pub fn is_empty(&self) -> bool {
        self.fr.is_empty() && self.en.is_empty()
    }

    pub fn has_both(&self) -> bool {
        !self.fr.is_empty() && !self.en.is_empty()
    }

    fn fill_from(&mut self, other: &Bi) {
        if self.fr.is_empty() {
            self.fr.clone_from(&other.fr);
        }
        if self.en.is_empty() {
            self.en.clone_from(&other.en);
        }
    }

    /// Range `text` selon sa langue AppStream. Le francais canadien l'emporte
    /// sur « fr »; les langues autres que fr et en sont ignorees.
    fn put(&mut self, lang: &str, text: String) {
        if text.is_empty() {
            return;
        }
        match lang.replace('_', "-").as_str() {
            "" | "C" => self.en = text,
            "fr-CA" => self.fr = text,
            "fr" if self.fr.is_empty() => self.fr = text,
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Internet,
    Office,
    Multimedia,
    Graphics,
    Games,
    Development,
    Education,
    Utilities,
    System,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Internet,
        Category::Office,
        Category::Multimedia,
        Category::Graphics,
        Category::Games,
        Category::Education,
        Category::Development,
        Category::Utilities,
        Category::System,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Internet => t!("Internet", "Internet"),
            Category::Office => t!("Bureautique", "Office"),
            Category::Multimedia => t!("Son et vidéo", "Sound and video"),
            Category::Graphics => t!("Graphisme", "Graphics"),
            Category::Games => t!("Jeux", "Games"),
            Category::Development => t!("Programmation", "Development"),
            Category::Education => t!("Éducation et science", "Education and science"),
            Category::Utilities => t!("Utilitaires", "Utilities"),
            Category::System => t!("Système", "System"),
        }
    }

    /// Categorie principale de freedesktop.org -> rayon du centre.
    fn from_freedesktop(name: &str) -> Option<Category> {
        Some(match name {
            "Network" => Category::Internet,
            "Office" => Category::Office,
            "AudioVideo" | "Audio" | "Video" => Category::Multimedia,
            "Graphics" => Category::Graphics,
            "Game" => Category::Games,
            "Development" => Category::Development,
            "Education" | "Science" => Category::Education,
            "Utility" => Category::Utilities,
            "System" | "Settings" => Category::System,
            _ => return None,
        })
    }
}

/// Ce qu'il faut pour une vignette et pour la recherche.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Identifiant Flatpak (celui de la reference `app/ID/...`), vide si
    /// l'application n'existe pas sur Flathub.
    pub flatpak: String,
    /// Paquet Debian, vide s'il n'y en a pas.
    pub deb: String,
    pub name: Bi,
    pub summary: Bi,
    pub developer: String,
    /// Fichier d'icone du cache AppStream de Debian (« vlc_vlc.png »).
    pub deb_icon: String,
    /// Nom d'icone du theme.
    pub stock_icon: String,
    pub categories: Vec<Category>,
    pub keywords: String,
    /// Publiee sur Flathub par ses auteurs.
    pub verified: bool,
    pub version: String,
    /// Place de la fiche detaillee dans le fichier des details.
    pos: (u64, u32),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub url: String,
    pub caption: Bi,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Details {
    pub description: Bi,
    pub shots: Vec<Shot>,
    pub license: String,
    pub homepage: String,
    /// Date de la derniere version, en secondes (0 si inconnue).
    pub released: i64,
    /// Nouveautes de la derniere version.
    pub notes: Bi,
}

#[derive(Default)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    /// Texte de recherche de chaque entree: (noms, reste), sans accents.
    folded: Vec<(String, String)>,
    by_flatpak: HashMap<String, usize>,
    by_deb: HashMap<String, usize>,
    details: PathBuf,
    stamp: String,
    /// L'AppStream de Flathub est sur la machine.
    pub has_flathub: bool,
}

#[derive(Serialize, Deserialize)]
struct Index {
    format: u32,
    stamp: String,
    entries: Vec<Entry>,
}

impl Catalog {
    fn new(entries: Vec<Entry>, details: PathBuf, stamp: String, has_flathub: bool) -> Self {
        let mut c = Catalog { details, stamp, has_flathub, ..Default::default() };
        for (i, e) in entries.iter().enumerate() {
            if !e.flatpak.is_empty() {
                c.by_flatpak.insert(e.flatpak.clone(), i);
            }
            if !e.deb.is_empty() {
                c.by_deb.entry(e.deb.clone()).or_insert(i);
            }
            let names = fold(&format!("{}\n{}", e.name.fr, e.name.en));
            let rest = fold(&format!(
                "{} {} {} {} {} {}",
                e.flatpak, e.deb, e.keywords, e.summary.fr, e.summary.en, e.developer
            ));
            c.folded.push((names, rest));
        }
        c.entries = entries;
        c
    }

    pub fn flatpak(&self, id: &str) -> Option<&Entry> {
        self.by_flatpak.get(id).map(|&i| &self.entries[i])
    }

    pub fn deb(&self, package: &str) -> Option<&Entry> {
        self.by_deb.get(package).map(|&i| &self.entries[i])
    }

    pub fn details(&self, entry: &Entry) -> Details {
        let read = || -> Option<Details> {
            let mut f = fs::File::open(&self.details).ok()?;
            f.seek(SeekFrom::Start(entry.pos.0)).ok()?;
            let mut buf = vec![0u8; entry.pos.1 as usize];
            f.read_exact(&mut buf).ok()?;
            serde_json::from_slice(&buf).ok()
        };
        let mut d = read().unwrap_or_default();
        if let Some(p) = crate::popular::find(&entry.flatpak) {
            // Le texte des auteurs, s'il existe en francais, passe d'abord.
            if d.description.fr.is_empty() {
                d.description.fr = p.description.to_string();
            }
        }
        d
    }

    /// Entrees qui repondent a `query`, les plus pertinentes d'abord, sans
    /// tenir compte des accents ni de la casse. Tous les mots doivent s'y
    /// trouver; si aucune ne les a tous (« retouche photo »), celles qui en ont
    /// au moins un.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let all = self.search_words(query, true);
        if all.is_empty() { self.search_words(query, false) } else { all }
    }

    fn search_words(&self, query: &str, every: bool) -> Vec<&Entry> {
        let query = fold(query.trim());
        // « de », « pour un »: en recherche large, ces mots trouveraient tout.
        let words: Vec<&str> =
            query.split_whitespace().filter(|w| every || w.chars().count() > 3).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u32, usize)> = self
            .folded
            .iter()
            .enumerate()
            .filter_map(|(i, (names, rest))| {
                let mut score = 0;
                for w in &words {
                    // Recherche large: un mot du nom n'y vaut pas plus qu'un
                    // mot de la description, les applications connues passent
                    // devant.
                    if !every {
                        score += u32::from(names.contains(w) || rest.contains(w)) * 10;
                        continue;
                    }
                    score += if names.lines().any(|n| n.split(|c: char| !c.is_alphanumeric()).any(|p| p == *w)) {
                        60
                    } else if names.lines().any(|n| n.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w))) {
                        40
                    } else if names.contains(w) {
                        25
                    } else if rest.contains(w) {
                        8
                    } else {
                        return None;
                    };
                }
                if score == 0 {
                    return None;
                }
                if names.lines().any(|n| n == query) {
                    score += 200;
                } else if names.lines().any(|n| n.starts_with(&query)) {
                    score += 50;
                }
                let e = &self.entries[i];
                if crate::popular::find(&e.flatpak).is_some() {
                    score += 15;
                }
                Some((score + u32::from(e.verified) * 3, i))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| self.folded[a.1].0.cmp(&self.folded[b.1].0)));
        hits.into_iter().map(|(_, i)| &self.entries[i]).collect()
    }

    /// Applications d'un rayon: les plus demandees d'abord, dans l'ordre de
    /// popular.rs, puis celles que leurs auteurs publient, puis les autres.
    pub fn category(&self, category: Category) -> Vec<&Entry> {
        let mut found: Vec<(usize, bool, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.categories.contains(&category))
            .map(|(i, e)| (crate::popular::rank(&e.flatpak), !e.verified, i))
            .collect();
        found.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| self.folded[a.2].0.cmp(&self.folded[b.2].0)));
        found.into_iter().map(|(_, _, i)| &self.entries[i]).collect()
    }
}

/// Minuscules sans accents, pour comparer « Éditeur » et « editeur ».
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'î' | 'ï' | 'í' | 'ì' => out.push('i'),
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => out.push('o'),
            'ù' | 'û' | 'ü' | 'ú' => out.push('u'),
            'ÿ' => out.push('y'),
            'ñ' => out.push('n'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            '’' => out.push('\''),
            _ => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Sources et cache
// ---------------------------------------------------------------------------

static CURRENT: RwLock<Option<Arc<Catalog>>> = RwLock::new(None);
/// Une seule preparation a la fois: a l'ouverture, plusieurs chargements de la
/// page partent ensemble et liraient chacun les 77 Mo.
static BUILDING: Mutex<()> = Mutex::new(());

/// Dossier de l'AppStream de Flathub: installation du systeme, puis celle du
/// compte. AUXINUX_CATALOG_FLATHUB et AUXINUX_CATALOG_DEB designent d'autres
/// dossiers pour les essais.
fn flathub_dir() -> Option<PathBuf> {
    let tail = format!("appstream/flathub/{}/active", std::env::consts::ARCH);
    let mut dirs = Vec::new();
    match std::env::var_os("AUXINUX_CATALOG_FLATHUB") {
        Some(dir) => dirs.push(PathBuf::from(dir)),
        None => {
            dirs.push(Path::new("/var/lib/flatpak").join(&tail));
            if let Some(home) = std::env::var_os("HOME") {
                dirs.push(PathBuf::from(home).join(".local/share/flatpak").join(&tail));
            }
        }
    }
    dirs.into_iter().find(|d| d.join("appstream.xml.gz").is_file())
}

fn debian_files() -> Vec<PathBuf> {
    let dir = std::env::var_os("AUXINUX_CATALOG_DEB")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/var/lib/apt/lists".into());
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name.contains("dep11") && name.ends_with(".yml.gz")
        })
        .collect();
    files.sort();
    files
}

/// Empreinte des sources: chemins, tailles et dates.
fn stamp_of(files: &[PathBuf]) -> String {
    let mut out = format!("v{FORMAT}/{}", env!("CARGO_PKG_VERSION"));
    for f in files {
        if let Ok(m) = fs::metadata(f) {
            let when = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            out.push_str(&format!("|{}:{}:{when}", f.display(), m.len()));
        }
    }
    out
}

/// Catalogue a jour: celui en memoire si les sources n'ont pas change, sinon
/// celui du disque, sinon refait a partir des sources.
pub fn load(on_stage: &mut dyn FnMut(&str)) -> Arc<Catalog> {
    let flathub = flathub_dir().map(|d| d.join("appstream.xml.gz"));
    let debian = debian_files();
    let mut all: Vec<PathBuf> = flathub.iter().cloned().collect();
    all.extend(debian.iter().cloned());
    let stamp = stamp_of(&all);

    let up_to_date = || current().filter(|c| c.stamp == stamp);
    if let Some(c) = up_to_date() {
        return c;
    }
    let _turn = BUILDING.lock();
    if let Some(c) = up_to_date() {
        return c;
    }
    let dir = crate::util::cache_dir();
    let catalog = Arc::new(read_cache(&dir, &stamp, flathub.is_some()).unwrap_or_else(|| {
        on_stage(t!("Préparation du catalogue d'applications…", "Preparing the application catalogue…"));
        let built = build(flathub.as_deref(), &debian);
        write_cache(&dir, &stamp, built, flathub.is_some())
    }));
    if let Ok(mut current) = CURRENT.write() {
        *current = Some(catalog.clone());
    }
    catalog
}

/// Dernier catalogue charge, sans verifier qu'il est a jour: ne bloque jamais
/// l'interface.
pub fn current() -> Option<Arc<Catalog>> {
    CURRENT.read().ok().and_then(|c| c.clone())
}

fn cache_paths(dir: &Path, stamp: &str) -> (PathBuf, PathBuf) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    stamp.hash(&mut h);
    let key = h.finish();
    (dir.join(format!("catalogue-{key:016x}.json")), dir.join(format!("catalogue-{key:016x}.details")))
}

fn read_cache(dir: &Path, stamp: &str, has_flathub: bool) -> Option<Catalog> {
    let (index, details) = cache_paths(dir, stamp);
    if !details.is_file() {
        return None;
    }
    let read: Index = serde_json::from_slice(&fs::read(index).ok()?).ok()?;
    (read.format == FORMAT && read.stamp == stamp)
        .then(|| Catalog::new(read.entries, details, read.stamp, has_flathub))
}

/// Ecrit le cache et rend le catalogue. Disque plein ou dossier illisible: le
/// catalogue sert quand meme, sans fiches detaillees.
fn write_cache(dir: &Path, stamp: &str, built: Vec<(Entry, Details)>, has_flathub: bool) -> Catalog {
    let (index_path, details_path) = cache_paths(dir, stamp);
    let mut entries = Vec::with_capacity(built.len());
    let mut blob: Vec<u8> = Vec::new();
    for (mut entry, details) in built {
        let start = blob.len() as u64;
        if serde_json::to_writer(&mut blob, &details).is_ok() {
            entry.pos = (start, (blob.len() as u64 - start) as u32);
        }
        blob.push(b'\n');
        entries.push(entry);
    }
    let write = || -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        // Les catalogues des sources precedentes ne resserviront pas.
        for old in fs::read_dir(dir)?.flatten() {
            if old.file_name().to_string_lossy().starts_with("catalogue-") {
                let _ = fs::remove_file(old.path());
            }
        }
        write_atomically(&details_path, &blob)?;
        let index = Index { format: FORMAT, stamp: stamp.to_string(), entries: entries.clone() };
        write_atomically(&index_path, &serde_json::to_vec(&index)?)
    };
    if let Err(e) = write() {
        eprintln!("auxinux-center: catalogue non enregistré: {e}");
    }
    Catalog::new(entries, details_path, stamp.to_string(), has_flathub)
}

pub fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let result = fs::File::create(&tmp)
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

// ---------------------------------------------------------------------------
// Icones
// ---------------------------------------------------------------------------

impl Entry {
    /// Fichier d'icone sur le disque, vide s'il n'y en a pas.
    pub fn icon(&self) -> String {
        if !self.flatpak.is_empty() {
            if let Some(dir) = flathub_dir() {
                for size in ["128x128", "64x64"] {
                    let p = dir.join("icons").join(size).join(format!("{}.png", self.flatpak));
                    if p.is_file() {
                        return p.to_string_lossy().into_owned();
                    }
                }
            }
        }
        if !self.deb_icon.is_empty() {
            if let Some(p) = debian_icon(&self.deb_icon) {
                return p;
            }
        }
        for name in [&self.flatpak, &self.stock_icon, &self.deb] {
            if let Some(p) = theme_icon(name) {
                return p;
            }
        }
        String::new()
    }
}

/// Icones de Debian, deballees par `appstreamcli refresh` apres `apt update`
/// (voir data/apt/51auxinux-center-icons).
fn debian_icon(file: &str) -> Option<String> {
    let base = std::env::var_os("AUXINUX_CATALOG_ICONS")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/var/lib/swcatalog/icons".into());
    fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|origin| origin.path().join("64x64").join(file))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
}

/// Icone d'une application installee: chemin complet, ou nom cherche dans
/// « hicolor » (ou toute application pose la sienne), pixmaps et les
/// applications Flatpak.
pub fn theme_icon(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return Path::new(name).is_file().then(|| name.to_string());
    }
    // Un nom d'icone n'est jamais un chemin.
    if name.contains('/') {
        return None;
    }
    let mut dirs = crate::system::xdg_dirs(
        "XDG_DATA_HOME",
        ".local/share",
        "XDG_DATA_DIRS",
        "/usr/local/share:/usr/share",
    );
    dirs.push("/var/lib/flatpak/exports/share".into());
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/flatpak/exports/share"));
    }
    for dir in &dirs {
        for (sub, ext) in [
            ("icons/hicolor/128x128/apps", "png"),
            ("icons/hicolor/scalable/apps", "svg"),
            ("icons/hicolor/256x256/apps", "png"),
            ("icons/hicolor/64x64/apps", "png"),
            ("icons/hicolor/48x48/apps", "png"),
            ("icons/breeze/apps/48", "svg"),
            // Lanceurs a icone de categorie (« applications-games »).
            ("icons/breeze/categories/32", "svg"),
            ("pixmaps", "png"),
            ("pixmaps", "svg"),
        ] {
            let p = dir.join(sub).join(format!("{name}.{ext}"));
            if p.is_file() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Fabrication
// ---------------------------------------------------------------------------

/// Une application lue dans une source, avant la fusion.
struct Raw {
    /// Identifiant AppStream, sans « .desktop », en minuscules: cle de fusion.
    key: String,
    entry: Entry,
    details: Details,
}

fn merge_key(id: &str) -> String {
    id.strip_suffix(".desktop").unwrap_or(id).to_lowercase()
}

fn build(flathub: Option<&Path>, debian: &[PathBuf]) -> Vec<(Entry, Details)> {
    // Les deux lectures sont independantes: en parallele.
    let (flathub, debian) = std::thread::scope(|s| {
        let f = s.spawn(|| flathub.and_then(open_gz).map(parse_flathub).unwrap_or_default());
        let d = s.spawn(|| {
            debian.iter().filter_map(|p| open_gz(p)).flat_map(parse_debian).collect::<Vec<_>>()
        });
        (f.join().unwrap_or_default(), d.join().unwrap_or_default())
    });
    merge(flathub, debian)
}

fn open_gz(path: &Path) -> Option<BufReader<flate2::read::MultiGzDecoder<fs::File>>> {
    Some(BufReader::with_capacity(1 << 16, flate2::read::MultiGzDecoder::new(fs::File::open(path).ok()?)))
}

fn merge(flathub: Vec<Raw>, debian: Vec<Raw>) -> Vec<(Entry, Details)> {
    let mut out: Vec<Raw> = Vec::with_capacity(flathub.len() + debian.len());
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for raw in flathub {
        // L'identifiant du composant et celui du Flatpak different parfois.
        by_key.entry(raw.key.clone()).or_insert(out.len());
        by_key.entry(raw.entry.flatpak.to_lowercase()).or_insert(out.len());
        out.push(raw);
    }
    for raw in debian {
        match by_key.get(&raw.key) {
            Some(&i) => {
                let mine = &mut out[i];
                if mine.entry.deb.is_empty() {
                    mine.entry.deb = raw.entry.deb;
                    mine.entry.deb_icon = raw.entry.deb_icon;
                }
                mine.entry.name.fill_from(&raw.entry.name);
                mine.entry.summary.fill_from(&raw.entry.summary);
                mine.details.description.fill_from(&raw.details.description);
                if mine.details.shots.is_empty() {
                    mine.details.shots = raw.details.shots;
                }
            }
            None => {
                by_key.insert(raw.key.clone(), out.len());
                out.push(raw);
            }
        }
    }
    let deb_index: HashMap<String, usize> = out
        .iter()
        .enumerate()
        .filter(|(_, r)| r.entry.flatpak.is_empty())
        .map(|(i, r)| (r.entry.deb.clone(), i))
        .collect();
    let mut absorbed = std::collections::HashSet::new();
    for p in crate::popular::POPULAR {
        let Some(i) = out.iter().position(|r| r.entry.flatpak == p.flatpak) else { continue };
        if out[i].entry.summary.fr.is_empty() {
            out[i].entry.summary.fr = p.summary.to_string();
        }
        // Paquet connu d'AuxiNux dont l'identifiant AppStream differe de
        // celui de Flathub: une seule fiche, pas deux.
        if out[i].entry.deb.is_empty() && !p.deb.is_empty() {
            if let Some(&j) = deb_index.get(p.deb) {
                out[i].entry.deb = p.deb.to_string();
                out[i].entry.deb_icon = out[j].entry.deb_icon.clone();
                absorbed.insert(j);
            }
        }
    }
    out.into_iter()
        .enumerate()
        .filter(|(i, r)| !absorbed.contains(i) && !r.entry.name.is_empty())
        .map(|(_, r)| (r.entry, r.details))
        .collect()
}

/// Espaces et retours a la ligne du XML ramenes a un seul espace.
fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Texte riche d'AppStream (p, ul, ol, li) mis a plat au fil de la lecture.
#[derive(Default)]
struct Rich {
    /// Un texte par langue: un meme bloc peut meler les langues element par
    /// element (`<p xml:lang="fr">`), ou n'en avoir qu'une.
    texts: BTreeMap<String, String>,
}

impl Rich {
    fn block(&mut self, lang: &str, tag: &str, text: &str) {
        let text = squeeze(text);
        if text.is_empty() {
            return;
        }
        let out = self.texts.entry(lang.to_string()).or_default();
        if tag == "li" {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("• ");
            out.push_str(&text);
            out.push('\n');
        } else {
            if !out.is_empty() {
                out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
            }
            out.push_str(&text);
        }
    }

    fn into_bi(self) -> Bi {
        let mut bi = Bi::default();
        for (lang, text) in self.texts {
            bi.put(&lang, text.trim().to_string());
        }
        bi
    }
}

/// AppStream XML de Flathub, lu en flux: le fichier entier fait 54 Mo.
fn parse_flathub(source: impl BufRead) -> Vec<Raw> {
    use quick_xml::events::Event;

    struct Open {
        tag: String,
        lang: String,
        /// Attribut utile selon l'element: type, key ou version.
        attr: String,
        width: u32,
    }

    let mut reader = quick_xml::Reader::from_reader(source);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut text = String::new();
    // Composant en cours; None quand il ne nous interesse pas (moteurs,
    // extensions...).
    let mut cur: Option<Raw> = None;
    let mut rich = Rich::default();
    let mut shot: Option<(Shot, u32)> = None;
    let mut releases = 0usize;

    loop {
        buf.clear();
        let event = match reader.read_event_into(&mut buf) {
            Ok(e) => e,
            // Fichier tronque ou abime: on garde ce qui a ete lu.
            Err(_) => break,
        };
        match event {
            Event::Eof => break,
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(event, Event::Empty(_));
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let mut open = Open { tag, lang: String::new(), attr: String::new(), width: 0 };
                let mut timestamp = 0i64;
                for a in e.attributes().flatten() {
                    let value = || String::from_utf8_lossy(&a.value).into_owned();
                    match a.key.as_ref() {
                        b"xml:lang" => open.lang = value(),
                        b"type" if open.tag != "release" => open.attr = value(),
                        b"key" | b"version" => open.attr = value(),
                        b"width" => open.width = value().parse().unwrap_or(0),
                        b"timestamp" => timestamp = value().parse().unwrap_or(0),
                        _ => {}
                    }
                }
                match open.tag.as_str() {
                    "component" => {
                        cur = matches!(open.attr.as_str(), "desktop-application" | "desktop").then(|| Raw {
                            key: String::new(),
                            entry: Entry::default(),
                            details: Details::default(),
                        });
                        releases = 0;
                        stack.clear();
                    }
                    "description" => rich = Rich::default(),
                    "screenshot" => shot = Some(Default::default()),
                    "release" => {
                        releases += 1;
                        if let (1, Some(c)) = (releases, cur.as_mut()) {
                            c.entry.version = open.attr.clone();
                            c.details.released = timestamp;
                        }
                    }
                    _ => {}
                }
                if !matches!(open.tag.as_str(), "em" | "code") {
                    text.clear();
                }
                if !empty {
                    stack.push(open);
                }
            }
            Event::Text(t) if cur.is_some() => text.push_str(&t.decode().unwrap_or_default()),
            Event::CData(t) if cur.is_some() => text.push_str(&String::from_utf8_lossy(&t)),
            Event::GeneralRef(r) if cur.is_some() => {
                if let Ok(Some(c)) = r.resolve_char_ref() {
                    text.push(c);
                } else {
                    text.push_str(match r.decode().unwrap_or_default().as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => "",
                    });
                }
            }
            Event::End(_) => {
                let Some(open) = stack.pop() else { continue };
                if open.tag == "component" {
                    if let Some(c) = cur.take() {
                        if !c.entry.flatpak.is_empty() {
                            out.push(c);
                        }
                    }
                    continue;
                }
                let Some(c) = cur.as_mut() else { continue };
                let parent = stack.last().map(|o| o.tag.as_str()).unwrap_or("");
                // `<em>` et `<code>` au fil du texte: rien a faire, leur
                // contenu est deja dans `text`.
                if matches!(open.tag.as_str(), "em" | "code") {
                    continue;
                }
                let value = squeeze(&text);
                match (parent, open.tag.as_str()) {
                    ("component", "id") => c.key = merge_key(&value),
                    ("component", "name") => c.entry.name.put(&open.lang, value),
                    ("component", "summary") => c.entry.summary.put(&open.lang, value),
                    ("component", "project_license") => c.details.license = value,
                    ("component", "url") if open.attr == "homepage" => c.details.homepage = value,
                    ("component", "bundle") if open.attr == "flatpak" => {
                        // app/ID/ARCH/BRANCHE: l'identifiant a installer.
                        if let Some(id) = value.strip_prefix("app/").and_then(|v| v.split('/').next()) {
                            c.entry.flatpak = id.to_string();
                        }
                    }
                    ("component", "icon") if open.attr == "stock" => c.entry.stock_icon = value,
                    ("developer", "name") | ("component", "developer_name") if open.lang.is_empty() => {
                        c.entry.developer = value
                    }
                    ("categories", "category") => add_category(&mut c.entry, &value),
                    ("keywords", "keyword") if matches!(open.lang.as_str(), "" | "fr" | "fr_CA" | "fr-CA") => {
                        c.entry.keywords.push_str(&value);
                        c.entry.keywords.push(' ');
                    }
                    ("custom", "value") if open.attr == "flathub::verification::verified" => {
                        c.entry.verified = value == "true"
                    }
                    ("screenshot", "caption") => {
                        if let Some((s, _)) = shot.as_mut() {
                            s.caption.put(&open.lang, value);
                        }
                    }
                    ("screenshot", "image") => {
                        if let Some(s) = shot.as_mut() {
                            better_image(s, value, open.width);
                        }
                    }
                    ("screenshots", "screenshot") => {
                        if let Some((s, _)) = shot.take() {
                            if !s.url.is_empty() && c.details.shots.len() < MAX_SHOTS {
                                c.details.shots.push(s);
                            }
                        }
                    }
                    ("description" | "ul" | "ol", "p" | "li") => {
                        // La langue est sur l'element, ou sur un parent.
                        let lang = std::iter::once(&open)
                            .chain(stack.iter().rev())
                            .map(|o| o.lang.as_str())
                            .find(|l| !l.is_empty())
                            .unwrap_or("");
                        rich.block(lang, &open.tag, &value);
                    }
                    ("component", "description") => {
                        for (lang, t) in std::mem::take(&mut rich).texts {
                            c.details.description.put(&lang, t.trim().to_string());
                        }
                    }
                    ("release", "description") if releases == 1 => {
                        for (lang, t) in std::mem::take(&mut rich).texts {
                            c.details.notes.put(&lang, t.trim().to_string());
                        }
                    }
                    _ => {}
                }
                text.clear();
            }
            _ => {}
        }
    }
    out
}

fn add_category(entry: &mut Entry, name: &str) {
    if let Some(cat) = Category::from_freedesktop(name) {
        if !entry.categories.contains(&cat) {
            entry.categories.push(cat);
        }
    }
}

/// Garde la capture la plus proche de 752 px de large: nette dans la fiche,
/// dix fois plus legere que l'originale.
fn better_image(best: &mut (Shot, u32), url: String, width: u32) {
    let far = |w: u32| w.abs_diff(752);
    if best.0.url.is_empty() || far(width) < far(best.1) {
        best.0.url = url;
        best.1 = width;
    }
}

/// DEP-11 de Debian: un document YAML par composant.
fn parse_debian(mut source: impl BufRead) -> Vec<Raw> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Component {
        #[serde(rename = "ID")]
        id: String,
        #[serde(rename = "Package")]
        package: String,
        #[serde(rename = "Name")]
        name: BTreeMap<String, String>,
        #[serde(rename = "Summary")]
        summary: BTreeMap<String, String>,
        #[serde(rename = "Description")]
        description: BTreeMap<String, String>,
        #[serde(rename = "Keywords")]
        keywords: BTreeMap<String, Vec<String>>,
        #[serde(rename = "Categories")]
        categories: Vec<String>,
        #[serde(rename = "ProjectLicense")]
        license: String,
        #[serde(rename = "Url")]
        url: BTreeMap<String, String>,
        #[serde(rename = "Icon")]
        icon: Icon,
        #[serde(rename = "Screenshots")]
        screenshots: Vec<Screenshot>,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Icon {
        cached: Vec<Cached>,
        stock: String,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Cached {
        name: String,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Screenshot {
        caption: BTreeMap<String, String>,
        thumbnails: Vec<Image>,
        #[serde(rename = "source-image")]
        source: Image,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Image {
        url: String,
        width: u32,
    }

    let bi = |map: BTreeMap<String, String>, html: bool| {
        let mut bi = Bi::default();
        for (lang, text) in map {
            if matches!(lang.as_str(), "C" | "fr" | "fr-CA" | "fr_CA") {
                bi.put(&lang, if html { html_text(&text) } else { squeeze(&text) });
            }
        }
        bi
    };

    let mut out = Vec::new();
    let mut media = String::new();
    let mut doc = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        // Fin du fichier, ou donnees abimees: on garde ce qui a ete lu.
        let more = source.read_line(&mut line).is_ok_and(|n| n > 0);
        if more && line.trim_end() != "---" {
            if let Some(url) = line.strip_prefix("MediaBaseUrl:") {
                media = url.trim().trim_matches(['\'', '"']).to_string();
            }
            doc.push_str(&line);
            continue;
        }
        // Les autres composants (polices, codecs, micrologiciels) ne sont pas
        // des applications: inutile de les analyser.
        if doc.contains("Type: desktop-application\n") {
            if let Ok(c) = serde_yaml_ng::from_str::<Component>(&doc) {
                let mut entry = Entry {
                    deb: c.package,
                    name: bi(c.name, false),
                    summary: bi(c.summary, false),
                    deb_icon: c.icon.cached.into_iter().next().map(|i| i.name).unwrap_or_default(),
                    stock_icon: c.icon.stock,
                    ..Default::default()
                };
                for (lang, words) in c.keywords {
                    if matches!(lang.as_str(), "C" | "fr" | "fr-CA") {
                        entry.keywords.push_str(&words.join(" "));
                        entry.keywords.push(' ');
                    }
                }
                for name in &c.categories {
                    add_category(&mut entry, name);
                }
                let mut shots = Vec::new();
                for s in c.screenshots.into_iter().take(MAX_SHOTS) {
                    let mut best = (Shot { url: String::new(), caption: bi(s.caption, false) }, 0);
                    for image in s.thumbnails.into_iter().chain([s.source]) {
                        if !image.url.is_empty() {
                            better_image(&mut best, image.url, image.width);
                        }
                    }
                    if !best.0.url.is_empty() {
                        if !best.0.url.contains("://") {
                            best.0.url = format!("{}/{}", media.trim_end_matches('/'), best.0.url);
                        }
                        shots.push(best.0);
                    }
                }
                let details = Details {
                    description: bi(c.description, true),
                    shots,
                    license: c.license,
                    homepage: c.url.get("homepage").cloned().unwrap_or_default(),
                    ..Default::default()
                };
                if !entry.deb.is_empty() {
                    out.push(Raw { key: merge_key(&c.id), entry, details });
                }
            }
        }
        doc.clear();
        if !more {
            break;
        }
    }
    out
}

/// Description DEP-11: le HTML reduit d'AppStream, dans une chaine.
fn html_text(html: &str) -> String {
    let mut rich = Rich::default();
    let mut text = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let Some(len) = rest[start..].find('>') else { break };
        let tag = &rest[start + 1..start + len];
        match tag {
            "/p" | "/li" => {
                rich.block("C", &tag[1..], &unescape(&text));
                text.clear();
            }
            "p" | "li" | "ul" | "ol" | "/ul" | "/ol" => text.clear(),
            _ => {}
        }
        rest = &rest[start + len + 1..];
    }
    if rich.texts.is_empty() {
        return unescape(&squeeze(html));
    }
    rich.into_bi().en
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0"?><components version="0.8">
<component type="desktop-application"><id>org.videolan.VLC.desktop</id>
 <name xml:lang="ar">x</name><name>VLC</name><summary>Media player &amp; more</summary>
 <developer id="v"><name>VideoLAN</name></developer>
 <description><p>Plays <em>most</em>
   files.</p><ul><li>One</li><li>Two</li></ul></description>
 <url type="bugtracker">https://bug</url><url type="homepage">https://www.videolan.org/</url>
 <icon type="stock">vlc</icon><project_license>GPL-2.0</project_license>
 <categories><category>AudioVideo</category><category>Player</category></categories>
 <keywords><keyword>Movie</keyword><keyword xml:lang="fr">Film</keyword><keyword xml:lang="de">Kino</keyword></keywords>
 <screenshots><screenshot><caption>Main</caption><caption xml:lang="fr">Principale</caption>
  <image type="source" width="1920">https://dl/orig.png</image><image type="thumbnail" width="752">https://dl/752.png</image>
  <image type="thumbnail" width="224">https://dl/224.png</image></screenshot></screenshots>
 <releases><release timestamp="1700000000" type="stable" version="3.0.21"><description><p>Fixes</p><p xml:lang="fr">Correctifs</p></description></release>
  <release timestamp="1600000000" version="3.0.20"><description><p>Old</p></description></release></releases>
 <custom><value key="flathub::verification::verified">true</value></custom>
 <bundle type="flatpak" runtime="org.kde.Platform/x86_64/5">app/org.videolan.VLC/x86_64/stable</bundle>
</component>
<component type="runtime"><id>org.kde.Platform</id><name>KDE</name><bundle type="flatpak">runtime/org.kde.Platform/x86_64/6</bundle></component>
<component type="desktop-application"><id>org.kde.krita</id><name>Krita</name><name xml:lang="fr">Krita</name>
 <description xml:lang="fr"><p>Peindre</p></description><description><p>Paint</p></description>
 <bundle type="flatpak">app/org.kde.krita/x86_64/stable</bundle></component>
</components>"#;

    const YAML: &str = "---\nFile: DEP-11\nMediaBaseUrl: https://media/trixie\n---\nType: desktop-application\nID: org.videolan.vlc\nPackage: vlc\nName:\n  C: VLC\n  fr: Lecteur VLC\nSummary:\n  C: Player\n  fr: Lecteur multimédia\n  de: Spieler\nDescription:\n  C: <p>Plays</p>\n  fr: >-\n    <p>Lit &quot;tout&quot;</p>\n\n    <ul><li>Films</li><li>Musique</li></ul>\nIcon:\n  cached:\n  - name: vlc_vlc.png\n    width: 64\n  stock: vlc\nCategories:\n- AudioVideo\n---\nType: font\nID: org.x.font\nPackage: fonts-x\n---\nType: desktop-application\nID: kate.desktop\nPackage: kate\nName:\n  C: Kate\nSummary:\n  C: Editor\nCategories:\n- Utility\nScreenshots:\n- default: true\n  thumbnails:\n  - url: k/752.png\n    width: 752\n  source-image:\n    url: k/orig.png\n    width: 1600\n";

    fn catalog() -> Catalog {
        let dir = std::env::temp_dir().join(format!("auxinux-cat-{}-{:?}", std::process::id(), std::thread::current().id()));
        let built = merge(parse_flathub(XML.as_bytes()), parse_debian(YAML.as_bytes()));
        write_cache(&dir, "essai", built, true)
    }

    #[test]
    fn flathub_components_are_read() {
        let raws = parse_flathub(XML.as_bytes());
        assert_eq!(raws.len(), 2, "le moteur (runtime) n'est pas une application");
        let (e, d) = (&raws[0].entry, &raws[0].details);
        assert_eq!(e.flatpak, "org.videolan.VLC", "identifiant du paquet, pas du composant");
        assert_eq!(e.name.en, "VLC");
        assert_eq!(e.summary.en, "Media player & more");
        assert_eq!(e.developer, "VideoLAN");
        assert_eq!(e.version, "3.0.21", "la premiere version listee est la plus recente");
        assert!(e.verified);
        assert_eq!(e.categories, vec![Category::Multimedia]);
        assert_eq!(e.keywords, "Movie Film ");
        assert_eq!(d.description.en, "Plays most files.\n• One\n• Two");
        assert_eq!(d.homepage, "https://www.videolan.org/");
        assert_eq!(d.shots.len(), 1);
        assert_eq!(d.shots[0].url, "https://dl/752.png");
        assert_eq!(d.shots[0].caption.fr, "Principale");
        assert_eq!(d.notes, Bi { fr: "Correctifs".into(), en: "Fixes".into() });
        assert_eq!(d.released, 1_700_000_000);
        assert_eq!(raws[1].details.description, Bi { fr: "Peindre".into(), en: "Paint".into() });
    }

    #[test]
    fn debian_components_are_read() {
        let raws = parse_debian(YAML.as_bytes());
        assert_eq!(raws.len(), 2, "une police n'est pas une application");
        assert_eq!(raws[0].entry.name.fr, "Lecteur VLC");
        assert_eq!(raws[0].details.description.fr, "Lit \"tout\"\n• Films\n• Musique");
        assert_eq!(raws[1].key, "kate", "« .desktop » retire");
        assert_eq!(raws[1].details.shots[0].url, "https://media/trixie/k/752.png");
    }

    #[test]
    fn both_sources_make_one_entry_and_debian_brings_its_french() {
        let c = catalog();
        assert_eq!(c.entries.len(), 3);
        let vlc = c.flatpak("org.videolan.VLC").unwrap();
        assert_eq!(vlc.deb, "vlc");
        assert_eq!(vlc.summary.fr, "Lecteur multimédia");
        assert_eq!(c.deb("vlc").unwrap(), vlc);
        assert!(c.details(vlc).description.fr.starts_with("Lit \"tout\""));
        assert!(c.deb("kate").unwrap().flatpak.is_empty());
    }

    #[test]
    fn search_ignores_accents_and_ranks_names_first() {
        let c = catalog();
        assert_eq!(c.search("MULTIMEDIA")[0].flatpak, "org.videolan.VLC");
        assert_eq!(c.search("vlc")[0].flatpak, "org.videolan.VLC");
        assert_eq!(c.search("lecteur multi").len(), 1);
        // Aucune fiche n'a les deux mots: celles qui en ont un, a defaut.
        assert_eq!(c.search("lecteur absent").len(), 1);
        assert!(c.search("absent introuvable").is_empty());
        assert!(c.search("un de").is_empty(), "les petits mots ne trouvent pas tout");
        assert!(c.search("  ").is_empty());
        assert_eq!(c.category(Category::Utilities)[0].deb, "kate");
    }

    #[test]
    fn the_cache_is_read_back_and_belongs_to_its_sources() {
        let c = catalog();
        let dir = c.details.parent().unwrap().to_path_buf();
        let again = read_cache(&dir, "essai", true).expect("cache lisible");
        assert_eq!(again.entries, c.entries);
        assert_eq!(again.details(&again.entries[0]), c.details(&c.entries[0]));
        assert!(read_cache(&dir, "autre", true).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn truncated_sources_keep_what_was_read() {
        let cut = &XML[..XML.find("<component type=\"runtime\"").unwrap() + 60];
        assert_eq!(parse_flathub(cut.as_bytes()).len(), 1);
        assert!(parse_flathub("pas du xml".as_bytes()).is_empty());
        assert!(parse_debian("\u{0}\u{1}".as_bytes()).is_empty());
    }

    #[test]
    fn missing_language_falls_back_to_the_other() {
        let only_en = Bi { fr: String::new(), en: "Editor".into() };
        assert_eq!(only_en.get(false), "Editor");
        assert_eq!(only_en.get(true), "Editor");
        assert!(!only_en.has_both());
    }

    #[test]
    fn an_icon_name_never_leaves_the_icon_folders() {
        assert_eq!(theme_icon("../../etc/passwd"), None);
        assert_eq!(theme_icon(""), None);
        assert_eq!(theme_icon("/absent.png"), None);
    }
}
