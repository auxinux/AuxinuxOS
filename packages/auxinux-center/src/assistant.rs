//! Assistant de premier demarrage: le choix des applications.
//!
//! Decision d'aporler (2026-10-02): l'image n'impose plus aucune application
//! d'usage. « Notre valeur de vie privee, de libre choix et de liberte, on ne
//! la respecte pas a 100 %: nous imposons plein de logiciels des le depart. »
//! L'installation est un socle -- systeme, KDE Plasma, couche Windows -- et cet
//! assistant demande, au premier demarrage, ce que la personne veut:
//! navigateur, lecteur multimedia, profil d'usage avec ses applications
//! suggerees, outils de vie privee. Il se relance a tout moment depuis le
//! centre de controle.
//!
//! La bureautique n'est pas une question: depuis la 0.7.0 (decision
//! d'aporler, 2026-12-15), LibreOffice en Flatpak est installe pour tout le
//! monde, comme Bottles. Il remplace AuxiOffice, qui etait dans l'image.
//!
//! Flatpak d'abord (arbitrage du 2026-10-02): versions recentes, isolees,
//! desinstallables sans toucher au systeme. Une exception, voulue: Brave
//! Origin, le navigateur coche d'avance depuis la 0.7.0. Brave ne le publie
//! PAS sur Flathub (la demande com.brave.Origin y attend son accord); il vient
//! donc du depot officiel de Brave, en DEB. Ce depot n'est active qu'a ce
//! moment-la (auxinux-assistant-apply --brave-origin). Brave Origin lit la
//! politique de confidentialite geree de /etc/brave/policies/managed, comme
//! Brave. Brave lui-meme reste propose, en Flatpak (com.brave.Browser).
//!
//! Ce module ne depend pas de l'interface: le catalogue, le plan
//! d'installation et la regle du premier demarrage sont testes par
//! `cargo test --no-default-features`.

use crate::lang::{text, Text};
use crate::model::ActionResult;

/// Programme privilegie qui applique la selection (voir
/// helper/auxinux-assistant-apply).
pub const APPLY_HELPER: &str = "/usr/libexec/auxinux/auxinux-assistant-apply";

/// D'ou vient une application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Flatpak,
    /// Brave Origin: depot officiel de Brave (DEB), active a la demande par
    /// l'assistant.
    BraveOrigin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct App {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: Text,
    pub source: Source,
}

const fn flatpak(id: &'static str, name: &'static str, summary: Text) -> App {
    App { id, name, summary, source: Source::Flatpak }
}

/// LibreOffice, la suite bureautique d'AuxiNux OS depuis la 0.7.0 (Flathub,
/// x86_64 et aarch64).
pub const LIBREOFFICE: App = flatpak(
    "org.libreoffice.LibreOffice",
    "LibreOffice",
    text(
        "Suite bureautique: textes, tableurs, présentations",
        "Office suite: documents, spreadsheets, presentations"
    ),
);

/// Installees pour TOUT LE MONDE, quels que soient les choix: LibreOffice
/// (0.7.0), et Bottles, qui fait tourner les applications Windows, chacune
/// dans son espace, avec Proton-GE et DXVK (decision d'aporler: « Wine et la
/// couche Proton sont installes peu importe »). Wine lui-meme est dans l'image
/// (couche-windows.txt).
pub const TOUJOURS: [App; 2] = [
    LIBREOFFICE,
    flatpak(
        "com.usebottles.bottles",
        "Bottles",
        text(
            "Applications Windows, chacune dans son espace isolé (Proton, DXVK)",
            "Windows applications, each in its own isolated space (Proton, DXVK)"
        ),
    ),
];

/// Sans couche Windows: LibreOffice seul.
const TOUJOURS_SANS_WINDOWS: [App; 1] = [LIBREOFFICE];

/// La couche Windows (Wine, Bottles, Proton, et donc les jeux Steam) n'existe
/// que sur x86_64. Sur l'Edition ARM (aarch64), Bottles n'est pas impose et le
/// profil Jeu n'est pas propose: ils meneraient a des programmes Windows qui
/// ne peuvent pas tourner.
pub fn couche_windows() -> bool {
    couche_windows_pour(std::env::consts::ARCH)
}

