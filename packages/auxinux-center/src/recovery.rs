//! Section RESTAURATION: instantanes BTRFS et retour arriere.
//!
//! Le Center ne parle jamais directement a BTRFS. La lecture passe par
//! `snapper` (autorise au groupe sudo via ALLOW_GROUPS, donc sans invite), et
//! toute action passe par `pkexec auxi ...`, qui porte deja la logique sure de
//! l'echange de sous-volumes et sa reprise sur echec. Dupliquer cette logique
//! ici creerait deux chemins de restauration a maintenir en parallele -- le
//! genre de divergence qui ne se decouvre qu'au moment ou l'on en a besoin.

use crate::model::{ActionResult, RecoveryState, Snapshot};
use crate::util::{run, run_pkexec};

const SNAPPER_CONFIG: &str = "root";

/// Couche basse de la racine quand on a demarre sur un instantane depuis GRUB
/// (hook initramfs auxinux-snapshot-overlay): c'est la qu'est le vrai BTRFS.
const SNAPSHOT_OVERLAY_LOWER: &str = "/run/auxinux-snapshot/lower";

/// Numero de l'instantane demarre depuis le sous-menu GRUB, lu sur la ligne de
/// commande du noyau (`auxinux.snapshot=1` et `...@snapshots/N/snapshot...`).
///
/// Sans cette detection, la page affichait « la racine est en overlay et non
/// en BTRFS » puis parlait d'une installation ext4 -- faux, et inquietant au
/// moment precis ou l'on depanne sa machine (constate le 2026-10-04).
pub fn snapshot_boot(cmdline: &str) -> Option<u32> {
    if !cmdline.split_whitespace().any(|w| w == "auxinux.snapshot=1") {
        return None;
    }
    for marker in ["@snapshots/", ".snapshots/"] {
        let mut rest = cmdline;
        while let Some(i) = rest.find(marker) {
            rest = &rest[i + marker.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && rest[digits.len()..].starts_with("/snapshot") {
                return digits.parse().ok();
            }
        }
    }
    None
}

fn snapshot_boot_now() -> Option<u32> {
    snapshot_boot(&std::fs::read_to_string("/proc/cmdline").unwrap_or_default())
}

/// Vrai si la racine est un BTRFS avec une configuration snapper "root".
fn configured() -> Result<(), String> {
    if !std::path::Path::new("/etc/snapper/configs/root").exists() {
        return Err(t!(
            "snapper n'est pas configuré sur ce système",
            "snapper is not configured on this system"
        ).into());
    }
    let racine = if snapshot_boot_now().is_some() { SNAPSHOT_OVERLAY_LOWER } else { "/" };
    let fs = run("findmnt", &["-no", "FSTYPE", racine]);
    if fs.stdout.trim() != "btrfs" {
        return Err(tf!(
            "la racine est en {} et non en BTRFS", "the root is on {} and not on BTRFS",
            if fs.stdout.trim().is_empty() { t!(
                "système inconnu",
                "unknown system"
            ) } else { fs.stdout.trim() }
        ));
    }
    Ok(())
}

/// Espace du disque systeme: (libre, total) en octets, lu par `df`. Demarre
/// sur un instantane, la racine visible est en memoire: c'est la couche basse
/// qui porte le vrai disque.
fn espace_now() -> Option<(u64, u64)> {
    let racine = if snapshot_boot_now().is_some() { SNAPSHOT_OVERLAY_LOWER } else { "/" };
    parse_df(&run("df", &["-B1", "--output=avail,size", racine]).stdout)
}

/// Sortie de `df -B1 --output=avail,size`: un en-tete, puis « libre total ».
fn parse_df(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().filter(|l| !l.trim().is_empty()).nth(1)?;
    let mut it = line.split_whitespace();
    let libre = it.next()?.parse().ok()?;
    let total = it.next()?.parse().ok()?;
    (total > 0).then_some((libre, total))
}

/// « 41,2 Go libres sur 118 Go » (unites decimales, comme les fabricants de
/// disques et les gestionnaires de fichiers).
pub fn espace_lisible((libre, total): (u64, u64)) -> String {
    fn go(octets: u64) -> String {
        let g = octets as f64 / 1e9;
        let s = if g >= 100.0 { format!("{g:.0}") } else { format!("{g:.1}") };
        format!("{} Go", s.replace('.', ","))
    }
    tf!("{} libres sur {}", "{} free of {}", go(libre), go(total))
}

pub fn state() -> RecoveryState {
    if let Err(reason) = configured() {
        return RecoveryState { available: false, reason, snapshots: Vec::new(), demarre_sur: None, espace: None };
    }

    let out = run(
        "snapper",
        &["-c", SNAPPER_CONFIG, "--machine-readable", "csv", "list"],
    );
    if !out.ok {
        return RecoveryState {
            available: false,
            reason: t!(
                "lecture des instantanés impossible (droits insuffisants ?)",
                "the snapshots could not be read (insufficient rights?)"
            ).into(),
            snapshots: Vec::new(),
            demarre_sur: snapshot_boot_now(),
            espace: espace_now(),
        };
    }

    RecoveryState {
        available: true,
        reason: String::new(),
        snapshots: parse_csv(&out.stdout),
        demarre_sur: snapshot_boot_now(),
        espace: espace_now(),
    }
}

/// Analyse la sortie CSV de snapper EN S'APPUYANT SUR L'EN-TETE, jamais sur
/// des positions de colonnes: leur ordre et leur nombre ont change entre les
/// versions de snapper, et un parseur positionnel afficherait des dates dans
/// la colonne des descriptions sans jamais echouer franchement.
///
/// Les champs sont decoupes comme du CSV: snapper met entre guillemets un
/// champ qui contient une virgule (« "Avant essai, pilote" », ou des donnees
/// « "auxi=1, important=yes" »). Un simple decoupage aux virgules decalait
/// alors toutes les colonnes suivantes: description tronquee, et un point de
/// restauration d'AuxiNux pris pour un instantane ordinaire.
fn csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

fn parse_csv(text: &str) -> Vec<Snapshot> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let cols: Vec<String> = csv_fields(header).iter().map(|c| c.trim().to_string()).collect();
    let idx = |name: &str| cols.iter().position(|c| c == name);

    let (i_num, i_type, i_date, i_desc, i_data, i_cleanup) = (
        idx("number"),
        idx("type"),
        idx("date"),
        idx("description"),
        idx("userdata"),
        idx("cleanup"),
    );
    let Some(i_num) = i_num else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for line in lines {
        let f = csv_fields(line);
        let get = |i: Option<usize>| {
            i.and_then(|i| f.get(i)).map(|s| s.trim().to_string()).unwrap_or_default()
        };
        let Some(number) = f.get(i_num).and_then(|n| n.trim().parse::<u32>().ok()) else {
            continue;
        };
        // L'instantane 0 est la racine courante de snapper, pas un point de
        // restauration: le proposer n'aurait aucun sens.
        if number == 0 {
            continue;
        }
        let userdata = get(i_data);
        out.push(Snapshot {
            number,
            kind: get(i_type),
            date: get(i_date),
            description: get(i_desc),
            from_auxi: userdata.contains("auxi=1"),
            cleanup: get(i_cleanup),
        });
    }
    out.sort_by(|a, b| b.number.cmp(&a.number));
    out
}

