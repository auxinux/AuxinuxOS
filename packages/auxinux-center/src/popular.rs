//! Applications les plus demandees: leur ordre dans les rayons, leur paquet
//! DEB, et un texte en francais ecrit par AuxiNux.
//!
//! Flathub n'a de resume en francais que pour une application sur cinq, et ce
//! sont rarement les plus connues (ni Firefox, ni Signal, ni LibreOffice). Ces
//! textes ne servent que si les auteurs n'en ont pas fourni: le jour ou une
//! fiche est traduite en amont, sa traduction passe devant.
//!
//! Champs vides: l'application a deja son francais; elle n'est ici que pour
//! son rang.

pub struct Popular {
    pub flatpak: &'static str,
    /// Paquet Debian de la meme application, vide s'il n'y en a pas.
    pub deb: &'static str,
    pub summary: &'static str,
    pub description: &'static str,
}

const fn p(flatpak: &'static str, deb: &'static str, summary: &'static str, description: &'static str) -> Popular {
    Popular { flatpak, deb, summary, description }
}

/// Mises en avant a l'ouverture de la page Applications, dans cet ordre.
/// (identifiant, nom: sert tant que le catalogue n'est pas telecharge).
pub const FEATURED: [(&str, &str); 18] = [
    ("org.mozilla.firefox", "Firefox"),
    ("org.libreoffice.LibreOffice", "LibreOffice"),
    ("org.videolan.VLC", "VLC"),
    ("org.mozilla.thunderbird", "Thunderbird"),
    ("org.gimp.GIMP", "GIMP"),
    ("org.signal.Signal", "Signal"),
    ("com.spotify.Client", "Spotify"),
    ("com.discordapp.Discord", "Discord"),
    ("com.valvesoftware.Steam", "Steam"),
    ("com.heroicgameslauncher.hgl", "Heroic"),
    ("org.keepassxc.KeePassXC", "KeePassXC"),
    ("com.obsproject.Studio", "OBS Studio"),
    ("org.kde.kdenlive", "Kdenlive"),
    ("org.kde.krita", "Krita"),
    ("org.inkscape.Inkscape", "Inkscape"),
    ("org.audacityteam.Audacity", "Audacity"),
    ("org.localsend.localsend_app", "LocalSend"),
    ("org.blender.Blender", "Blender"),
];