/// `couche_windows` pour une architecture donnee (`std::env::consts::ARCH`).
pub fn couche_windows_pour(arch: &str) -> bool {
    arch == "x86_64"
}

/// Applications installees quels que soient les choix, sur cette architecture.
pub fn toujours_pour(arch: &str) -> &'static [App] {
    if couche_windows_pour(arch) {
        &TOUJOURS
    } else {
        &TOUJOURS_SANS_WINDOWS
    }
}

/// Brave Origin en tete: c'est le navigateur coche d'avance (0.7.0).
pub const NAVIGATEURS: [App; 6] = [
    App {
        id: "brave-origin",
        name: "Brave Origin",
        summary: text(
            "Brave épuré, sans portefeuille ni récompenses; télémétrie coupée par AuxiNux",
            "Slimmed-down Brave, no wallet or rewards; telemetry turned off by AuxiNux"
        ),
        source: Source::BraveOrigin,
    },
    flatpak("org.mozilla.firefox", "Firefox", text(
        "Navigateur libre de la fondation Mozilla",
        "Free browser from the Mozilla foundation"
    )),
    flatpak(
        "com.brave.Browser",
        "Brave",
        text(
            "Bloqueur de publicités intégré; télémétrie coupée par AuxiNux",
            "Built-in ad blocker; telemetry turned off by AuxiNux"
        ),
    ),
    flatpak(
        "io.gitlab.librewolf-community",
        "LibreWolf",
        text("Firefox durci pour la vie privée", "Firefox hardened for privacy"),
    ),
    flatpak("org.chromium.Chromium", "Chromium", text(
        "Version libre du moteur de Chrome",
        "Free version of the Chrome engine"
    )),
    flatpak("com.vivaldi.Vivaldi", "Vivaldi", text(
        "Navigateur très personnalisable",
        "Highly customisable browser"
    )),
];

/// VLC en tete: c'est le lecteur que le projet recommande.
pub const LECTEURS: [App; 3] = [
    flatpak("org.videolan.VLC", "VLC", text(
        "Lit à peu près tout (recommandé)",
        "Plays almost anything (recommended)"
    )),
    flatpak("org.kde.haruna", "Haruna", text("Lecteur vidéo de KDE", "KDE video player")),
    flatpak("io.mpv.Mpv", "mpv", text("Lecteur minimaliste", "Minimalist player")),
];

pub const VIE_PRIVEE: [App; 5] = [
    flatpak("org.keepassxc.KeePassXC", "KeePassXC", text(
        "Coffre-fort de mots de passe, hors ligne",
        "Password vault, offline"
    )),
    flatpak("org.kde.kleopatra", "Kleopatra", text(
        "Chiffrement et signature (OpenPGP)",
        "Encryption and signatures (OpenPGP)"
    )),
    flatpak("org.onionshare.OnionShare", "OnionShare", text(
        "Partage de fichiers anonyme par Tor",
        "Anonymous file sharing over Tor"
    )),
    flatpak(
        "io.gitlab.metadatacleaner.metadatacleaner",
        "Metadata Cleaner",
        text(
            "Retire les métadonnées des photos et documents",
            "Removes metadata from photos and documents"
        ),
    ),
    flatpak("org.bleachbit.BleachBit", "BleachBit", text(
        "Efface les traces et fichiers temporaires",
        "Erases traces and temporary files"
    )),
];

/// Profil d'usage (les trois profils d'auxinux-profile).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profil {
    Bureautique,
    Multimedia,
    Jeu,
}

impl Profil {
    pub const TOUS: [Profil; 3] = [Profil::Bureautique, Profil::Multimedia, Profil::Jeu];
    /// Sans couche Windows (Edition ARM): pas de profil Jeu dans l'assistant.
    const SANS_JEU: [Profil; 2] = [Profil::Bureautique, Profil::Multimedia];