// ---------------------------------------------------------------------------
// Presentation: des points de restauration lisibles
// ---------------------------------------------------------------------------

/// D'ou vient un point de restauration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origine {
    /// L'etat de sortie d'usine, pose par l'installation.
    Installation,
    /// Pose par « Reinitialiser en gardant mes fichiers » (auxinux-reset).
    AvantReinitialisation,
    /// Pose avant une transaction de paquets (hook dpkg).
    AvantModification,
    /// La sauvegarde automatique quotidienne de snapper.
    Quotidien,
    /// Cree par la personne, depuis le centre ou `auxi snapshot`.
    Manuel,
}

/// Un point de restauration tel que la page le montre.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub number: u32,
    pub titre: String,
    /// Date lisible, en francais.
    pub date: String,
    pub origine: Origine,
}

/// Les points a proposer, du plus recent au plus ancien.
///
/// La liste brute de snapper en comptait une trentaine sur une machine
/// ordinaire: deux instantanes par transaction de paquets (avant et apres),
/// un par heure, un par demarrage. Illisible, et inquietant pour qui ne sait
/// pas lequel choisir (constat d'aporler, 2026-10-04). On ne garde que ce qui
/// a un sens pour revenir en arriere:
///   - l'instantane « post » est ecarte: on revient a l'etat d'AVANT une
///     modification, celui d'apres est l'etat qui pose probleme;
///   - les instantanes de demarrage (« boot ») sont ecartes: ils ne sont plus
///     crees, et ceux des anciennes installations doublonnent les sauvegardes
///     quotidiennes;
///   - une seule sauvegarde automatique par jour, la plus recente.
///
/// Tous restent accessibles depuis le sous-menu de restauration de GRUB.
pub fn points(snapshots: &[Snapshot]) -> Vec<Point> {
    let mut sorted: Vec<&Snapshot> = snapshots.iter().collect();
    sorted.sort_by(|a, b| b.number.cmp(&a.number));
    let mut days_seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for s in sorted {
        if s.kind == "post" || s.description == "boot" {
            continue;
        }
        let origine = origine(s);
        if origine == Origine::Quotidien {
            let day = s.date.split_whitespace().next().unwrap_or("").to_string();
            if !days_seen.insert(day) {
                continue;
            }
        }
        out.push(Point {
            number: s.number,
            titre: titre(s, origine),
            date: date_lisible(&s.date),
            origine,
        });
    }
    out
}

