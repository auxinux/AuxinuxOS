//! Langue du centre: francais (langue source) ou anglais.
//!
//! Les deux textes sont cote a cote dans le code -- `t!("Fermer", "Close")` --
//! et non dans un catalogue a part: une traduction oubliee ne compile pas, et
//! une variable absente de l'une des deux phrases non plus (`tf!`).
//!
//! Meme regle que le reste d'AuxiNux: le francais est la langue par defaut, et
//! une autre langue que l'anglais donne le francais. Le centre n'a PAS de
//! reglage de langue a lui: il suit celui du Shell (Parametres > Heure et
//! langue) ou celui du systeme. Un second reglage serait un doublon.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Texte fixe: `t!("francais", "english")` -> `&'static str`.
#[macro_export]
macro_rules! t {
    ($fr:literal, $en:literal $(,)?) => {
        if $crate::lang::en() { $en } else { $fr }
    };
}

/// Texte avec variables, comme `format!`: `tf!("{n} jours", "{n} days")`.
#[macro_export]
macro_rules! tf {
    ($fr:literal, $en:literal $(, $($args:tt)*)?) => {
        if $crate::lang::en() {
            format!($en $(, $($args)*)?)
        } else {
            format!($fr $(, $($args)*)?)
        }
    };
}

/// Texte d'une table constante: la langue n'est connue qu'a l'affichage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    fr: &'static str,
    en: &'static str,
}

pub const fn text(fr: &'static str, en: &'static str) -> Text {
    Text { fr, en }
}

impl Text {
    pub fn get(self) -> &'static str {
        if en() { self.en } else { self.fr }
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.get())
    }
}

pub fn en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Langue choisie par la personne dans l'installateur console.
#[allow(dead_code)]
pub fn set(english: bool) {
    ENGLISH.store(english, Ordering::Relaxed);
}

/// Lit la langue de la session. A appeler au tout debut de `main`, avant le
/// premier fil d'execution.
pub fn init() {
    let shell = shell_language();
    let vars: Vec<(&str, String)> = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty()).map(|s| (*v, s)))
        .collect();
    let english = is_english(shell.as_deref(), &vars);
    ENGLISH.store(english, Ordering::Relaxed);
    // Langue choisie dans le Shell: `auxi` et flatpak, lances par le centre,
    // doivent repondre dans la meme (pkexec transmet LANGUAGE).
    if shell.is_some() {
        std::env::set_var("LANGUAGE", if english { "en_CA:en" } else { "fr_CA:fr" });
    }
}

/// Premiere langue connue (francais ou anglais) dans l'ordre de preference:
/// reglage du Shell, LANGUAGE, puis LC_ALL, LC_MESSAGES ou LANG -- la premiere
/// posee seulement, comme gettext.
fn is_english(shell: Option<&str>, vars: &[(&str, String)]) -> bool {
    let mut wanted: Vec<&str> = shell.into_iter().collect();
    for (name, value) in vars {
        if *name == "LANGUAGE" {
            wanted.extend(value.split(':'));
        } else {
            wanted.push(value);
            break;
        }
    }
    for lang in wanted {
        match lang.split(['_', '.', '@', '-']).next().unwrap_or("") {
            "fr" => return false,
            "en" => return true,
            _ => {}
        }
    }
    false
}

/// `language` de ~/.config/auxinux-shell/config.json, dans la session du Shell
/// seulement; None si « auto ».
fn shell_language() -> Option<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !desktop.split(':').any(|d| d == "AuxiNux") {
        return None;
    }
    let path = crate::util::config_dir().join("auxinux-shell/config.json");
    let value: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let lang = value.get("language")?.as_str()?;
    (!lang.is_empty() && lang != "auto").then(|| lang.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(v: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
        v.iter().map(|(k, s)| (*k, s.to_string())).collect()
    }

    #[test]
    fn french_is_the_default() {
        assert!(!is_english(None, &[]));
        assert!(!is_english(None, &vars(&[("LANG", "C.UTF-8")])));
        assert!(!is_english(None, &vars(&[("LANG", "de_DE.UTF-8")])));
    }

    #[test]
    fn language_is_a_fallback_list_not_a_set() {
        // Pose par l'image pour tout le monde: c'est du francais.
        assert!(!is_english(None, &vars(&[("LANGUAGE", "fr_CA:fr:en_CA:en"), ("LANG", "en_CA.UTF-8")])));
        assert!(is_english(None, &vars(&[("LANGUAGE", "de:en"), ("LANG", "fr_CA.UTF-8")])));
        assert!(is_english(None, &vars(&[("LANG", "en_CA.UTF-8")])));
        assert!(!is_english(None, &vars(&[("LC_ALL", "fr_CA.UTF-8"), ("LANG", "en_CA.UTF-8")])));
    }

    #[test]
    fn the_shell_setting_comes_first() {
        assert!(is_english(Some("en"), &vars(&[("LANG", "fr_CA.UTF-8")])));
        assert!(!is_english(Some("fr"), &vars(&[("LANG", "en_CA.UTF-8")])));
    }
}