    /// Profils proposes par l'assistant sur cette machine.
    pub fn proposes() -> &'static [Profil] {
        Self::proposes_pour(std::env::consts::ARCH)
    }

    /// `proposes` pour une architecture donnee.
    pub fn proposes_pour(arch: &str) -> &'static [Profil] {
        if couche_windows_pour(arch) {
            &Self::TOUS
        } else {
            &Self::SANS_JEU
        }
    }

    /// Nom compris par `auxinux-profile set`.
    pub fn id(self) -> &'static str {
        match self {
            Profil::Bureautique => "bureautique",
            Profil::Multimedia => "multimedia",
            Profil::Jeu => "gaming",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Profil::Bureautique => t!("Bureautique", "Office"),
            Profil::Multimedia => t!("Multimédia", "Multimedia"),
            Profil::Jeu => t!("Jeu", "Gaming"),
        }
    }

    /// Applications suggerees, et si elles sont cochees d'avance. Cochees:
    /// celles que l'image installait d'office pour cet usage avant le
    /// 2026-10-02. Les autres sont proposees, decochees.
    ///
    /// Steam est DECOCHE: il collecte pour son compte, et docs/privacy-stance.md
    /// engage le projet a ce que son installation soit un acte explicite --
    /// « jamais une case pre-cochee ».
    pub fn suggestions(self) -> &'static [(App, bool)] {
        // Thunderbird revient en 0.7.0: AuxiMail n'est plus dans l'image.
        // Coche, comme ce que l'image fournissait pour cet usage.
        const BUREAUTIQUE: [(App, bool); 3] = [
            (flatpak("org.mozilla.thunderbird", "Thunderbird", text(
                "Courrier, agenda et contacts",
                "Mail, calendar and contacts"
            )), true),
            (flatpak("org.gnome.SimpleScan", "Simple Scan", text(
                "Numériser des documents",
                "Scan documents"
            )), true),
            (flatpak("com.github.xournalpp.xournalpp", "Xournal++", text(
                "Annoter des PDF, prendre des notes",
                "Annotate PDFs, take notes"
            )), false),
        ];
        const MULTIMEDIA: [(App, bool); 6] = [
            (flatpak("org.kde.elisa", "Elisa", text(
                "Lecteur de musique de KDE",
                "KDE music player"
            )), true),
            (flatpak("org.kde.kdenlive", "Kdenlive", text("Montage vidéo", "Video editing")), true),
            (flatpak("org.audacityteam.Audacity", "Audacity", text(
                "Édition audio",
                "Audio editing"
            )), true),
            (flatpak("org.gimp.GIMP", "GIMP", text("Retouche d'images", "Image editing")), true),
            (flatpak("org.kde.krita", "Krita", text(
                "Peinture et illustration",
                "Painting and illustration"
            )), false),
            (flatpak("com.obsproject.Studio", "OBS Studio", text(
                "Enregistrement et diffusion d'écran",
                "Screen recording and streaming"
            )), false),
        ];
        const JEU: [(App, bool); 4] = [
            (flatpak("com.valvesoftware.Steam", "Steam", text(
                "Jeux Steam, avec Proton pour les jeux Windows",
                "Steam games, with Proton for Windows games"
            )), false),
            (flatpak("com.heroicgameslauncher.hgl", "Heroic", text(
                "Jeux Epic, GOG et Amazon",
                "Epic, GOG and Amazon games"
            )), true),
            (flatpak("net.lutris.Lutris", "Lutris", text(
                "Lanceur pour tous les autres jeux",
                "Launcher for all other games"
            )), false),
            (flatpak("net.davidotek.pupgui2", "ProtonUp-Qt", text(
                "Versions supplémentaires de Proton",
                "Extra versions of Proton"
            )), false),
        ];
        match self {
            Profil::Bureautique => &BUREAUTIQUE,
            Profil::Multimedia => &MULTIMEDIA,
            Profil::Jeu => &JEU,
        }
    }
}

/// Ce que la personne a choisi dans l'assistant.
#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    /// Index dans NAVIGATEURS; `None` = aucun pour l'instant.
    pub navigateur: Option<usize>,
    /// Index dans LECTEURS; `None` = aucun.
    pub lecteur: Option<usize>,
    pub profil: Profil,
    /// Une case par suggestion du profil, dans l'ordre de `suggestions()`.
    pub suggestions: Vec<bool>,
    /// Une case par entree de VIE_PRIVEE.
    pub vie_privee: Vec<bool>,
}

