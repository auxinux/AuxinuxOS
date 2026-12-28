//! Etat de la boutique: fiche ouverte, file des operations, confirmation
//! d'une desinstallation. Les vues sont dans apps_page.rs et details_page.rs.

use std::path::PathBuf;

use crate::apps::{AppDetails, Removal};
use crate::model::{AppEntry, Target, SOURCE_DEB};
use crate::ui::Loading;

/// Action de la boutique sur une application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Install,
    Remove { delete_data: bool },
    Update,
}

/// Action demandee, en cours ou en attente de la precedente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub kind: Kind,
    pub target: Target,
}

impl Job {
    pub fn title(&self) -> String {
        let name = &self.target.name;
        match self.kind {
            Kind::Install => tf!("Installation de {name}", "Installing {name}"),
            Kind::Remove { .. } => tf!("Désinstallation de {name}", "Uninstalling {name}"),
            Kind::Update => tf!("Mise à jour de {name}", "Updating {name}"),
        }
    }

    pub fn run(&self, on_line: &mut dyn FnMut(&str)) -> crate::model::ActionResult {
        let Target { id, source, .. } = &self.target;
        match self.kind {
            Kind::Install => crate::apps::install(id, source, on_line),
            Kind::Remove { delete_data } => crate::apps::remove(id, source, delete_data, on_line),
            Kind::Update => crate::apps::update_app(id, source, on_line),
        }
    }
}

/// Capture d'ecran d'une fiche.
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    Waiting,
    Ready(PathBuf),
    Failed,
}

/// Fiche ouverte par-dessus la liste.
pub struct Sheet {
    pub entry: AppEntry,
    pub source: String,
    pub details: AppDetails,
    /// Les tailles et la version du paquet sont arrivees.
    pub complete: bool,
    /// Langue des textes de la fiche, au choix independamment de l'interface.
    pub english: bool,
    pub shot: usize,
    pub pictures: Vec<Picture>,
}

impl Sheet {
    pub fn new(entry: AppEntry, source: String) -> Self {
        let details = crate::apps::app_details(entry.id_for(&source), &source);
        Sheet {
            pictures: vec![Picture::Waiting; details.shots.len()],
            entry,
            source,
            details,
            complete: false,
            english: crate::lang::en(),
            shot: 0,
        }
    }

    pub fn target(&self) -> Target {
        self.entry.target(&self.source)
    }

    /// La capture affichee est-elle encore a telecharger?
    pub fn missing_shot(&self) -> Option<(usize, String)> {
        (self.pictures.get(self.shot) == Some(&Picture::Waiting))
            .then(|| (self.shot, self.details.shots[self.shot].url.clone()))
    }
}

/// Desinstallation qui attend une confirmation.
pub struct Goodbye {
    pub target: Target,
    pub delete_data: bool,
    /// DEB seulement: ce qu'apt retirerait avec.
    pub preview: Loading<Result<Removal, String>>,
}

impl Goodbye {
    pub fn new(target: Target) -> Self {
        let deb = target.source == SOURCE_DEB;
        Goodbye { target, delete_data: false, preview: if deb { Loading::Busy } else { Loading::Idle } }
    }

    /// Un DEB n'est retire qu'une fois ses consequences connues et sans danger.
    pub fn allowed(&self) -> bool {
        match &self.preview {
            Loading::Idle => true,
            Loading::Ready(Ok(r)) => r.blocked.is_empty(),
            _ => false,
        }
    }
}