/// Points que la personne peut supprimer, parmi ceux que montre la page.
///
/// Restent toujours: l'etat d'origine (recours ultime, et base de la
/// reinitialisation), le point le plus recent (« sauf la derniere », aporler,
/// 2026-12-29) et celui sur lequel la machine a demarre. `auxi snapshots
/// delete` refuse les memes: ici, on ne les propose simplement pas.
pub fn supprimables(points: &[Point], demarre_sur: Option<u32>) -> Vec<u32> {
    points
        .iter()
        .filter(|p| p.origine != Origine::Installation)
        .skip(1)
        .map(|p| p.number)
        .filter(|n| Some(*n) != demarre_sur)
        .collect()
}

fn origine(s: &Snapshot) -> Origine {
    if s.description.starts_with("Installation initiale") {
        Origine::Installation
    } else if s.description.starts_with("Avant la réinitialisation") {
        Origine::AvantReinitialisation
    } else if s.kind == "pre" || s.description.starts_with("Avant AuxiNux OS") {
        // « Avant AuxiNux OS 0.2.1, édition du … »: pose par `auxi os upgrade`
        // avant une montee de version (type single, mais automatique).
        // Le type, et non la marque auxi=1: `auxi snapshot` -- donc le bouton
        // « Creer » du centre -- pose aussi cette marque sur les points faits
        // a la main, qui s'affichaient alors « Avant une modification ».
        Origine::AvantModification
    } else if s.cleanup == "timeline" || s.description == "timeline" {
        Origine::Quotidien
    } else {
        Origine::Manuel
    }
}