impl Default for Selection {
    /// Les valeurs proposees d'avance. Brave Origin (decision d'aporler,
    /// 2026-12-15; Firefox avant la 0.7.0); VLC parce que c'est le lecteur
    /// recommande; les outils de vie privee coches, comme convenu. Tout se
    /// decoche.
    fn default() -> Self {
        let profil = Profil::Bureautique;
        Selection {
            navigateur: Some(0),
            lecteur: Some(0),
            profil,
            suggestions: defaults_for(profil),
            vie_privee: vec![true; VIE_PRIVEE.len()],
        }
    }
}

impl Selection {
    /// Change de profil et repart de ses cases par defaut: les cases d'un
    /// autre profil n'ont pas de sens pour celui-ci.
    pub fn set_profil(&mut self, profil: Profil) {
        if self.profil != profil {
            self.profil = profil;
            self.suggestions = defaults_for(profil);
        }
    }

    /// Toutes les applications qui seront installees, dans l'ordre affiche
    /// par le recapitulatif.
    pub fn applications(&self) -> Vec<App> {
        self.applications_pour(std::env::consts::ARCH)
    }

    /// `applications` pour une architecture donnee: sans couche Windows,
    /// Bottles n'est pas ajoute d'office.
    pub fn applications_pour(&self, arch: &str) -> Vec<App> {
        let mut apps = Vec::new();
        if let Some(app) = self.navigateur.and_then(|i| NAVIGATEURS.get(i)) {
            apps.push(*app);
        }
        if let Some(app) = self.lecteur.and_then(|i| LECTEURS.get(i)) {
            apps.push(*app);
        }
        for ((app, _), chosen) in self.profil.suggestions().iter().zip(&self.suggestions) {
            if *chosen {
                apps.push(*app);
            }
        }
        for (app, chosen) in VIE_PRIVEE.iter().zip(&self.vie_privee) {
            if *chosen {
                apps.push(*app);
            }
        }
        apps.extend_from_slice(toujours_pour(arch));
        // Une meme application ne doit pas etre installee deux fois si deux
        // etapes la proposent un jour.
        let mut seen = std::collections::HashSet::new();
        apps.retain(|app| seen.insert(app.id));
        apps
    }

    /// Arguments de auxinux-assistant-apply.
    pub fn helper_args(&self) -> Vec<String> {
        let mut args = vec!["--profil".to_string(), self.profil.id().to_string()];
        args.extend(self.app_args());
        args
    }

    /// Les applications seules, sans le profil: l'installateur ecrit le
    /// profil lui-meme (`auxinux-profile set` reglerait le systeme EN COURS,
    /// c'est-a-dire le live).
    pub fn app_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        for app in self.applications() {
            match app.source {
                Source::BraveOrigin => args.push("--brave-origin".into()),
                Source::Flatpak => {
                    args.push("--flatpak".into());
                    args.push(app.id.into());
                }
            }
        }
        args
    }
}

impl App {
    /// Lanceur .desktop installe par cette application, et l'endroit ou il
    /// apparait une fois installee.
    pub fn desktop_file(&self) -> (String, std::path::PathBuf) {
        match self.source {
            // brave-origin.desktop, et non com.brave.Origin.desktop (NoDisplay,
            // pour les portails): c'est l'entree que Brave garde pour le
            // navigateur par defaut.
            Source::BraveOrigin => (
                "brave-origin.desktop".into(),
                "/usr/share/applications/brave-origin.desktop".into(),
            ),
            Source::Flatpak => {
                let name = format!("{}.desktop", self.id);
                let path = std::path::Path::new("/var/lib/flatpak/exports/share/applications").join(&name);
                (name, path)
            }
        }
    }
}

fn defaults_for(profil: Profil) -> Vec<bool> {
    profil.suggestions().iter().map(|(_, on)| *on).collect()
}