pub const POPULAR: &[Popular] = &[
    // --- Internet ---
    p("org.mozilla.firefox", "firefox-esr", "Navigateur web libre, rapide et respectueux de la vie privée",
      "Firefox est le navigateur libre de la fondation Mozilla. Il bloque d'office les traqueurs, retient vos mots de passe, traduit les pages sans les envoyer sur Internet et accepte des milliers d'extensions."),
    p("com.brave.Browser", "", "Navigateur web avec bloqueur de publicités intégré",
      "Brave est fondé sur Chromium: les sites et les extensions de Chrome y fonctionnent. Il bloque publicités et traqueurs sans extension. AuxiNux y coupe la télémétrie, le portefeuille et les récompenses."),
    p("org.chromium.Chromium", "chromium", "Navigateur web libre, base de Google Chrome",
      "Chromium est la version libre du navigateur dont Google Chrome est tiré, sans les ajouts de Google."),
    p("com.google.Chrome", "", "Navigateur web de Google",
      "Google Chrome, avec la synchronisation du compte Google. Logiciel propriétaire: Google y recueille des données d'utilisation."),
    p("io.gitlab.librewolf-community", "", "Firefox durci pour la vie privée",
      "LibreWolf est une version de Firefox sans télémétrie, avec un bloqueur de publicités et des réglages stricts dès l'installation. Certains sites peuvent demander un assouplissement."),
    p("org.torproject.torbrowser-launcher", "torbrowser-launcher", "Installe et lance le navigateur Tor",
      "Le navigateur Tor fait passer votre trafic par plusieurs relais: les sites ne voient pas d'où vous venez, et votre fournisseur ne voit pas où vous allez. Ce lanceur télécharge le navigateur, le vérifie et le tient à jour."),
    p("org.mozilla.thunderbird", "thunderbird", "Courrier, agenda et contacts",
      "Thunderbird réunit tous vos comptes de courriel dans une seule fenêtre, avec agenda, contacts et tâches. Il fonctionne avec Gmail, Outlook, votre fournisseur ou votre propre serveur, et sait chiffrer les messages."),
    p("org.signal.Signal", "", "Messagerie privée et chiffrée",
      "Messages, appels et groupes chiffrés de bout en bout: personne d'autre que vos correspondants ne peut les lire, pas même Signal. L'application se jumelle à votre téléphone, où Signal doit déjà être installé."),
    p("org.telegram.desktop", "telegram-desktop", "Messagerie rapide, synchronisée entre vos appareils",
      "Client officiel de Telegram: discussions, groupes, chaînes et envoi de gros fichiers. Attention: seules les « discussions secrètes » sont chiffrées de bout en bout."),
    p("com.discordapp.Discord", "", "Discussion vocale, vidéo et texte entre amis et communautés",
      "Salons de discussion, appels vocaux et partage d'écran, très utilisé pour jouer à plusieurs. Logiciel propriétaire."),
    p("us.zoom.Zoom", "", "Réunions et appels vidéo",
      "Client officiel de Zoom pour rejoindre ou organiser des réunions vidéo, avec partage d'écran. Logiciel propriétaire."),
    p("org.ferdium.Ferdium", "", "Toutes vos messageries dans une seule fenêtre",
      "Ferdium ouvre WhatsApp, Messenger, Teams, Gmail, Slack et des centaines d'autres services côte à côte, avec un seul lot de notifications."),
    p("org.qbittorrent.qBittorrent", "qbittorrent", "Téléchargement par BitTorrent, libre et sans publicité",
      "Client BitTorrent complet: recherche intégrée, priorités, limites de vitesse selon l'heure et commande à distance par le navigateur."),
    p("com.nextcloud.desktopclient.nextcloud", "nextcloud-desktop", "", ""),
    p("org.localsend.localsend_app", "", "Envoyer des fichiers aux appareils voisins, sans Internet",
      "LocalSend envoie photos, fichiers et textes d'un appareil à l'autre par le réseau de la maison, sans compte ni serveur. Il existe aussi pour Android, iPhone, Windows et macOS."),
    p("org.filezillaproject.Filezilla", "filezilla", "Transfert de fichiers par FTP et SFTP",
      "FileZilla transfère des fichiers entre votre ordinateur et un serveur, avec les deux côtés affichés en parallèle, la reprise des transferts et un carnet de sites."),
    p("org.remmina.Remmina", "remmina", "", ""),
    p("com.rustdesk.RustDesk", "", "Prendre la main sur un ordinateur à distance",
      "RustDesk affiche et commande un autre ordinateur, pour dépanner un proche ou retrouver le sien. Libre, il peut passer par votre propre serveur."),
    // --- Bureautique ---
    p("org.libreoffice.LibreOffice", "libreoffice", "Suite bureautique: textes, tableurs, présentations",
      "LibreOffice réunit un traitement de texte (Writer), un tableur (Calc), des présentations (Impress), des dessins (Draw) et des bases de données (Base). Il ouvre et enregistre les fichiers de Microsoft Office."),
    p("org.onlyoffice.desktopeditors", "", "Suite bureautique très proche de Microsoft Office",
      "ONLYOFFICE édite textes, tableurs, présentations et PDF dans une interface à rubans familière, avec une bonne fidélité aux fichiers Word, Excel et PowerPoint."),
    p("org.kde.okular", "okular", "Lecteur de PDF et de livres numériques",
      "Okular ouvre PDF, EPUB et bien d'autres formats, permet d'annoter, de surligner, de remplir les formulaires et de signer."),
    p("com.github.xournalpp.xournalpp", "xournalpp", "", ""),
    p("md.obsidian.Obsidian", "", "Prise de notes reliées entre elles",
      "Obsidian garde vos notes dans de simples fichiers Markdown, sur votre disque, et tisse des liens entre elles. Logiciel propriétaire, gratuit."),
    p("net.cozic.joplin_desktop", "", "Prise de notes et listes de tâches, avec synchronisation chiffrée",
      "Joplin classe vos notes en carnets et en étiquettes, accepte images et pièces jointes, et se synchronise par Nextcloud, Dropbox ou votre propre serveur, chiffré si vous le voulez."),
    p("org.zotero.Zotero", "", "Recueillir, classer et citer vos sources",
      "Zotero enregistre articles, livres et pages web depuis le navigateur, puis insère citations et bibliographies dans LibreOffice ou Word. Indispensable aux études."),
    p("com.calibre_ebook.calibre", "calibre", "", ""),
    p("org.gnucash.GnuCash", "gnucash", "", "GnuCash tient les comptes d'un ménage ou d'une petite entreprise: comptes bancaires, factures, budgets, placements et rapports, en partie double."),
    p("net.ankiweb.Anki", "anki", "Cartes de mémorisation intelligentes",
      "Anki vous fait réviser chaque carte juste avant que vous ne l'oubliiez. Langues, médecine, examens: des milliers de paquets de cartes sont partagés en ligne."),
    // --- Son et video ---
    p("org.videolan.VLC", "vlc", "Lecteur multimédia qui lit à peu près tout",
      "VLC lit presque tous les formats vidéo et audio, les DVD, les flux réseau et les sous-titres, sans codec à ajouter. Libre, sans publicité ni pistage."),
    p("com.spotify.Client", "", "Écouter de la musique en ligne",
      "Client de Spotify pour écouter musique et balados en ligne; un compte est nécessaire. Logiciel propriétaire."),
    p("com.obsproject.Studio", "obs-studio", "Enregistrer l'écran et diffuser en direct",
      "OBS Studio compose plusieurs sources (écran, fenêtre, caméra, micro) et les enregistre ou les diffuse sur Twitch, YouTube et d'autres services."),
    p("org.kde.kdenlive", "kdenlive", "Montage vidéo",
      "Kdenlive monte des vidéos sur plusieurs pistes: coupes, transitions, titres, effets et correction des couleurs, dans presque tous les formats."),
    p("org.shotcut.Shotcut", "shotcut", "Montage vidéo simple à prendre en main",
      "Shotcut coupe, assemble et habille vos vidéos sans conversion préalable, jusqu'en 4K, avec une interface plus légère que les grands logiciels de montage."),
    p("org.audacityteam.Audacity", "audacity", "Enregistrer et modifier du son",
      "Audacity enregistre un micro ou une source audio, coupe, mélange plusieurs pistes, retire le bruit de fond et exporte en MP3, FLAC ou WAV."),
    p("fr.handbrake.ghb", "handbrake", "Convertir des vidéos",
      "HandBrake convertit presque n'importe quelle vidéo, ou un DVD non protégé, dans un format moderne adapté au téléphone, à la télévision ou au web."),
    p("tv.kodi.Kodi", "kodi", "Médiathèque pour le salon",
      "Kodi range vos films, séries, musique et photos dans une interface faite pour la télévision et la télécommande."),
    p("org.kde.elisa", "elisa", "Lecteur de musique simple et élégant",
      "Elisa classe votre musique par album, artiste ou genre, sans configuration."),
    p("org.kde.haruna", "haruna", "Lecteur vidéo de KDE", "Haruna est un lecteur vidéo simple, fondé sur mpv, qui sait aussi lire les vidéos en ligne."),
    p("io.mpv.Mpv", "mpv", "Lecteur vidéo minimaliste", "mpv lit tout, se commande au clavier et reste très léger. Il plaira à qui aime régler ses outils par un fichier."),
    p("org.ardour.Ardour", "ardour", "", ""),
    p("org.musescore.MuseScore", "musescore3", "Écrire et écouter des partitions",
      "MuseScore permet d'écrire, d'écouter et d'imprimer des partitions, de la mélodie simple à l'orchestre complet."),
    // --- Graphisme ---
    p("org.gimp.GIMP", "gimp", "", ""),
    p("org.kde.krita", "krita", "", ""),
    p("org.inkscape.Inkscape", "inkscape", "", ""),
    p("org.blender.Blender", "blender", "Création 3D: modélisation, animation, rendu",
      "Blender couvre toute la création 3D: modélisation, sculpture, animation, effets, rendu et même montage vidéo. Utilisé en studio, il est libre et gratuit."),
    p("org.darktable.Darktable", "darktable", "", ""),
    p("org.kde.digikam", "digikam", "Classer et retoucher ses photos",
      "digiKam importe, classe, étiquette et retouche des milliers de photos, reconnaît les visages sur votre propre machine et retrouve les doublons."),
    p("com.github.PintaProject.Pinta", "", "Dessin et retouche simples", ""),
    p("com.jgraph.drawio.desktop", "", "Dessiner schémas et diagrammes",
      "draw.io dessine organigrammes, plans de réseau et schémas à partir de centaines de formes prêtes à l'emploi, sans connexion."),
    p("net.scribus.Scribus", "scribus", "Mise en page professionnelle",
      "Scribus compose affiches, dépliants, revues et livres, et produit des PDF prêts pour l'imprimeur."),
    p("org.freecad.FreeCAD", "freecad", "Conception 3D paramétrique",
      "FreeCAD conçoit des pièces précises pour la mécanique, l'architecture ou l'impression 3D; chaque cote reste modifiable après coup."),
    p("org.flameshot.Flameshot", "flameshot", "Captures d'écran à annoter", "Flameshot capture une zone de l'écran, puis permet d'y ajouter flèches, texte et flou avant de la copier ou de l'enregistrer."),
    // --- Jeux ---
    p("com.valvesoftware.Steam", "", "Boutique et lanceur de jeux de Valve",
      "Steam installe vos jeux et les tient à jour. Avec Proton, une grande partie des jeux Windows y fonctionnent; activez-le dans Paramètres > Compatibilité. Logiciel propriétaire, qui recueille des données d'utilisation."),
    p("com.heroicgameslauncher.hgl", "", "", ""),
    p("net.lutris.Lutris", "lutris", "", ""),
    p("org.prismlauncher.PrismLauncher", "", "Lanceur pour Minecraft",
      "Prism Launcher gère plusieurs installations de Minecraft côte à côte, chacune avec sa version, ses mods et ses mondes. Un compte Minecraft est nécessaire."),
    p("com.usebottles.bottles", "", "Applications et jeux Windows, chacun dans son espace isolé",
      "Bottles installe des programmes Windows dans des « bouteilles » séparées, avec les composants qu'il leur faut (Proton, DXVK), sans toucher au reste du système."),
    p("org.libretro.RetroArch", "retroarch", "Émulateurs de consoles réunis dans une seule application",
      "RetroArch rassemble des dizaines d'émulateurs sous une même interface, avec manettes, sauvegardes instantanées et filtres d'image. Les jeux ne sont pas fournis."),
    p("net.supertuxkart.SuperTuxKart", "supertuxkart", "", ""),
    p("org.luanti.luanti", "luanti", "", ""),
    p("org.openttd.OpenTTD", "openttd", "Bâtir une compagnie de transport",
      "OpenTTD reprend Transport Tycoon Deluxe: trains, camions, navires et avions à relier d'une ville à l'autre, seul ou à plusieurs."),
    p("org.wesnoth.Wesnoth", "wesnoth", "", ""),
    // --- Education ---
    p("org.kde.gcompris", "gcompris-qt", "", ""),
    p("org.tuxpaint.Tuxpaint", "tuxpaint", "", ""),
    p("edu.mit.Scratch", "", "Apprendre à programmer en assemblant des blocs",
      "Scratch, du MIT, permet aux enfants de créer histoires, jeux et animations en emboîtant des blocs de couleur."),
    p("org.geogebra.GeoGebra", "geogebra", "Mathématiques dynamiques: géométrie, algèbre, graphiques",
      "GeoGebra relie figures, équations, tableurs et graphiques: déplacez un point, tout se recalcule. Du primaire à l'université."),
    p("org.stellarium.Stellarium", "stellarium", "", ""),
    // --- Programmation ---
    p("com.vscodium.codium", "", "Éditeur de code de Microsoft, sans la télémétrie",
      "VSCodium est Visual Studio Code compilé depuis ses sources libres, sans télémétrie ni licence Microsoft."),
    p("com.visualstudio.code", "", "Éditeur de code de Microsoft",
      "Visual Studio Code: coloration, complétion, débogage, Git et des milliers d'extensions. Isolé en Flatpak, il voit moins bien les outils installés sur le système."),
    p("org.geany.Geany", "geany", "Éditeur de code léger", "Geany est un éditeur de code rapide et léger, qui sait compiler et exécuter dans plus de cinquante langages."),
    p("org.godotengine.Godot", "godot3", "Créer des jeux 2D et 3D",
      "Godot est un moteur de jeu libre et complet: éditeur de scènes, langage simple, export vers ordinateur, téléphone et web, sans redevance."),
    p("cc.arduino.IDE2", "", "Programmer les cartes Arduino", "Écrire, compiler et téléverser des programmes sur les cartes Arduino, avec complétion et moniteur série."),
    p("io.dbeaver.DBeaverCommunity", "", "Explorer et modifier des bases de données", "DBeaver se connecte à MySQL, PostgreSQL, SQLite et des dizaines d'autres bases pour les consulter, les modifier et les exporter."),
    // --- Utilitaires et securite ---
    p("org.keepassxc.KeePassXC", "keepassxc", "Coffre-fort de mots de passe, hors ligne",
      "KeePassXC garde vos mots de passe dans un fichier chiffré qui reste chez vous, les génère et les remplit dans le navigateur."),
    p("com.bitwarden.desktop", "", "Gestionnaire de mots de passe synchronisé",
      "Bitwarden garde vos mots de passe chiffrés et les synchronise entre ordinateur, téléphone et navigateur. Libre; un compte gratuit suffit."),
    p("org.bleachbit.BleachBit", "bleachbit", "", ""),
    p("io.gitlab.metadatacleaner.metadatacleaner", "metadata-cleaner", "Retirer les métadonnées des photos et documents",
      "Une photo peut contenir le lieu, la date et l'appareil. Metadata Cleaner montre ces informations et les retire avant un partage."),
    p("org.onionshare.OnionShare", "onionshare", "Partager des fichiers anonymement par Tor",
      "OnionShare envoie ou reçoit des fichiers directement depuis votre ordinateur, par une adresse Tor, sans service intermédiaire."),
    p("org.kde.kleopatra", "kleopatra", "Chiffrer et signer (OpenPGP)", "Kleopatra gère vos clés et certificats, et chiffre, signe ou vérifie fichiers et messages."),
    p("org.gnome.World.PikaBackup", "", "", ""),
    p("com.github.tchx84.Flatseal", "", "", ""),
    p("io.missioncenter.MissionCenter", "", "", ""),
    p("org.gnome.SimpleScan", "simple-scan", "Numériser des documents", ""),
];

pub fn find(flatpak: &str) -> Option<&'static Popular> {
    if flatpak.is_empty() {
        return None;
    }
    POPULAR.iter().find(|p| p.flatpak == flatpak)
}

/// Rang dans un rayon: les applications de la liste d'abord, dans son ordre.
pub fn rank(flatpak: &str) -> usize {
    POPULAR
        .iter()
        .position(|p| !flatpak.is_empty() && p.flatpak == flatpak)
        .unwrap_or(POPULAR.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_featured_application_is_listed_once() {
        for (id, _) in FEATURED {
            assert_eq!(POPULAR.iter().filter(|p| p.flatpak == id).count(), 1, "{id}");
        }
        let mut ids: Vec<_> = POPULAR.iter().map(|p| p.flatpak).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), total, "identifiant en double");
    }
}
