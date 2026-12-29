//! Reinitialisation d'AuxiNux OS (0.7.2): `auxinux-reset keep` ou `erase`.
//!
//! Tout le travail est dans /usr/libexec/auxinux/auxinux-reset (paquet auxi),
//! lance par pkexec sous son action polkit: l'ancien systeme n'est mis de cote
//! qu'une fois le nouveau pret, et le changement attend le redemarrage.

use crate::model::ActionResult;
use crate::progress;

pub const HELPER: &str = "/usr/libexec/auxinux/auxinux-reset";
/// Pose par le programme quand une reinitialisation attend le redemarrage.
const PENDING: &str = "/run/auxinux/reset-pending";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// Garde comptes, fichiers personnels et applications Flatpak.
    Garder,
    /// Efface tout; seul le nom de la machine reste.
    Effacer,
}

/// Compte cree par la version « Effacer ».
#[derive(Clone, Default)]
pub struct Compte {
    pub nom_complet: String,
    pub utilisateur: String,
    pub mot_de_passe: String,
    pub confirmation: String,
}

/// Le mot de passe ne doit apparaitre dans aucun journal.
impl std::fmt::Debug for Compte {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compte").field("utilisateur", &self.utilisateur).finish_non_exhaustive()
    }
}

impl Compte {
    /// Ce qui manque ou ne va pas, ou `None` si le compte peut etre cree. Le
    /// programme refait ces verifications, et refuse les noms du systeme.
    pub fn probleme(&self) -> Option<&'static str> {
        let nom = &self.utilisateur;
        let premier = nom.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_');
        let reste = nom.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        if !premier || !reste || nom.len() > 32 {
            return Some(t!(
                "Nom d'utilisateur: lettres minuscules, chiffres, « - » et « _ », en commençant par une lettre.",
                "User name: lowercase letters, digits, “-” and “_”, starting with a letter."
            ));
        }
        if self.nom_complet.chars().any(|c| c == ':' || c == ',' || c.is_control()) {
            return Some(t!(
                "Le nom complet ne peut contenir ni « : » ni « , ».",
                "The full name can contain neither “:” nor “,”."
            ));
        }
        if self.mot_de_passe.is_empty() {
            return Some(t!("Choisissez un mot de passe.", "Choose a password."));
        }
        if self.mot_de_passe != self.confirmation {
            return Some(t!(
                "Les deux mots de passe sont différents.",
                "The two passwords are different."
            ));
        }
        None
    }
}

/// PC seulement: la reinitialisation n'a jamais ete essayee sur un ordinateur
/// ARM, ou une erreur la rendrait indemarrable (auxinux-reset refuse aussi).
pub fn installed() -> bool {
    cfg!(target_arch = "x86_64") && std::path::Path::new(HELPER).exists()
}

pub fn pending() -> bool {
    std::path::Path::new(PENDING).exists()
}

pub fn keep(on_line: &mut dyn FnMut(&str)) -> ActionResult {
    progress::privileged(&[HELPER, "keep"], on_line, pret())
}

pub fn erase(compte: &Compte, on_line: &mut dyn FnMut(&str)) -> ActionResult {
    // Le mot de passe passe par l'entree standard: sur la ligne de commande,
    // il serait visible de tous dans la liste des processus.
    progress::privileged_input(
        &[HELPER, "erase", "--user", &compte.utilisateur, "--full-name", compte.nom_complet.trim()],
        &format!("{}\n", compte.mot_de_passe),
        on_line,
        pret(),
    )
}

fn pret() -> &'static str {
    t!(
        "Tout est prêt. Redémarrez l'ordinateur pour terminer la réinitialisation.",
        "Everything is ready. Restart the computer to finish the reset."
    )
}

/// Redemarre par logind, comme le menu de la session.
pub fn restart() -> ActionResult {
    let out = crate::util::run("systemctl", &["reboot"]);
    if out.ok {
        ActionResult::ok("")
    } else {
        ActionResult::err(tf!(
            "Redémarrage impossible d'ici: utilisez le menu Démarrer. {}",
            "Could not restart from here: use the Start menu. {}",
            out.stderr.trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compte(utilisateur: &str) -> Compte {
        Compte {
            nom_complet: "Marie Tremblay".into(),
            utilisateur: utilisateur.into(),
            mot_de_passe: "Québec 2026".into(),
            confirmation: "Québec 2026".into(),
        }
    }

    #[test]
    fn an_account_is_checked_before_anything_starts() {
        assert_eq!(compte("marie").probleme(), None);
        assert_eq!(compte("_svc-2").probleme(), None);
        for nom in ["", "Marie", "2marie", "-m", "marie t", "émile"] {
            assert!(compte(nom).probleme().is_some(), "{nom}");
        }
        assert!(Compte { confirmation: "autre".into(), ..compte("marie") }.probleme().is_some());
        assert!(Compte { mot_de_passe: String::new(), confirmation: String::new(), ..compte("marie") }
            .probleme()
            .is_some());
        assert!(Compte { nom_complet: "a:b".into(), ..compte("marie") }.probleme().is_some());
    }

    #[test]
    fn the_password_is_never_printed() {
        assert!(!format!("{:?}", compte("marie")).contains("2026"));
    }
}