/// Installe la selection: une seule invite d'autorisation, avancement transmis
/// ligne a ligne (voir progress.rs pour les lignes « auxinux-etape »).
pub fn apply(selection: &Selection, on_line: &mut dyn FnMut(&str)) -> ActionResult {
    let args = selection.helper_args();
    let mut full: Vec<&str> = vec![APPLY_HELPER];
    full.extend(args.iter().map(String::as_str));
    let result = crate::progress::privileged(&full, on_line, t!(
        "Vos applications sont installées",
        "Your applications are installed"
    ));
    // Le navigateur choisi devient celui du bureau (liens ouverts depuis les
    // applications, lanceur « navigateur » de la barre des taches). L'image
    // n'en declare plus aucun. Seulement s'il est REELLEMENT installe: une
    // autre application a pu echouer sans lui, et lui sans elles.
    if let Some(browser) = selection.navigateur.and_then(|i| NAVIGATEURS.get(i)) {
        let (desktop, path) = browser.desktop_file();
        if path.exists() {
            let out = crate::util::run("xdg-settings", &["set", "default-web-browser", &desktop]);
            on_line(&if out.ok {
                tf!("Navigateur par défaut: {}", "Default browser: {}", browser.name)
            } else {
                tf!(
                    "Impossible de déclarer {} comme navigateur par défaut: {}",
                    "Could not set {} as the default browser: {}",
                    browser.name, out.stderr.trim()
                )
            });
        }
    }
    if result.ok {
        let _ = mark_done();
    }
    result
}

/// Ce que l'installation de l'assistant a reellement donne, pour sa page
/// finale.
#[derive(Clone, Debug, PartialEq)]
pub struct Bilan {
    pub ok: bool,
    pub installees: Vec<&'static str>,
    pub echecs: Vec<&'static str>,
    /// Le changement de profil d'usage a echoue (« Echec pour: profil ... »).
    pub profil_echoue: bool,
    /// Message du resultat: l'explication de l'echec, s'il y en a un.
    pub message: String,
}

/// Bilan d'une installation terminee. En cas d'echec, chaque application est
/// jugee sur pieces (`installed`: son lanceur est-il la ?) plutot que sur le
/// texte d'erreur: le programme d'installation continue apres un echec, donc
/// une partie de la selection peut tres bien etre installee.
pub fn bilan(selection: &Selection, result: &ActionResult, installed: impl Fn(&App) -> bool) -> Bilan {
    let apps = selection.applications();
    let (installees, echecs): (Vec<&App>, Vec<&App>) = if result.ok {
        (apps.iter().collect(), Vec::new())
    } else {
        apps.iter().partition(|app| installed(app))
    };
    let profil_echoue = !result.ok
        && result
            .message
            .lines()
            .any(|l| l.trim_start().starts_with(t!(
                "Échec pour:",
                "Failed for:"
            )) && l.contains("profil "));
    Bilan {
        ok: result.ok,
        installees: installees.iter().map(|a| a.name).collect(),
        echecs: echecs.iter().map(|a| a.name).collect(),
        profil_echoue,
        message: result.message.clone(),
    }
}

// ---------------------------------------------------------------------------
// Premier demarrage
// ---------------------------------------------------------------------------

/// Fichier qui dit que l'assistant a ete termine ou passe pour ce compte.
pub fn done_marker() -> Option<std::path::PathBuf> {
    let config = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(dir) => std::path::PathBuf::from(dir),
        None => std::path::PathBuf::from(std::env::var_os("HOME")?).join(".config"),
    };
    Some(config.join("auxinux").join("assistant-termine"))
}

/// Marque l'assistant comme termine. Appele quand l'installation reussit, ou
/// quand la personne choisit « Passer »: dans les deux cas elle ne doit plus le
/// voir s'ouvrir a chaque session. Il reste dans le centre de controle.
pub fn mark_done() -> std::io::Result<()> {
    let path = done_marker().ok_or_else(|| std::io::Error::other(t!(
        "HOME inconnu",
        "HOME is unknown"
    )))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, b"")
}

/// Faut-il ouvrir l'assistant a l'ouverture de session ?
///
/// Non dans la session live: on y essaie le systeme, et tout ce qui serait
/// installe disparaitrait au redemarrage. Non plus une fois termine ou passe.
pub fn should_open_at_login(cmdline: &str, marker_exists: bool) -> bool {
    let live = cmdline.split_whitespace().any(|w| w == "boot=live");
    !live && !marker_exists
}