fn titre(s: &Snapshot, origine: Origine) -> String {
    match origine {
        Origine::Installation => t!(
            "État d'origine (installation du système)",
            "Original state (system installation)"
        ).into(),
        Origine::AvantReinitialisation => {
            t!("Avant la réinitialisation", "Before the reset").into()
        }
        Origine::Quotidien => t!("Sauvegarde automatique du jour", "Automatic daily backup").into(),
        Origine::Manuel if s.description.is_empty() => tf!(
            "Point de restauration {}",
            "Restore point {}",
            s.number
        ),
        Origine::Manuel => s.description.clone(),
        Origine::AvantModification if s.description.starts_with("Avant AuxiNux OS") => {
            s.description.clone()
        }
        Origine::AvantModification => avant(&s.description),
    }
}

/// « Avant ... » a partir de la commande qui a declenche la transaction
/// (`/usr/bin/apt-get -y install vlc`, `apt upgrade`, `auxi install ...`).
fn avant(commande: &str) -> String {
    let mots: Vec<&str> = commande.split_whitespace().collect();
    let verbe = mots.iter().position(|m| {
        matches!(
            *m,
            "install" | "reinstall" | "remove" | "purge" | "autoremove" | "upgrade"
                | "dist-upgrade" | "full-upgrade"
        )
    });
    let Some(i) = verbe else {
        return t!("Avant une modification des logiciels", "Before a software change").into();
    };
    let paquets: Vec<&str> = mots[i + 1..]
        .iter()
        .copied()
        .filter(|m| !m.starts_with('-') && !m.contains('='))
        .take(3)
        .collect();
    let liste = if paquets.is_empty() {
        String::new()
    } else {
        let plus = mots[i + 1..].iter().filter(|m| !m.starts_with('-')).count() > paquets.len();
        tf!(" de {}{}", " {}{}", paquets.join(", "), if plus { "…" } else { "" })
    };
    match mots[i] {
        "upgrade" | "dist-upgrade" | "full-upgrade" => t!(
            "Avant la mise à jour du système",
            "Before the system update"
        ).into(),
        "remove" | "purge" | "autoremove" if liste.is_empty() => t!(
            "Avant une désinstallation",
            "Before an uninstallation"
        ).into(),
        "remove" | "purge" | "autoremove" => tf!(
            "Avant la désinstallation{liste}",
            "Before uninstalling{liste}"
        ),
        _ if liste.is_empty() => t!("Avant une installation", "Before an installation").into(),
        _ => tf!("Avant l'installation{liste}", "Before installing{liste}"),
    }
}

/// « 2026-10-04 10:12:33 » -> « 4 octobre 2026 a 10 h 12 ». Une date que
/// snapper ecrirait autrement est rendue telle quelle.
pub fn date_lisible(date: &str) -> String {
    const MOIS: [&str; 12] = [
        "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
        "septembre", "octobre", "novembre", "décembre",
    ];
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August",
        "September", "October", "November", "December",
    ];
    let mois = if crate::lang::en() { MONTHS } else { MOIS };
    let mut parts = date.split_whitespace();
    let (Some(jour), Some(heure)) = (parts.next(), parts.next()) else {
        return date.to_string();
    };
    let d: Vec<&str> = jour.split('-').collect();
    let h: Vec<&str> = heure.split(':').collect();
    let (Some(y), Some(m), Some(j), Some(hh), Some(mm)) =
        (d.first(), d.get(1).and_then(|m| m.parse::<usize>().ok()), d.get(2).and_then(|j| j.parse::<u32>().ok()), h.first(), h.get(1))
    else {
        return date.to_string();
    };
    match mois.get(m.wrapping_sub(1)) {
        Some(mois) => tf!(
            "{j} {mois} {y} à {} h {mm}",
            "{mois} {j}, {y} at {}:{mm}",
            hh.trim_start_matches('0').parse::<u32>().unwrap_or(0)
        ),
        None => date.to_string(),
    }
}

