//! Captures d'ecran des fiches: telechargees a l'ouverture d'une fiche, puis
//! gardees dans ~/.cache/auxinux-center/captures.
//!
//! Seuls les serveurs de Flathub et de Debian sont contactes, ceux d'ou vient
//! deja le catalogue: une adresse glissee dans une fiche ne doit pas faire
//! appeler un site choisi par son auteur (docs/privacy-stance.md).
#![cfg_attr(not(feature = "gui"), allow(dead_code))]

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

const HOSTS: [&str; 2] = ["https://dl.flathub.org/", "https://appstream.debian.org/"];
/// Une capture non revue depuis un mois est effacee.
const KEEP: Duration = Duration::from_secs(30 * 24 * 3600);

fn dir() -> PathBuf {
    crate::util::cache_dir().join("captures")
}

fn allowed(url: &str) -> bool {
    HOSTS.iter().any(|h| url.starts_with(h))
}

fn cache_file(url: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    dir().join(format!("{:016x}.img", h.finish()))
}

/// Image PNG ou JPEG, seuls formats que l'interface decode.
fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n") || bytes.starts_with(&[0xff, 0xd8, 0xff])
}

/// Fichier local de la capture, telecharge au besoin; None s'il n'a pas pu
/// l'etre.
pub fn fetch(url: &str) -> Option<PathBuf> {
    if !allowed(url) {
        return None;
    }
    let file = cache_file(url);
    if file.is_file() {
        // Date de derniere utilisation, pour le menage.
        let _ = std::fs::File::options().append(true).open(&file).and_then(|f| f.set_modified(SystemTime::now()));
        return Some(file);
    }
    std::fs::create_dir_all(dir()).ok()?;
    let part = file.with_extension(format!("part{}", std::process::id()));
    let out = crate::util::run(
        "curl",
        &[
            "-fsS", "--proto", "=https", "--max-time", "20", "--max-filesize", "8000000",
            "-o", &part.to_string_lossy(), "--", url,
        ],
    );
    let good = out.ok && std::fs::read(&part).is_ok_and(|b| is_image(&b)) && std::fs::rename(&part, &file).is_ok();
    if !good {
        let _ = std::fs::remove_file(&part);
    }
    good.then_some(file)
}

/// Efface les captures qui ne servent plus. Appele une fois par ouverture.
pub fn clean() {
    for f in std::fs::read_dir(dir()).into_iter().flatten().flatten() {
        let old = f
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age > KEEP);
        if old {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_catalogue_servers_are_contacted() {
        assert!(allowed("https://dl.flathub.org/media/x.png"));
        assert!(!allowed("https://dl.flathub.org.example.com/x.png"));
        assert!(!allowed("http://dl.flathub.org/x.png"));
        assert!(!allowed("https://pistage.example/x.png"));
        assert_eq!(fetch("file:///etc/passwd"), None);
    }

    #[test]
    fn an_error_page_is_not_an_image() {
        assert!(is_image(b"\x89PNG\r\n\x1a\n..."));
        assert!(!is_image(b"<html>404</html>"));
        assert!(!is_image(b""));
    }
}