/// `should_open_at_login` sur l'etat reel de la machine.
pub fn open_at_login_now() -> bool {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let marker = done_marker().map(|p| p.exists()).unwrap_or(false);
    should_open_at_login(&cmdline, marker)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Catalogue de l'edition x86_64 (avec couche Windows), quelle que soit
    /// l'architecture qui execute les tests.
    fn ids(sel: &Selection) -> Vec<&'static str> {
        sel.applications_pour("x86_64").iter().map(|a| a.id).collect()
    }

    #[test]
    fn defaults_install_a_browser_vlc_privacy_tools_and_bottles() {
        let sel = Selection::default();
        let ids = ids(&sel);
        for expected in [
            "brave-origin",
            "org.libreoffice.LibreOffice",
            "org.mozilla.thunderbird",
            "org.videolan.VLC",
            "org.keepassxc.KeePassXC",
            "com.usebottles.bottles",
        ] {
            assert!(ids.contains(&expected), "{expected} manque: {ids:?}");
        }
        // Proposee mais decochee.
        assert!(!ids.contains(&"com.github.xournalpp.xournalpp"));
        // Un seul navigateur: Brave Origin, pas Firefox.
        assert!(!ids.contains(&"org.mozilla.firefox"));
    }

    #[test]
    fn arm_has_no_windows_layer_and_no_gaming_profile() {
        // Edition ARM (aarch64): ni Bottles impose, ni profil Jeu propose.
        let mut sel = Selection::default();
        sel.navigateur = None;
        sel.lecteur = None;
        sel.suggestions = vec![false; sel.suggestions.len()];
        sel.vie_privee = vec![false; VIE_PRIVEE.len()];
        let arm: Vec<_> = sel.applications_pour("aarch64").iter().map(|a| a.id).collect();
        assert_eq!(arm, vec!["org.libreoffice.LibreOffice"]);
        assert_eq!(ids(&sel), vec!["org.libreoffice.LibreOffice", "com.usebottles.bottles"]);
        assert!(!couche_windows_pour("aarch64"));
        assert!(couche_windows_pour("x86_64"));
        assert_eq!(Profil::proposes_pour("aarch64"), &[Profil::Bureautique, Profil::Multimedia]);
        assert!(!Profil::proposes_pour("aarch64").contains(&Profil::Jeu));
        assert_eq!(Profil::proposes_pour("x86_64"), &Profil::TOUS);
    }

    #[test]
    fn libreoffice_and_bottles_are_installed_even_when_everything_is_declined() {
        let sel = Selection {
            navigateur: None,
            lecteur: None,
            profil: Profil::Bureautique,
            suggestions: vec![false; 3],
            vie_privee: vec![false; VIE_PRIVEE.len()],
        };
        assert_eq!(ids(&sel), vec!["org.libreoffice.LibreOffice", "com.usebottles.bottles"]);
    }

    #[test]
    fn brave_origin_is_the_default_and_comes_from_brave_repository() {
        let sel = Selection::default();
        assert_eq!(NAVIGATEURS[sel.navigateur.unwrap()].name, "Brave Origin");
        let args = sel.helper_args();
        // Une option sans valeur: le helper active le depot et installe le
        // paquet brave-origin lui-meme (aucun nom de paquet ne vient de
        // l'interface).
        assert_eq!(args.iter().filter(|a| *a == "--brave-origin").count(), 1);
        assert!(!args.iter().any(|a| a == "brave-origin"));
        assert!(!args.iter().any(|a| a == "org.mozilla.firefox" || a == "com.brave.Browser"));
    }

    #[test]
    fn brave_stays_available_from_flathub() {
        let mut sel = Selection::default();
        sel.navigateur = NAVIGATEURS.iter().position(|a| a.name == "Brave");
        let args = sel.helper_args();
        let i = args.iter().position(|a| a == "com.brave.Browser").expect("Brave absent");
        assert_eq!(args[i - 1], "--flatpak");
        assert!(!args.iter().any(|a| a == "--brave-origin"));
    }

    #[test]
    fn changing_profile_resets_its_suggestions_and_sets_it() {
        let mut sel = Selection::default();
        sel.set_profil(Profil::Jeu);
        // Steam decoche d'avance (docs/privacy-stance.md), Heroic coche.
        assert_eq!(sel.suggestions, vec![false, true, false, false]);
        assert!(sel.helper_args().contains(&"org.libreoffice.LibreOffice".to_string()));
        let args = sel.helper_args();
        assert_eq!(&args[..2], &["--profil".to_string(), "gaming".to_string()]);
        assert!(!args.contains(&"com.valvesoftware.Steam".to_string()));
        sel.suggestions[0] = true;
        assert!(sel.helper_args().contains(&"com.valvesoftware.Steam".to_string()));
        // Thunderbird est une suggestion du profil Bureautique seulement.
        assert!(!args.contains(&"org.mozilla.thunderbird".to_string()));
    }

    #[test]
    fn every_flatpak_argument_follows_its_flag() {
        let args = Selection::default().helper_args();
        for (i, a) in args.iter().enumerate() {
            if a.contains('.') {
                assert_eq!(args[i - 1], "--flatpak", "{a} sans --flatpak");
            }
        }
    }

    #[test]
    fn catalog_ids_pass_the_helper_validation() {
        // Meme regle que valid_id() dans auxinux-assistant-apply: un
        // identifiant refuse ici ferait echouer toute l'installation.
        let valid = |id: &str| {
            let mut c = id.chars();
            c.next().is_some_and(|f| f.is_ascii_alphanumeric())
                && id.len() <= 255
                && id.chars().all(|ch| ch.is_ascii_alphanumeric() || ".+_:-".contains(ch))
        };
        let mut all: Vec<App> = NAVIGATEURS.to_vec();
        all.extend(LECTEURS);
        all.extend(VIE_PRIVEE);
        all.extend(TOUJOURS);
        for p in Profil::TOUS {
            all.extend(p.suggestions().iter().map(|(a, _)| *a));
        }
        for app in all {
            assert!(valid(app.id), "identifiant refuse par l'assistant: {}", app.id);
        }
    }

    #[test]
    fn browser_launchers_are_where_flatpak_and_brave_put_them() {
        let firefox = NAVIGATEURS.iter().find(|a| a.name == "Firefox").unwrap();
        let (name, path) = firefox.desktop_file();
        assert_eq!(name, "org.mozilla.firefox.desktop");
        assert!(path.starts_with("/var/lib/flatpak/exports/share/applications"));
        let origin = NAVIGATEURS.iter().find(|a| a.source == Source::BraveOrigin).unwrap();
        assert_eq!(
            origin.desktop_file(),
            ("brave-origin.desktop".to_string(), "/usr/share/applications/brave-origin.desktop".into())
        );
        let brave = NAVIGATEURS.iter().find(|a| a.name == "Brave").unwrap();
        assert_eq!(brave.desktop_file().0, "com.brave.Browser.desktop");
    }

    #[test]
    fn never_opens_in_the_live_session_nor_once_done() {
        let installed = "BOOT_IMAGE=/@/boot/vmlinuz root=UUID=x rootflags=subvol=@ rw";
        let live = "BOOT_IMAGE=/live/vmlinuz boot=live components quiet";
        assert!(should_open_at_login(installed, false));
        assert!(!should_open_at_login(installed, true));
        assert!(!should_open_at_login(live, false));
    }

    #[test]
    fn bilan_reussi_liste_toute_la_selection() {
        let sel = Selection::default();
        let b = bilan(&sel, &ActionResult::ok("ok"), |_| false);
        assert!(b.ok);
        assert!(b.echecs.is_empty());
        assert_eq!(b.installees.len(), sel.applications().len());
        assert_eq!(b.installees.contains(&"Bottles"), couche_windows());
    }

    #[test]
    fn bilan_echec_partiel_juge_chaque_application() {
        let sel = Selection::default();
        // VLC et non Bottles: le cas doit valoir aussi sur l'Edition ARM,
        // ou Bottles n'est pas dans la selection.
        let result = ActionResult::err("flatpak: erreur réseau\nÉchec pour: org.videolan.VLC");
        let b = bilan(&sel, &result, |app| app.name != "VLC");
        assert!(!b.ok);
        assert_eq!(b.echecs, vec!["VLC"]);
        assert!(!b.installees.contains(&"VLC"));
        assert!(!b.profil_echoue);
    }

    #[test]
    fn bilan_repere_l_echec_du_profil() {
        let result = ActionResult::err("Échec pour: profil gaming");
        let b = bilan(&Selection::default(), &result, |_| true);
        assert!(b.profil_echoue);
        assert!(b.echecs.is_empty());
    }
}