pub fn create_snapshot(description: &str) -> ActionResult {
    let desc = description.trim();
    // La description arrive en argv (aucune injection shell possible), mais
    // elle est reaffichee par snapper: on borne la longueur et on refuse les
    // caracteres de controle qui casseraient la sortie CSV relue ci-dessus.
    if desc.is_empty() || desc.len() > 200 || desc.chars().any(|c| c.is_control() || c == ',') {
        return ActionResult::err(t!(
            "description invalide (200 caractères max, sans virgule)",
            "invalid description (200 characters at most, no comma)"
        ));
    }
    let out = run_pkexec(&["auxi", "snapshot", desc]);
    if out.ok {
        ActionResult::ok(tf!("Instantané créé: {desc}", "Snapshot created: {desc}"))
    } else {
        ActionResult::err(last_lines(&out.stderr))
    }
}

pub fn rollback(number: u32) -> ActionResult {
    let n = number.to_string();
    let out = run_pkexec(&["auxi", "rollback", &n, "--yes"]);
    if out.ok {
        ActionResult::ok(tf!(
            "Restauration de l'instantané {number} prête. Redémarrez pour l'appliquer.",
            "Restore of snapshot {number} is ready. Restart to apply it."
        ))
    } else {
        ActionResult::err(last_lines(&out.stderr))
    }
}

/// Supprime des points de restauration (et le « post » de chaque paire), en
/// une seule autorisation. Les refus (etat d'origine, point le plus recent,
/// instantane demarre) sont dans `auxi snapshots delete`: c'est lui qui
/// s'execute en root, et il ne supprime rien si un seul est refuse.
pub fn delete_snapshots(numbers: &[u32]) -> ActionResult {
    let numbers: Vec<String> = numbers.iter().map(u32::to_string).collect();
    let mut args = vec!["auxi", "snapshots", "delete"];
    args.extend(numbers.iter().map(String::as_str));
    let out = run_pkexec(&args);
    if out.ok {
        ActionResult::ok(match numbers.as_slice() {
            [_] => t!("Point de restauration supprimé", "Restore point deleted").to_string(),
            many => tf!(
                "{} points de restauration supprimés",
                "{} restore points deleted",
                many.len()
            ),
        })
    } else {
        ActionResult::err(last_lines(&out.stderr))
    }
}

fn last_lines(s: &str) -> String {
    let lines: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(6);
    let msg = lines[start..].join("\n");
    if msg.is_empty() {
        t!("Échec de l'opération", "The operation failed").into()
    } else {
        msg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_the_original_and_the_booted_points_are_kept() {
        let csv = "number,type,date,description,userdata,cleanup\n\
                   1,single,2026-12-01 10:00:00,Installation initiale AuxiNuxOS,important=yes,\n\
                   4,single,2026-12-02 10:00:00,Avant essai,auxi=1,\n\
                   5,pre,2026-12-03 10:00:00,apt install vlc,auxi=1,number\n\
                   6,post,2026-12-03 10:01:00,,auxi=1,number\n\
                   8,single,2026-12-05 10:00:00,Avant la réinitialisation,auxi=1,number\n\
                   9,pre,2026-12-06 10:00:00,apt upgrade,auxi=1,number\n\
                   10,post,2026-12-06 10:01:00,,auxi=1,number\n";
        let points = points(&parse_csv(csv));
        assert_eq!(supprimables(&points, None), [8, 5, 4]);
        assert_eq!(supprimables(&points, Some(5)), [8, 4]);
        assert_eq!(points[1].origine, Origine::AvantReinitialisation);
        // Un seul point en plus de l'etat d'origine: c'est aussi le dernier.
        assert!(supprimables(&points[3..], None).is_empty());
        assert!(supprimables(&[], None).is_empty());
    }

    #[test]
    fn csv_parse_uses_header_names_not_positions() {
        // Ordre de colonnes deliberement different de celui de snapper 0.10.
        let csv = "config,subvolume,number,default,active,date,type,description,userdata\n\
                   root,/,0,yes,yes,,single,current,\n\
                   root,/,7,no,no,2026-09-03 10:15:00,pre,auxi install vlc,auxi=1\n\
                   root,/,8,no,no,2026-09-03 10:16:00,post,,auxi=1\n";
        let snaps = parse_csv(csv);
        assert_eq!(snaps.len(), 2, "l'instantane 0 doit etre ignore");
        // Tri decroissant: le plus recent en tete.
        assert_eq!(snaps[0].number, 8);
        assert_eq!(snaps[1].number, 7);
        assert_eq!(snaps[1].kind, "pre");
        assert_eq!(snaps[1].date, "2026-09-03 10:15:00");
        assert_eq!(snaps[1].description, "auxi install vlc");
        assert!(snaps[1].from_auxi);
    }

    #[test]
    fn csv_parse_survives_unknown_columns() {
        let csv = "number,type,date,description,userdata,used-space\n\
                   3,single,2026-09-01 08:00:00,Installation initiale,important=yes,1.2 GiB\n";
        let snaps = parse_csv(csv);
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].description, "Installation initiale");
        assert!(!snaps[0].from_auxi);
    }

    #[test]
    fn disk_space_is_read_from_df_and_said_in_go() {
        let df = "    Avail     Size\n41234567890 118000000000\n";
        assert_eq!(parse_df(df), Some((41_234_567_890, 118_000_000_000)));
        assert_eq!(parse_df(""), None);
        assert_eq!(parse_df("Avail Size\n12 0\n"), None);
        assert_eq!(espace_lisible((41_234_567_890, 118_000_000_000)), "41,2 Go libres sur 118 Go");
        assert_eq!(espace_lisible((900_000_000, 64_000_000_000)), "0,9 Go libres sur 64,0 Go");
    }

    /// Audit du 2026-12-18: une virgule dans une description (snapper la met
    /// entre guillemets) decalait toutes les colonnes suivantes.
    #[test]
    fn csv_parse_keeps_quoted_fields_whole() {
        let csv = "number,type,date,description,cleanup,userdata\n\
                   12,single,2026-12-01 09:00:00,\"Avant essai, pilote \"\"nvidia\"\"\",number,\"auxi=1, important=yes\"\n\
                   13,single,2026-12-02 09:00:00,simple,timeline,\n";
        let snaps = parse_csv(csv);
        assert_eq!(snaps.len(), 2);
        let s12 = snaps.iter().find(|s| s.number == 12).unwrap();
        assert_eq!(s12.description, "Avant essai, pilote \"nvidia\"");
        assert_eq!(s12.cleanup, "number");
        assert!(s12.from_auxi, "les donnees ne sont plus lues dans la mauvaise colonne");
        assert_eq!(csv_fields("a,,\"b,c\",d"), vec!["a", "", "b,c", "d"]);
    }

    #[test]
    fn csv_parse_empty_or_headerless_is_not_a_panic() {
        assert!(parse_csv("").is_empty());
        assert!(parse_csv("config,subvolume\nroot,/\n").is_empty());
    }

    #[test]
    fn snapshot_description_is_validated() {
        assert!(!create_snapshot("").ok);
        assert!(!create_snapshot("avec,virgule").ok);
        assert!(!create_snapshot(&"x".repeat(201)).ok);
    }

    fn snap(number: u32, kind: &str, date: &str, desc: &str, auxi: bool, cleanup: &str) -> Snapshot {
        Snapshot {
            number,
            kind: kind.into(),
            date: date.into(),
            description: desc.into(),
            from_auxi: auxi,
            cleanup: cleanup.into(),
        }
    }

    #[test]
    fn points_keep_one_entry_per_event_most_recent_first() {
        let snaps = vec![
            snap(1, "single", "2026-10-01 09:00:00", "Installation initiale AuxiNuxOS", false, ""),
            snap(2, "single", "2026-10-02 08:00:00", "timeline", false, "timeline"),
            snap(3, "single", "2026-10-02 09:00:00", "timeline", false, "timeline"),
            snap(4, "single", "2026-10-02 09:30:00", "boot", false, "number"),
            snap(5, "pre", "2026-10-02 10:00:00", "/usr/bin/apt-get -y install vlc", true, "number"),
            snap(6, "post", "2026-10-02 10:01:00", "", true, "number"),
            snap(7, "single", "2026-10-03 11:00:00", "avant essai pilote", false, ""),
        ];
        let p = points(&snaps);
        let numeros: Vec<u32> = p.iter().map(|p| p.number).collect();
        // post, boot et la 2e sauvegarde du 2 octobre sont ecartes.
        assert_eq!(numeros, vec![7, 5, 3, 1]);
        assert_eq!(p[0].titre, "avant essai pilote");
        assert_eq!(p[0].origine, Origine::Manuel);
        assert_eq!(p[1].titre, "Avant l'installation de vlc");
        assert_eq!(p[2].origine, Origine::Quotidien);
        assert_eq!(p[3].origine, Origine::Installation);
        assert_eq!(p[3].date, "1 octobre 2026 à 9 h 00");
    }

    #[test]
    fn a_manual_point_made_through_auxi_keeps_its_name() {
        let snaps = vec![snap(2, "single", "2026-10-04 16:47:00", "avant essai pilote", true, "number")];
        let p = points(&snaps);
        assert_eq!(p[0].origine, Origine::Manuel);
        assert_eq!(p[0].titre, "avant essai pilote");
    }

    #[test]
    fn an_os_version_upgrade_point_shows_the_version() {
        // Pose par `auxi os upgrade` (type single, marque auxi=1): automatique,
        // et titre = la version d'AuxiNux OS quittee pour la suivante.
        let snaps = vec![snap(
            9,
            "single",
            "2026-10-09 08:00:00",
            "Avant AuxiNux OS 0.2.1, édition du 2026-10-09",
            true,
            "number",
        )];
        let p = points(&snaps);
        assert_eq!(p[0].origine, Origine::AvantModification);
        assert_eq!(p[0].titre, "Avant AuxiNux OS 0.2.1, édition du 2026-10-09");
    }

    #[test]
    fn transaction_titles_say_what_was_about_to_happen() {
        assert_eq!(avant("apt-get -y upgrade"), "Avant la mise à jour du système");
        assert_eq!(avant("/usr/bin/apt-get -y -o Dpkg::Options::=--force-confold full-upgrade"), "Avant la mise à jour du système");
        assert_eq!(avant("apt purge kate"), "Avant la désinstallation de kate");
        assert_eq!(avant("apt install a b c d"), "Avant l'installation de a, b, c…");
        assert_eq!(avant("/usr/bin/dpkg --status-fd 3"), "Avant une modification des logiciels");
        assert_eq!(avant(""), "Avant une modification des logiciels");
    }

    #[test]
    fn unreadable_dates_are_shown_as_is() {
        assert_eq!(date_lisible("2026-12-25 07:05:00"), "25 décembre 2026 à 7 h 05");
        assert_eq!(date_lisible("hier"), "hier");
        assert_eq!(date_lisible("2026-13-01 10:00:00"), "2026-13-01 10:00:00");
    }

    #[test]
    fn snapshot_boot_is_read_from_the_grub_btrfs_command_line() {
        let grub = "BOOT_IMAGE=/@snapshots/5/snapshot/boot/vmlinuz-7.2.5 root=UUID=ab \
                    rootflags=subvol=@snapshots/5/snapshot quiet auxinux.snapshot=1";
        assert_eq!(snapshot_boot(grub), Some(5));
        // Disposition imbriquee des anciennes installations.
        assert_eq!(
            snapshot_boot("rootflags=subvol=@/.snapshots/12/snapshot auxinux.snapshot=1"),
            Some(12)
        );
        // Demarrage normal: pas de marqueur, pas de mode temporaire.
        assert_eq!(snapshot_boot("BOOT_IMAGE=/@/boot/vmlinuz rootflags=subvol=@ quiet"), None);
        assert_eq!(snapshot_boot("auxinux.snapshot=1"), None);
    }
}
