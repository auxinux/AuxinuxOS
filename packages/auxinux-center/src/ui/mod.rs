//! Interface libcosmic du centre de controle.
//!
//! Pourquoi libcosmic alors que le bureau est KDE Plasma depuis la 0.2.0:
//! l'interface existe, elle fonctionne sous n'importe quel compositeur Wayland
//! (libcosmic est iced + winit + wgpu, pas COSMIC), et la reecrire en Kirigami
//! est un chantier a part -- 1 500 lignes d'interface contre trois lignes a
//! changer ici. Le prix a payer est visuel: l'application ne suit pas le theme
//! Breeze. Le backend etant separe par la feature `gui`, une interface
//! Kirigami/QML pourra s'y brancher sans toucher a la logique.
//! Kirigami affichait une fenetre Qt/KDE au milieu d'un bureau en Iced --
//! theme, coins, boutons et police differents -- et imposait toute la pile KF6
//! dans l'ISO. libcosmic est le toolkit natif du bureau: l'application herite
//! du theme (clair/sombre, accent), se reduit a un binaire, et demarre sans
//! charger de moteur QML.
//!
//! Dans la session AuxiNux Shell, le Center prend l'apparence du shell
//! (couleurs, accent, police, barre de titre de labwc): voir crate::apparence.
//!
//! Organisation: un `nav_bar` a gauche, une page par section. Chaque page vit
//! dans son propre module et n'expose qu'une fonction `view`.

mod apparence;
mod apps_page;
mod assistant_page;
mod details_page;
mod features_page;
mod health_page;
mod kernel_view;
mod permissions_view;
mod operation;
mod recovery_page;
mod settings_page;
mod sources_page;
mod store;
mod updates_page;

use cosmic::app::{Core, Settings, Task};
use cosmic::widget::nav_bar;
use cosmic::{executor, iced, Application, ApplicationExt, Element};

use crate::model::{
    ActionResult, AppEntry, AptSource, FlatpakRemote, HealthReport, RecoveryState, SourcePreset,
    SystemReport, SOURCE_DEB, SOURCE_FLATHUB,
};
use crate::task::{background, staged};
use store::{Goodbye, Job, Kind, Picture, Sheet};

pub const APP_ID: &str = "ca.auxinux.Center";

/// Sources de la liste deroulante de la page Applications, dans l'ordre
/// affiche (libelles: apps_page::SOURCE_LABELS).
pub const APPS_SOURCES: [&str; 2] = [SOURCE_FLATHUB, SOURCE_DEB];

/// Ce que la fenetre affiche a l'ouverture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ouverture {
    /// Page Applications, suggestions.
    Accueil,
    /// Assistant de premier demarrage (`--premier-demarrage`, `--assistant`).
    Assistant,
    /// Page Applications sur une recherche (`--rechercher TERME`): l'assistant
    /// d'ouverture des .exe y envoie quand on cherche une alternative Linux.
    Recherche(String),
    /// Page Applications sur la fiche d'une application (`--application ID`).
    Fiche(String),
    /// Une page precise (`--page NOM`).
    Page(Page),
    /// Applications installees (`--page installees`).
    Installees,
}

impl Ouverture {
    /// Nom donne a `--page`; None s'il n'existe pas.
    pub fn page(name: &str) -> Option<Ouverture> {
        Some(Ouverture::Page(match name {
            "installees" => return Some(Ouverture::Installees),
            "applications" => Page::Apps,
            "maj" => Page::Updates,
            "sante" => Page::Health,
            "restauration" => Page::Recovery,
            "sources" => Page::Sources,
            "reglages" => Page::Settings,
            _ => return None,
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Apps,
    Updates,
    Health,
    Recovery,
    Sources,
    /// Fonctionnalites propres a AuxiNux OS (lecteurs virtuels, mode PRO).
    Features,
    Settings,
    Assistant,
}

/// Contenu actuellement affiche dans la page Applications.
///
/// Sans cette memoire, la page ne pouvait pas etre rechargee apres une
/// installation: la liste restait telle quelle, l'application installee
/// s'affichait toujours comme absente, et l'utilisateur relancait l'operation.
#[derive(Clone, Debug, PartialEq)]
pub enum AppsView {
    Featured,
    Category(crate::catalog::Category),
    Installed,
    Search(String),
    /// Noyaux AuxiNux (voir kernel_view.rs).
    Kernel,
    /// Permissions des applications Flatpak (0.7.0, voir permissions_view.rs).
    Permissions,
}

/// Etat de chargement d'une section. Distinguer « en cours » de « vide »
/// evite d'afficher « aucun resultat » pendant qu'une recherche tourne encore,
/// message qui faisait croire a un echec.
#[derive(Clone, Debug, PartialEq)]
pub enum Loading<T> {
    Idle,
    Busy,
    Ready(T),
}

impl<T> Loading<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Loading::Ready(v) => Some(v),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    // Navigation
    Page(Page),
    /// Verifier si le shell a change de theme (session AuxiNux).
    Apparence,

    // Applications
    SearchInput(String),
    SearchSubmit,
    SearchClear,
    /// Recherche pendant la frappe, apres une courte pause.
    QuickSearch(u64, String),
    /// Resultats pendant la frappe (numero de chargement, terme, fiches).
    QuickResults(u64, String, Vec<AppEntry>),
    /// Etape en cours d'un chargement de la page (numero de chargement,
    /// libelle). Le numero ecarte les nouvelles d'une recherche depassee.
    AppsStage(u64, String),
    AppsLoaded(u64, Vec<AppEntry>),
    ShowInstalled,
    ShowFeatured,
    /// Source affichee par la page Applications (index dans APPS_SOURCES).
    AppsSource(usize),
    ShowCategory(crate::catalog::Category),
    ShowMore,
    CatalogReady(bool),
    DownloadCatalog,
    /// Installer, desinstaller ou mettre a jour une application.
    Do(Kind, crate::model::Target),
    OpenApp(crate::model::Target),

    // Fiche d'une application
    OpenSheet(Box<AppEntry>, String),
    /// Fiche demandee au lancement; None si l'application est inconnue.
    Found(Option<AppEntry>),
    CloseSheet,
    SheetSource(String),
    SheetEnglish(bool),
    SheetDetails(String, String, Box<crate::apps::AppDetails>),
    /// La meme application, son etat d'installation relu.
    SheetState(Box<AppEntry>),
    Shot(usize),
    /// (adresse, fichier local)
    ShotLoaded(String, Option<std::path::PathBuf>),

    // Desinstallation
    AskRemove(crate::model::Target),
    RemovePreview(String, Result<crate::apps::Removal, String>),
    RemoveData(bool),
    ConfirmRemove,
    CancelRemove,

    // Noyaux (vue Noyau de la page Applications)
    ShowPermissions,
    PermissionsLoaded(Result<Vec<crate::permissions::AppPerms>, String>),
    /// (application, index dans PERMISSIONS, accordee)
    PermissionSet(String, usize, bool),
    PermissionsReset(String),
    ShowKernel,
    KernelLoaded(Result<crate::kernel::KernelState, String>),
    KernelInstall(String),
    KernelUpdate,
    /// Version, ou "latest" pour revenir au plus recent.
    KernelActivate(String),
    /// Noyau dont la desinstallation attend confirmation.
    KernelConfirmRemove(Option<String>),
    KernelRemove(String),
    KernelDevSource(bool),

    // Mises a jour
    RefreshIndexes,
    UpdatesStage(u64, String),
    /// Liste, et ce qui n'a pas pu etre verifie (None: tout a abouti).
    UpdatesLoaded(u64, Vec<AppEntry>, Option<String>),
    /// Nouvelle version d'AuxiNux OS disponible (paquet auxinuxos-release).
    OsUpdateLoaded(Option<crate::updates::OsUpdate>),
    UpgradeAll,
    /// Nouvelle version d'AuxiNux OS (`auxi os upgrade`, avec instantane).
    UpgradeOs,
    /// Toutes les applications Flatpak, l'une apres l'autre.
    UpdateApps,
    ToggleSystemUpdates,
    ToggleNotes(String),

    // Sante
    RefreshHealth,
    HealthLoaded(HealthReport),
    /// Verification d'integrite d'AuxiNux OS (`auxi check`), a la demande.
    CheckIntegrity,
    IntegrityLoaded(crate::model::IntegrityReport),
    /// `auxi repair`, instantane nomme d'abord.
    RepairSystem,
    SystemLoaded(SystemReport),

    // Restauration
    RefreshRecovery,
    RecoveryLoaded(RecoveryState),
    SnapshotDescription(String),
    CreateSnapshot,
    ConfirmRollback(Option<u32>),
    ToggleAllSnapshots,
    Rollback(u32),
    /// Suppression de points (0.7.0; plusieurs a la fois depuis la 0.7.2):
    /// cases a cocher, confirmation, puis un seul `auxi snapshots delete`.
    SelectSnapshot(u32, bool),
    SelectAllSnapshots(bool),
    ConfirmDeleteSnapshots(bool),
    DeleteSnapshots,

    // Reinitialisation (page Restauration, voir crate::reset)
    ResetChoose(Option<crate::reset::Version>),
    ResetFullName(String),
    ResetUser(String),
    ResetPassword(String),
    ResetPasswordAgain(String),
    ResetUnderstood(bool),
    ResetStart,
    Restart,

    // Sources
    RefreshSources,
    SourcesLoaded(Vec<AptSource>, Vec<SourcePreset>, Vec<FlatpakRemote>),
    ToggleAptSource(String, bool),
    RemoveAptSource(String),
    AddPreset(String),
    ToggleRemote(String, bool),
    CustomName(String),
    CustomBody(String),
    CustomKeyUrl(String),
    AddCustomSource,

    // Fonctionnalites AuxiNux
    RefreshFeatures,
    FeaturesLoaded(crate::features::FeaturesState),
    SetDrives(bool),
    /// « linux » ou « windows ».
    SetDrivesDisplay(String),
    OpenDriveOptions,
    /// Page des Parametres d'AuxiNux Shell (liste fermee: features::SETTINGS_PAGES).
    OpenShellSettings(String),

    // Reglages
    ToggleAptPolicy(bool),
    ToggleDebApps(bool),
    SetProfile(String),
    SetDesktopSession(String),
    InstallPlasma,
    RemovePlasma,
    OpenSystemSettings,
    /// Applications Windows d'AuxiNux Shell (auxiwine).
    OpenWindowsApps,
    OpenUrl(String),

    // Assistant de premier demarrage
    AssistantRestart,
    AssistantNext,
    AssistantBack,
    AssistantSkip,
    AssistantBrowser(Option<usize>),
    AssistantPlayer(Option<usize>),
    AssistantProfil(crate::assistant::Profil),
    AssistantSuggestion(usize, bool),
    AssistantPrivacy(usize, bool),
    AssistantInstall,
    AssistantFinish,

    // Operation longue suivie en direct (voir operation.rs)
    OpLine(String),
    OpFinished(ActionResult),
    ToggleLog,
    /// Abandonne les actions en attente; celle qui tourne continue.
    ClearQueue,
    CopyLog,
    DismissOperation,

    // Transverse
    Done(ActionResult),
    DismissToast,
    TaskPanicked,
}

pub struct App {
    core: Core,
    nav: nav_bar::Model,
    page: Page,

    // Applications
    query: String,
    apps: Loading<Vec<AppEntry>>,
    apps_view: AppsView,
    /// Etape du chargement en cours, affichee sous la barre d'attente.
    apps_stage: String,
    /// Numero du dernier chargement lance: une recherche relancee avant la fin
    /// de la precedente ne doit pas etre ecrasee par son resultat.
    apps_generation: u64,
    /// Source choisie dans la liste deroulante (Flathub ou DEB). Sans
    /// effet tant que l'installation DEB n'est pas activee.
    apps_source: String,
    /// Vignettes affichees (« Afficher plus »).
    apps_shown: usize,
    /// Le catalogue de Flathub est sur la machine.
    catalog_ready: bool,
    /// « Applications Windows » d'AuxiNux Shell est installe.
    windows_apps: bool,
    /// Vue dont `apps` porte la liste.
    apps_of: Option<AppsView>,
    sheet: Option<Sheet>,
    goodbye: Option<Goodbye>,
    /// Action en cours et actions en attente. Une seule tourne a la fois
    /// (verrou de dpkg); les autres suivent, dans l'ordre des clics.
    job: Option<Job>,
    queue: std::collections::VecDeque<Job>,

    // Noyaux
    kernel: Loading<Result<crate::kernel::KernelState, String>>,
    permissions: Loading<Result<Vec<crate::permissions::AppPerms>, String>>,
    pending_kernel_remove: Option<String>,

    // Mises a jour
    updates: Loading<Vec<AppEntry>>,
    /// Recherche de mises a jour incomplete: une liste vide n'est alors PAS
    /// « a jour » (audit du 2026-12-18).
    pub(crate) updates_warning: Option<String>,
    updates_stage: String,
    /// Detail des paquets du systeme deplie.
    updates_open: bool,
    /// Applications dont les nouveautes sont depliees.
    notes_open: std::collections::HashSet<String>,
    updates_generation: u64,
    os_version: String,
    /// Nouvelle version d'AuxiNux OS, annoncee en tete de la page Mises a jour.
    os_update: Option<crate::updates::OsUpdate>,

    // Sante
    health: Loading<HealthReport>,
    system: Loading<SystemReport>,
    /// Lancee seulement a la demande: dpkg --verify prend plusieurs secondes.
    integrity: Loading<crate::model::IntegrityReport>,

    // Restauration
    recovery: Loading<RecoveryState>,
    snapshot_description: String,
    /// Instantane dont la restauration attend confirmation.
    pending_rollback: Option<u32>,
    /// Points coches pour la suppression.
    selected_snapshots: std::collections::BTreeSet<u32>,
    /// La suppression des points coches attend confirmation.
    pending_delete: bool,
    /// Version de la reinitialisation dont le formulaire est ouvert.
    reset: Option<crate::reset::Version>,
    reset_account: crate::reset::Compte,
    /// « Je comprends que tout sera efface » est coche.
    reset_understood: bool,
    /// Montrer tous les points, et non les plus recents seulement.
    recovery_show_all: bool,

    // Sources
    apt_sources: Loading<Vec<AptSource>>,
    presets: Vec<SourcePreset>,
    remotes: Vec<FlatpakRemote>,
    /// Formulaire de depot personnalise (nom, corps deb822, URL de cle).
    custom_name: String,
    custom_body: String,
    custom_key_url: String,

    // Reglages
    apt_direct: bool,
    /// Installation d'applications DEB activee (`auxi set deb=true`).
    deb_apps: bool,
    profile: crate::profile::ProfileState,
    /// Bureau ouvert a la connexion (AuxiNux Shell ou KDE Plasma).
    desktop: crate::session::DesktopState,
    features: Loading<crate::features::FeaturesState>,

    // Assistant de premier demarrage
    assistant_step: usize,
    selection: crate::assistant::Selection,
    /// Vrai entre le clic sur « Installer » et la fin de l'installation.
    assistant_installing: bool,
    /// Bilan de la derniere installation de l'assistant: s'il existe, la page
    /// finale remplace le recapitulatif.
    assistant_bilan: Option<crate::assistant::Bilan>,

    /// Operation longue (installation, mise a jour) en cours ou terminee, avec
    /// sa progression et son journal.
    operation: Option<operation::Operation>,

    /// Derniere operation terminee, affichee en bandeau.
    toast: Option<ActionResult>,
    /// Nombre d'operations longues en cours, pour l'indicateur global.
    busy: usize,
    /// Session AuxiNux: empreinte des kdeglobals lus, pour suivre un
    /// changement de theme du shell (None hors de cette session).
    apparence: Option<Vec<Option<std::time::SystemTime>>>,
    /// Session AuxiNux Shell, dont les Parametres couvrent deja certaines
    /// pages: elles ne sont montrees que sous un autre bureau (Plasma...).
    pub(crate) in_shell: bool,
    /// Police du shell, reposee a chaque affichage (voir view()).
    police: Option<String>,
}

impl App {
    /// Source affichee par la page Applications: Flathub, sauf si DEB est
    /// choisi dans la liste deroulante (toujours offerte depuis la 0.7.0). A
    /// chaque ouverture du centre, on repart de Flathub.
    pub fn apps_source(&self) -> &str {
        if self.apps_source == SOURCE_DEB {
            SOURCE_DEB
        } else {
            SOURCE_FLATHUB
        }
    }

    /// Source visee par une fiche: celle de la page. La page n'affiche que les
    /// fiches qui l'ont; le repli ne sert qu'a ne jamais viser une source
    /// absente de la fiche.
    pub fn source_for(&self, app: &AppEntry) -> String {
        let source = self.apps_source();
        if app.has_source(source) {
            source.to_string()
        } else {
            app.default_source.clone()
        }
    }

    /// Libelle du bouton d'une application deja visee par une action.
    pub fn job_state(&self, target: &crate::model::Target) -> Option<&'static str> {
        let same = |t: &crate::model::Target| t.id == target.id && t.source == target.source;
        if self.op_running() {
            if let Some(job) = self.job.as_ref().filter(|j| same(&j.target)) {
                return Some(match job.kind {
                    Kind::Install => t!("Installation…", "Installing…"),
                    Kind::Remove { .. } => t!("Désinstallation…", "Uninstalling…"),
                    Kind::Update => t!("Mise à jour…", "Updating…"),
                });
            }
        }
        self.queue.iter().any(|j| same(&j.target)).then_some(t!("En attente…", "Waiting…"))
    }

    pub fn has_update(&self, target: &crate::model::Target) -> bool {
        self.updates.ready().is_some_and(|l| {
            l.iter().any(|e| e.default_source == target.source && e.id_for(&target.source) == target.id)
        })
    }

    /// Lance une action, ou la met en attente derriere celle qui tourne.
    fn submit(&mut self, job: Job) -> Task<Message> {
        if self.job_state(&job.target).is_some() {
            return Task::none();
        }
        if self.op_running() {
            self.queue.push_back(job);
            return Task::none();
        }
        self.job = Some(job.clone());
        self.launch(job.title(), move |on_line| job.run(on_line))
    }

    /// Fiche: tailles et capture affichee, demandees en arriere-plan.
    fn load_sheet(&mut self) -> Task<Message> {
        let Some(sheet) = &self.sheet else { return Task::none() };
        let target = sheet.target();
        let details = background(
            move || {
                let d = crate::apps::complete_details(&target.id, &target.source);
                (target, d)
            },
            |(t, d)| Message::SheetDetails(t.id, t.source, Box::new(d)),
        );
        Task::batch(vec![details, self.load_shot()])
    }

    fn load_shot(&self) -> Task<Message> {
        match self.sheet.as_ref().and_then(Sheet::missing_shot) {
            Some((_, url)) => background(
                move || {
                    let file = crate::shots::fetch(&url);
                    (url, file)
                },
                |(url, file)| Message::ShotLoaded(url, file),
            ),
            None => Task::none(),
        }
    }

    /// Relit l'etat d'installation de la fiche ouverte: elle vient d'une
    /// liste, et une action a pu changer cet etat depuis.
    fn refresh_sheet(&self) -> Task<Message> {
        let Some(sheet) = &self.sheet else { return Task::none() };
        let mut entry = Box::new(sheet.entry.clone());
        background(
            move || {
                crate::apps::refresh_installed(&mut entry);
                entry
            },
            Message::SheetState,
        )
    }

    fn start(&mut self) {
        self.busy += 1;
    }

    /// Vrai pendant une installation ou une mise a jour: les boutons qui en
    /// lanceraient une seconde sont alors inactifs.
    pub fn op_running(&self) -> bool {
        self.operation.as_ref().is_some_and(|op| op.running())
    }

    /// Lance une operation longue suivie en direct. Refusee si une autre tourne
    /// deja: les deux se disputeraient le verrou de dpkg.
    fn launch<F>(&mut self, title: String, work: F) -> Task<Message>
    where
        F: FnOnce(&mut dyn FnMut(&str)) -> ActionResult + Send + 'static,
    {
        if self.op_running() {
            return Task::none();
        }
        self.toast = None;
        self.operation = Some(operation::Operation::new(title));
        crate::task::streamed(work)
    }

    fn finish(&mut self) {
        self.busy = self.busy.saturating_sub(1);
    }

    fn load_apps_featured(&mut self) -> Task<Message> {
        self.apps_view = AppsView::Featured;
        self.reload_apps()
    }

    /// Recharge la page Applications dans la vue courante.
    fn reload_apps(&mut self) -> Task<Message> {
        if self.apps_view == AppsView::Kernel {
            return self.load_kernel();
        }
        if self.apps_view == AppsView::Permissions {
            return self.load_permissions();
        }
        // Une liste deja affichee le reste pendant sa relecture: la page ne
        // retombe pas sur la barre d'attente apres chaque installation.
        if self.apps.ready().is_none() || self.apps_of.as_ref() != Some(&self.apps_view) {
            self.apps = Loading::Busy;
            self.apps_shown = apps_page::PAGE;
        }
        self.apps_of = Some(self.apps_view.clone());
        self.apps_stage.clear();
        self.apps_generation += 1;
        let generation = self.apps_generation;
        self.start();
        let stage = move |label| Message::AppsStage(generation, label);
        let done = move |list| Message::AppsLoaded(generation, list);
        match self.apps_view.clone() {
            AppsView::Featured => staged(crate::apps::featured_with, stage, done),
            AppsView::Category(c) => {
                staged(move |on_stage| crate::apps::category_with(c, on_stage), stage, done)
            }
            AppsView::Installed => staged(crate::apps::list_installed_with, stage, done),
            AppsView::Search(q) => {
                staged(move |on_stage| crate::apps::search_with(&q, on_stage), stage, done)
            }
            AppsView::Kernel | AppsView::Permissions => unreachable!("traite plus haut"),
        }
    }

    fn load_permissions(&mut self) -> Task<Message> {
        self.permissions = Loading::Busy;
        self.start();
        background(crate::permissions::list, Message::PermissionsLoaded)
    }

    fn load_kernel(&mut self) -> Task<Message> {
        self.kernel = Loading::Busy;
        self.pending_kernel_remove = None;
        self.start();
        background(crate::kernel::load, Message::KernelLoaded)
    }

    fn load_updates(&mut self) -> Task<Message> {
        self.updates = Loading::Busy;
        self.updates_stage.clear();
        self.updates_generation += 1;
        let generation = self.updates_generation;
        self.start();
        // Second chargement en parallele: la version d'AuxiNux OS disponible.
        self.start();
        let os_update = background(crate::updates::os_update_available, Message::OsUpdateLoaded);
        let list = staged(
            crate::apps::scan_updates_with,
            move |label| Message::UpdatesStage(generation, label),
            move |scan| {
                let warning = scan.warning();
                Message::UpdatesLoaded(generation, scan.entries, warning)
            },
        );
        Task::batch(vec![list, os_update])
    }

    fn load_health(&mut self) -> Task<Message> {
        self.health = Loading::Busy;
        self.start();
        background(crate::health::report, Message::HealthLoaded)
    }

    fn load_features(&mut self) -> Task<Message> {
        self.features = Loading::Busy;
        self.start();
        background(crate::features::state, Message::FeaturesLoaded)
    }

    fn load_integrity(&mut self) -> Task<Message> {
        self.integrity = Loading::Busy;
        self.start();
        background(crate::health::integrity, Message::IntegrityLoaded)
    }

    fn load_recovery(&mut self) -> Task<Message> {
        self.recovery = Loading::Busy;
        self.start();
        background(crate::recovery::state, Message::RecoveryLoaded)
    }

    fn load_sources(&mut self) -> Task<Message> {
        self.apt_sources = Loading::Busy;
        self.start();
        background(
            || {
                (
                    crate::sources::list_apt_sources(),
                    crate::sources::list_source_presets(),
                    crate::sources::list_flatpak_remotes(),
                )
            },
            |(s, p, r)| Message::SourcesLoaded(s, p, r),
        )
    }

    /// Apres une action qui modifie l'etat systeme, on recharge la page
    /// concernee: laisser une liste perimee a l'ecran apres une installation
    /// est la premiere source de confusion signalee sur ce genre d'outil.
    fn reload_current_page(&mut self) -> Task<Message> {
        match self.page {
            Page::Apps => self.reload_apps(),
            Page::Updates => self.load_updates(),
            // Une verification deja faite est refaite: apres une reparation ou
            // une mise a jour, l'ancien constat serait faux.
            Page::Health if !matches!(self.integrity, Loading::Idle) => {
                let health = self.load_health();
                Task::batch(vec![health, self.load_integrity()])
            }
            Page::Health => self.load_health(),
            Page::Recovery => self.load_recovery(),
            Page::Sources => self.load_sources(),
            Page::Features => self.load_features(),
            Page::Settings | Page::Assistant => Task::none(),
        }
    }
}

impl Application for App {
    type Executor = executor::Default;
    /// Ce que la fenetre affiche a l'ouverture (voir `Ouverture`).
    type Flags = Ouverture;
    type Message = Message;

    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, ouverture: Self::Flags) -> (Self, Task<Self::Message>) {
        let apparence_lue = crate::apparence::lire();
        let apparence_suivie = apparence_lue.is_some();
        if apparence_suivie {
            // labwc dessine la barre de titre et ses boutons: l'en-tete de
            // libcosmic ne serait plus qu'une bande vide sous celle-ci.
            core.window.show_headerbar = false;
            core.window.sharp_corners = true;
        }
        let in_shell = crate::apparence::parametres_du_shell();
        let mut nav = nav_bar::Model::default();
        for (title, icon, page) in [
            // Le second nom de chaque ligne est celui que porte Breeze, qui
            // n'a pas toutes les variantes « -symbolic » d'Adwaita. Il doit
            // s'agir d'une icone MONOCHROME: une icone en couleur est teintee
            // d'un bloc et s'affiche en carre plein (« applications-all »,
            // constate en VM).
            (t!(
                "Applications",
                "Applications"
            ), ["system-software-install-symbolic", "view-app-grid-symbolic"], Page::Apps),
            (t!(
                "Mises à jour",
                "Updates"
            ), ["software-update-available-symbolic", "update-none"], Page::Updates),
            (t!(
                "Santé du système",
                "System health"
            ), ["utilities-system-monitor-symbolic", "speedometer"], Page::Health),
            (t!("Restauration", "Restore"), ["document-revert-symbolic", "edit-undo"], Page::Recovery),
            (t!("Sources", "Sources"), ["application-x-addon-symbolic", "repository"], Page::Sources),
            (t!(
                "Fonctionnalités AuxiNux",
                "AuxiNux features"
            ), ["starred-symbolic", "rating"], Page::Features),
            (t!("Réglages", "Settings"), ["preferences-system-symbolic", "configure"], Page::Settings),
        ] {
            // Lecteurs virtuels et activation: deja dans les Parametres du
            // Shell (demande d'aporler, 2026-12-28).
            if page == Page::Features && in_shell {
                continue;
            }
            nav.insert()
                .text(title)
                .icon(self::icon(icon[0], &icon[1..]))
                .data::<Page>(page);
        }
        nav.activate_position(0);

        let mut app = App {
            core,
            nav,
            page: Page::Apps,
            query: String::new(),
            apps: Loading::Idle,
            apps_view: AppsView::Featured,
            apps_stage: String::new(),
            apps_generation: 0,
            apps_source: SOURCE_FLATHUB.to_string(),
            apps_shown: apps_page::PAGE,
            catalog_ready: true,
            windows_apps: crate::features::windows_apps_available(),
            apps_of: None,
            sheet: None,
            goodbye: None,
            job: None,
            queue: Default::default(),
            kernel: Loading::Idle,
            permissions: Loading::Idle,
            pending_kernel_remove: None,
            updates: Loading::Idle,
            updates_warning: None,
            updates_stage: String::new(),
            updates_open: false,
            notes_open: Default::default(),
            updates_generation: 0,
            os_version: crate::updates::os_version(),
            os_update: None,
            health: Loading::Idle,
            integrity: Loading::Idle,
            system: Loading::Idle,
            recovery: Loading::Idle,
            snapshot_description: String::new(),
            pending_rollback: None,
            selected_snapshots: Default::default(),
            pending_delete: false,
            reset: None,
            reset_account: Default::default(),
            reset_understood: false,
            recovery_show_all: false,
            apt_sources: Loading::Idle,
            presets: Vec::new(),
            remotes: Vec::new(),
            custom_name: String::new(),
            custom_body: String::new(),
            custom_key_url: String::new(),
            apt_direct: crate::sources::apt_wrapper_enabled(),
            deb_apps: crate::sources::deb_apps_enabled(),
            profile: crate::profile::state(),
            desktop: crate::session::state(),
            features: Loading::Idle,
            assistant_step: 0,
            selection: crate::assistant::Selection::default(),
            assistant_installing: false,
            assistant_bilan: None,
            operation: None,
            toast: None,
            busy: 0,
            apparence: apparence_suivie
                .then(|| crate::apparence::empreinte(&crate::apparence::fichiers())),
            in_shell,
            police: apparence_lue.and_then(|a| a.police),
        };

        let task = match ouverture {
            Ouverture::Assistant => {
                app.page = Page::Assistant;
                deselect(&mut app.nav);
                Task::none()
            }
            Ouverture::Recherche(terme) => {
                app.query = terme;
                app.update(Message::SearchSubmit)
            }
            Ouverture::Accueil => app.load_apps_featured(),
            Ouverture::Installees => app.update(Message::ShowInstalled),
            Ouverture::Fiche(id) => {
                let list = app.load_apps_featured();
                let sheet = background(move || crate::apps::entry(&id), Message::Found);
                Task::batch(vec![list, sheet])
            }
            Ouverture::Page(page) => {
                let id = app.nav.iter().find(|id| app.nav.data::<Page>(*id) == Some(&page));
                if let Some(id) = id {
                    app.nav.activate(id);
                }
                app.update(Message::Page(page))
            }
        };
        let title = app.set_window_title(tf!(
            "Centre de contrôle — {}",
            "Control center — {}",
            app.os_version
        ));
        // Menage des vieilles captures, puis: le catalogue est-il la?
        let ready = background(
            || {
                crate::shots::clean();
                crate::apps::catalog_ready()
            },
            Message::CatalogReady,
        );
        (app, Task::batch(vec![task, title, ready]))
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        Some(&self.nav)
    }

    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        self.goodbye.as_ref().map(details_page::goodbye)
    }

    fn on_escape(&mut self) -> Task<Self::Message> {
        if self.goodbye.take().is_none() {
            self.sheet = None;
        }
        Task::none()
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> Task<Self::Message> {
        self.nav.activate(id);
        let page = self.nav.data::<Page>(id).copied().unwrap_or(Page::Apps);
        self.update(Message::Page(page))
    }

    fn update(&mut self, message: Message) -> Task<Self::Message> {
        match message {
            Message::Apparence => {
                let fichiers = crate::apparence::fichiers();
                let empreinte = crate::apparence::empreinte(&fichiers);
                if self.apparence.as_ref() == Some(&empreinte) {
                    return Task::none();
                }
                self.apparence = Some(empreinte);
                if let Some(a) = crate::apparence::lire() {
                    self.police = a.police.clone();
                    apparence::retenir_carte(&a);
                    return cosmic::command::set_theme(apparence::theme(&a));
                }
                Task::none()
            }
            Message::Page(page) => {
                self.page = page;
                self.toast = None;
                self.sheet = None;
                // Chargement paresseux: une section n'est interrogee qu'a sa
                // premiere ouverture. Tout charger au demarrage rendrait le
                // lancement aussi lent que l'operation la plus lente.
                match page {
                    Page::Apps if self.apps_view == AppsView::Kernel
                        && matches!(self.kernel, Loading::Idle) =>
                    {
                        self.load_kernel()
                    }
                    Page::Apps if self.apps_view == AppsView::Permissions
                        && matches!(self.permissions, Loading::Idle) =>
                    {
                        self.load_permissions()
                    }
                    Page::Apps if matches!(self.apps, Loading::Idle) => self.load_apps_featured(),
                    Page::Updates if matches!(self.updates, Loading::Idle) => self.load_updates(),
                    Page::Health if matches!(self.health, Loading::Idle) => {
                        self.system = Loading::Busy;
                        self.start();
                        Task::batch(vec![
                            self.load_health(),
                            background(|| crate::system::info(true), Message::SystemLoaded),
                        ])
                    }
                    Page::Recovery if matches!(self.recovery, Loading::Idle) => {
                        self.load_recovery()
                    }
                    Page::Sources if matches!(self.apt_sources, Loading::Idle) => {
                        self.load_sources()
                    }
                    // Toujours relu: l'activation et les lecteurs se changent
                    // aussi dans les Parametres du Shell, pendant que le Center est ouvert.
                    Page::Features => self.load_features(),
                    _ => Task::none(),
                }
            }

            // --- Applications ---
            Message::SearchInput(q) => {
                self.query = q;
                // Installees: la vue filtre d'elle-meme.
                if self.apps_view == AppsView::Installed {
                    return Task::none();
                }
                let term = self.query.trim().to_string();
                if term.chars().count() < 2 {
                    // Champ vide: retour a la selection.
                    return if term.is_empty() && matches!(self.apps_view, AppsView::Search(_)) {
                        self.load_apps_featured()
                    } else {
                        Task::none()
                    };
                }
                // Une recherche complete depassee ne doit pas revenir ecraser
                // celle-ci.
                self.apps_generation += 1;
                let generation = self.apps_generation;
                // Une courte pause avant de chercher: seule la derniere lettre
                // d'un mot tape d'une traite lance une recherche.
                cosmic::task::future(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                    Message::QuickSearch(generation, term)
                })
            }
            Message::QuickSearch(generation, term) => {
                if generation != self.apps_generation {
                    return Task::none();
                }
                background(
                    move || {
                        let list = crate::apps::quick_search(&term);
                        (term, list)
                    },
                    move |(term, list)| Message::QuickResults(generation, term, list),
                )
            }
            Message::QuickResults(generation, term, list) => {
                // Rien au catalogue: Entree cherche aussi dans tous les paquets.
                if generation == self.apps_generation {
                    self.apps_view = AppsView::Search(term);
                    self.apps_of = Some(self.apps_view.clone());
                    self.apps_shown = apps_page::PAGE;
                    self.apps = Loading::Ready(list);
                }
                Task::none()
            }
            Message::SearchClear => {
                self.query.clear();
                if self.apps_view == AppsView::Installed {
                    Task::none()
                } else {
                    self.load_apps_featured()
                }
            }
            Message::SearchSubmit => {
                if self.apps_view == AppsView::Installed {
                    return Task::none();
                }
                let q = self.query.trim().to_string();
                if q.chars().count() < 2 {
                    return self.load_apps_featured();
                }
                self.apps_view = AppsView::Search(q);
                // La liste trouvee pendant la frappe reste affichee pendant la
                // recherche complete; vide, elle cede la place a l'attente.
                if self.apps.ready().is_some_and(Vec::is_empty) {
                    self.apps = Loading::Busy;
                }
                self.reload_apps()
            }
            Message::ShowFeatured => {
                self.query.clear();
                self.load_apps_featured()
            }
            Message::ShowCategory(category) => {
                self.query.clear();
                self.apps_view = AppsView::Category(category);
                self.reload_apps()
            }
            Message::ShowInstalled => {
                self.query.clear();
                self.apps_view = AppsView::Installed;
                self.reload_apps()
            }
            Message::ShowMore => {
                self.apps_shown += apps_page::PAGE;
                Task::none()
            }
            Message::CatalogReady(ready) => {
                self.catalog_ready = ready;
                Task::none()
            }
            Message::DownloadCatalog => self.launch(
                t!("Téléchargement du catalogue", "Downloading the catalogue").into(),
                crate::apps::download_catalog,
            ),
            Message::AppsStage(generation, label) => {
                if generation == self.apps_generation {
                    self.apps_stage = label;
                }
                Task::none()
            }
            Message::AppsLoaded(generation, list) => {
                self.finish();
                if generation == self.apps_generation {
                    self.apps = Loading::Ready(list);
                }
                // Une recherche ou un rayon a pu telecharger le catalogue.
                background(crate::apps::catalog_ready, Message::CatalogReady)
            }
            Message::AppsSource(index) => {
                if let Some(source) = APPS_SOURCES.get(index) {
                    self.apps_source = source.to_string();
                }
                Task::none()
            }
            Message::Do(kind, target) => self.submit(Job { kind, target }),
            Message::OpenApp(target) => {
                let r = crate::apps::open(&target);
                self.toast = (!r.ok).then_some(r);
                Task::none()
            }

            // --- Fiche ---
            Message::OpenSheet(entry, source) => {
                self.sheet = Some(Sheet::new(*entry, source));
                self.load_sheet()
            }
            Message::Found(entry) => match entry {
                Some(entry) => {
                    let source = entry.default_source.clone();
                    self.update(Message::OpenSheet(Box::new(entry), source))
                }
                None => {
                    self.toast = Some(ActionResult::err(t!(
                        "Cette application n'est pas dans le catalogue.",
                        "This application is not in the catalogue."
                    )));
                    Task::none()
                }
            },
            Message::CloseSheet => {
                self.sheet = None;
                Task::none()
            }
            Message::SheetSource(source) => {
                if let Some(old) = self.sheet.take() {
                    self.sheet = Some(Sheet { english: old.english, ..Sheet::new(old.entry, source) });
                }
                self.load_sheet()
            }
            Message::SheetEnglish(english) => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.english = english;
                }
                Task::none()
            }
            Message::SheetDetails(id, source, details) => {
                if let Some(sheet) = self.sheet.as_mut() {
                    let target = sheet.target();
                    if target.id == id && target.source == source {
                        sheet.details = *details;
                        sheet.complete = true;
                    }
                }
                Task::none()
            }
            Message::SheetState(entry) => {
                if let Some(sheet) = self.sheet.as_mut().filter(|s| s.entry.id == entry.id) {
                    sheet.entry = *entry;
                }
                Task::none()
            }
            Message::Shot(index) => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.shot = index.min(sheet.pictures.len().saturating_sub(1));
                }
                self.load_shot()
            }
            Message::ShotLoaded(url, file) => {
                if let Some(sheet) = &mut self.sheet {
                    if let Some(i) = sheet.details.shots.iter().position(|s| s.url == url) {
                        sheet.pictures[i] = file.map_or(Picture::Failed, Picture::Ready);
                    }
                }
                Task::none()
            }

            // --- Desinstallation ---
            Message::AskRemove(target) => {
                let deb = (target.source == SOURCE_DEB).then(|| target.id.clone());
                self.goodbye = Some(Goodbye::new(target));
                match deb {
                    Some(id) => background(
                        move || {
                            let preview = crate::apps::removal_preview(&id);
                            (id, preview)
                        },
                        |(id, preview)| Message::RemovePreview(id, preview),
                    ),
                    None => Task::none(),
                }
            }
            Message::RemovePreview(id, preview) => {
                if let Some(ask) = self.goodbye.as_mut().filter(|a| a.target.id == id) {
                    ask.preview = Loading::Ready(preview);
                }
                Task::none()
            }
            Message::RemoveData(on) => {
                if let Some(ask) = &mut self.goodbye {
                    ask.delete_data = on;
                }
                Task::none()
            }
            Message::CancelRemove => {
                self.goodbye = None;
                Task::none()
            }
            Message::ConfirmRemove => match self.goodbye.take() {
                Some(ask) if ask.allowed() => {
                    let kind = Kind::Remove { delete_data: ask.delete_data };
                    self.submit(Job { kind, target: ask.target })
                }
                _ => Task::none(),
            },

            // --- Permissions Flatpak ---
            Message::ShowPermissions => {
                self.query.clear();
                self.apps_view = AppsView::Permissions;
                self.reload_apps()
            }
            Message::PermissionsLoaded(list) => {
                self.finish();
                self.permissions = Loading::Ready(list);
                Task::none()
            }
            // Surcharges PAR UTILISATEUR: ni invite polkit, ni operation
            // longue; Done recharge la vue avec l'etat reel.
            Message::PermissionSet(app_id, perm, allow) => {
                self.start();
                background(move || crate::permissions::set(&app_id, perm, allow), Message::Done)
            }
            Message::PermissionsReset(app_id) => {
                self.start();
                background(move || crate::permissions::reset(&app_id), Message::Done)
            }

            // --- Noyaux ---
            Message::ShowKernel => {
                self.query.clear();
                self.apps_view = AppsView::Kernel;
                self.reload_apps()
            }
            Message::KernelLoaded(state) => {
                self.finish();
                self.kernel = Loading::Ready(state);
                Task::none()
            }
            Message::KernelInstall(version) => {
                self.launch(tf!(
                    "Installation du noyau {version}",
                    "Installing kernel {version}"
                ), move |on_line| {
                    crate::kernel::install(&version, on_line)
                })
            }
            Message::KernelUpdate => {
                self.launch(t!(
                    "Mise à jour des noyaux",
                    "Updating kernels"
                ).into(), crate::kernel::update)
            }
            Message::KernelActivate(version) => {
                let title = if version == "latest" {
                    t!("Retour au noyau le plus récent", "Going back to the latest kernel").to_string()
                } else {
                    tf!("Activation du noyau {version}", "Activating kernel {version}")
                };
                self.launch(title, move |on_line| crate::kernel::activate(&version, on_line))
            }
            Message::KernelConfirmRemove(version) => {
                // Comme une restauration: jamais d'un seul clic.
                self.pending_kernel_remove = version;
                Task::none()
            }
            Message::KernelRemove(version) => {
                self.pending_kernel_remove = None;
                self.launch(tf!(
                    "Désinstallation du noyau {version}",
                    "Uninstalling kernel {version}"
                ), move |on_line| {
                    crate::kernel::remove(&version, on_line)
                })
            }
            Message::KernelDevSource(enabled) => self.launch(
                if enabled {
                    t!("Activation des noyaux en essai", "Enabling test kernels").into()
                } else {
                    t!("Désactivation des noyaux en essai", "Disabling test kernels").into()
                },
                move |on_line| crate::kernel::set_dev_source(enabled, on_line),
            ),

            // --- Mises a jour ---
            Message::RefreshIndexes => {
                // Rafraichir les index AVANT de lister les mises a jour: sans
                // cela, l'utilisateur qui vient d'activer un depot ne voit rien
                // de nouveau et croit le depot cassé.
                self.launch(
                    t!("Recherche des mises à jour", "Checking for updates").into(),
                    crate::updates::refresh_indexes,
                )
            }
            Message::UpdatesStage(generation, label) => {
                if generation == self.updates_generation {
                    self.updates_stage = label;
                }
                Task::none()
            }
            Message::OsUpdateLoaded(update) => {
                self.finish();
                self.os_update = update;
                Task::none()
            }
            Message::UpdatesLoaded(generation, list, warning) => {
                self.finish();
                if generation == self.updates_generation {
                    self.updates = Loading::Ready(list);
                    self.updates_warning = warning;
                }
                Task::none()
            }
            Message::UpgradeAll => {
                self.launch(t!(
                    "Mise à jour du système",
                    "Updating the system"
                ).into(), crate::updates::upgrade_all)
            }
            Message::UpgradeOs => self.launch(
                t!("Mise à jour d'AuxiNux OS", "Updating AuxiNux OS").into(),
                crate::updates::upgrade_os,
            ),
            Message::UpdateApps => {
                let jobs: Vec<Job> = self
                    .updates
                    .ready()
                    .into_iter()
                    .flatten()
                    .filter(|e| e.default_source == SOURCE_FLATHUB)
                    .map(|e| Job { kind: Kind::Update, target: e.target(SOURCE_FLATHUB) })
                    .collect();
                Task::batch(jobs.into_iter().map(|j| self.submit(j)).collect::<Vec<_>>())
            }
            Message::ToggleSystemUpdates => {
                self.updates_open = !self.updates_open;
                Task::none()
            }
            Message::ToggleNotes(id) => {
                if !self.notes_open.remove(&id) {
                    self.notes_open.insert(id);
                }
                Task::none()
            }

            // --- Sante ---
            Message::RefreshHealth => self.load_health(),
            Message::HealthLoaded(report) => {
                self.finish();
                self.health = Loading::Ready(report);
                Task::none()
            }
            Message::CheckIntegrity => self.load_integrity(),
            Message::IntegrityLoaded(report) => {
                self.finish();
                self.integrity = Loading::Ready(report);
                Task::none()
            }
            Message::RepairSystem => {
                self.launch(t!(
                    "Réparation d'AuxiNux OS",
                    "Repairing AuxiNux OS"
                ).into(), crate::health::repair)
            }
            Message::SystemLoaded(report) => {
                self.finish();
                self.system = Loading::Ready(report);
                Task::none()
            }

            // --- Restauration ---
            Message::RefreshRecovery => self.load_recovery(),
            Message::RecoveryLoaded(state) => {
                self.finish();
                // Un point coche a pu partir entre-temps (menage de snapper).
                let ok = crate::recovery::supprimables(
                    &crate::recovery::points(&state.snapshots),
                    state.demarre_sur,
                );
                self.selected_snapshots.retain(|n| ok.contains(n));
                self.pending_delete &= !self.selected_snapshots.is_empty();
                self.recovery = Loading::Ready(state);
                Task::none()
            }
            Message::SnapshotDescription(d) => {
                self.snapshot_description = d;
                Task::none()
            }
            Message::CreateSnapshot => {
                let desc = if self.snapshot_description.trim().is_empty() {
                    t!("Instantané manuel", "Manual snapshot").to_string()
                } else {
                    self.snapshot_description.trim().to_string()
                };
                self.snapshot_description.clear();
                self.start();
                background(move || crate::recovery::create_snapshot(&desc), Message::Done)
            }
            Message::ConfirmRollback(number) => {
                // Une restauration ne doit jamais partir d'un seul clic: elle
                // remplace la racine du systeme.
                self.pending_delete = false;
                self.reset = None;
                self.pending_rollback = number;
                Task::none()
            }
            Message::ToggleAllSnapshots => {
                self.recovery_show_all = !self.recovery_show_all;
                Task::none()
            }
            Message::Rollback(number) => {
                self.pending_rollback = None;
                self.start();
                background(move || crate::recovery::rollback(number), Message::Done)
            }
            Message::SelectSnapshot(number, on) => {
                // La question posee portait sur une autre selection.
                self.pending_delete = false;
                if on {
                    self.selected_snapshots.insert(number);
                } else {
                    self.selected_snapshots.remove(&number);
                }
                Task::none()
            }
            Message::SelectAllSnapshots(on) => {
                self.pending_delete = false;
                self.selected_snapshots.clear();
                if on {
                    if let Some(state) = self.recovery.ready() {
                        self.selected_snapshots.extend(crate::recovery::supprimables(
                            &crate::recovery::points(&state.snapshots),
                            state.demarre_sur,
                        ));
                    }
                    // Rien n'est coche sans etre visible.
                    self.recovery_show_all = true;
                }
                Task::none()
            }
            Message::ConfirmDeleteSnapshots(ask) => {
                // Une seule question ouverte a la fois sur la page.
                self.pending_rollback = None;
                self.reset = None;
                self.pending_delete = ask && !self.selected_snapshots.is_empty();
                Task::none()
            }
            Message::DeleteSnapshots => {
                self.pending_delete = false;
                let numbers: Vec<u32> =
                    std::mem::take(&mut self.selected_snapshots).into_iter().collect();
                if numbers.is_empty() {
                    return Task::none();
                }
                self.start();
                background(move || crate::recovery::delete_snapshots(&numbers), Message::Done)
            }

            // --- Reinitialisation ---
            Message::ResetChoose(version) => {
                self.pending_rollback = None;
                self.pending_delete = false;
                self.reset = version;
                self.reset_account = Default::default();
                self.reset_understood = false;
                Task::none()
            }
            Message::ResetFullName(v) => {
                self.reset_account.nom_complet = v;
                Task::none()
            }
            Message::ResetUser(v) => {
                self.reset_account.utilisateur = v;
                Task::none()
            }
            Message::ResetPassword(v) => {
                self.reset_account.mot_de_passe = v;
                Task::none()
            }
            Message::ResetPasswordAgain(v) => {
                self.reset_account.confirmation = v;
                Task::none()
            }
            Message::ResetUnderstood(v) => {
                self.reset_understood = v;
                Task::none()
            }
            Message::ResetStart => {
                let account = std::mem::take(&mut self.reset_account);
                match self.reset.take() {
                    Some(crate::reset::Version::Garder) => self.launch(
                        t!("Réinitialisation d'AuxiNux OS", "Resetting AuxiNux OS").into(),
                        crate::reset::keep,
                    ),
                    Some(crate::reset::Version::Effacer)
                        if self.reset_understood && account.probleme().is_none() =>
                    {
                        self.reset_understood = false;
                        self.launch(
                            t!("Réinitialisation d'AuxiNux OS", "Resetting AuxiNux OS").into(),
                            move |on_line| crate::reset::erase(&account, on_line),
                        )
                    }
                    _ => Task::none(),
                }
            }
            Message::Restart => {
                self.start();
                background(crate::reset::restart, Message::Done)
            }

            // --- Sources ---
            Message::RefreshSources => self.load_sources(),
            Message::SourcesLoaded(sources, presets, remotes) => {
                self.finish();
                self.apt_sources = Loading::Ready(sources);
                self.presets = presets;
                self.remotes = remotes;
                Task::none()
            }
            Message::ToggleAptSource(file, enabled) if crate::sources::is_kernel_dev_source(&file) => {
                self.update(Message::KernelDevSource(enabled))
            }
            Message::ToggleAptSource(file, enabled) => {
                self.start();
                background(
                    move || crate::sources::set_apt_source_enabled(&file, enabled),
                    Message::Done,
                )
            }
            Message::RemoveAptSource(file) => {
                self.start();
                background(move || crate::sources::remove_apt_source(&file), Message::Done)
            }
            Message::AddPreset(id) => {
                self.start();
                background(move || crate::sources::add_source_preset(&id), Message::Done)
            }
            Message::ToggleRemote(name, enabled) => {
                self.start();
                background(
                    move || crate::sources::set_flatpak_remote_enabled(&name, enabled),
                    Message::Done,
                )
            }
            Message::CustomName(v) => {
                self.custom_name = v;
                Task::none()
            }
            Message::CustomBody(v) => {
                self.custom_body = v;
                Task::none()
            }
            Message::CustomKeyUrl(v) => {
                self.custom_key_url = v;
                Task::none()
            }
            Message::AddCustomSource => {
                let name = self.custom_name.trim().to_string();
                let body = self.custom_body.clone();
                let key = self.custom_key_url.trim().to_string();
                if name.is_empty() || body.trim().is_empty() {
                    self.toast = Some(ActionResult::err(
                        t!(
                            "Renseignez au moins un nom et un corps deb822 (Types:, URIs:, \
                             Suites:…).",
                            "Enter at least a name and a deb822 body (Types:, URIs:, Suites:…)."
                        ),
                    ));
                    return Task::none();
                }
                self.custom_name.clear();
                self.custom_body.clear();
                self.custom_key_url.clear();
                self.start();
                background(
                    move || crate::sources::add_custom_apt_source(&name, &body, &key),
                    Message::Done,
                )
            }

            // --- Reglages ---
            Message::ToggleAptPolicy(enabled) => {
                self.apt_direct = enabled;
                self.start();
                background(move || crate::sources::set_apt_wrapper(enabled), Message::Done)
            }
            Message::ToggleDebApps(enabled) => {
                self.deb_apps = enabled;
                self.start();
                background(move || crate::sources::set_deb_apps(enabled), Message::Done)
            }
            Message::SetProfile(name) => {
                self.start();
                background(move || crate::profile::set(&name), Message::Done)
            }
            Message::SetDesktopSession(id) => {
                self.start();
                background(move || crate::session::set(&id), Message::Done)
            }
            Message::InstallPlasma => {
                self.launch(t!(
                    "Installation de KDE Plasma",
                    "Installing KDE Plasma"
                ).into(), crate::session::install_plasma)
            }
            Message::RemovePlasma => {
                self.launch(t!(
                    "Retrait de KDE Plasma",
                    "Removing KDE Plasma"
                ).into(), crate::session::remove_plasma)
            }
            // --- Fonctionnalites AuxiNux ---
            Message::RefreshFeatures => self.load_features(),
            Message::FeaturesLoaded(state) => {
                self.finish();
                self.features = Loading::Ready(state);
                Task::none()
            }
            Message::SetDrives(enabled) => {
                self.start();
                background(move || crate::features::set_drives(enabled), Message::Done)
            }
            Message::SetDrivesDisplay(mode) => {
                self.start();
                background(move || crate::features::set_display(&mode), Message::Done)
            }
            Message::OpenDriveOptions => {
                let r = crate::features::open_drive_options();
                self.toast = (!r.ok).then_some(r);
                Task::none()
            }
            Message::OpenShellSettings(page) => {
                let r = crate::features::open_settings(&page);
                self.toast = (!r.ok).then_some(r);
                Task::none()
            }
            Message::OpenSystemSettings => {
                crate::system::open_system_settings();
                Task::none()
            }
            Message::OpenWindowsApps => {
                let r = crate::features::open_windows_apps();
                self.toast = (!r.ok).then_some(r);
                Task::none()
            }
            Message::OpenUrl(url) => {
                let _ = open::that_detached(url);
                Task::none()
            }

            // --- Assistant de premier demarrage ---
            Message::AssistantRestart => {
                // Pendant que l'assistant installe: ses choix et son bilan
                // seraient remis a zero sous une installation qui continue.
                if self.op_running() {
                    return Task::none();
                }
                self.assistant_step = 0;
                self.selection = crate::assistant::Selection::default();
                self.assistant_bilan = None;
                self.page = Page::Assistant;
                deselect(&mut self.nav);
                Task::none()
            }
            Message::AssistantNext => {
                self.assistant_step = (self.assistant_step + 1).min(assistant_page::STEPS - 1);
                Task::none()
            }
            Message::AssistantBack => {
                self.assistant_step = self.assistant_step.saturating_sub(1);
                Task::none()
            }
            Message::AssistantSkip => {
                // « Passer » vaut reponse: l'assistant ne s'ouvrira plus a
                // chaque session, et il reste ici.
                let _ = crate::assistant::mark_done();
                self.nav.activate_position(0);
                // Le changement de page efface le bandeau: on le pose apres.
                let task = self.update(Message::Page(Page::Apps));
                self.toast = Some(ActionResult::ok(
                    t!(
                        "Assistant passé. Vous pouvez le relancer à tout moment: Réglages, « \
                         Relancer l'assistant ».",
                        "Assistant skipped. You can run it again at any time: Settings, “Run the \
                         assistant again”."
                    ),
                ));
                task
            }
            Message::AssistantBrowser(choice) => {
                self.selection.navigateur = choice;
                Task::none()
            }
            Message::AssistantPlayer(choice) => {
                self.selection.lecteur = choice;
                Task::none()
            }
            Message::AssistantProfil(profil) => {
                self.selection.set_profil(profil);
                Task::none()
            }
            Message::AssistantSuggestion(index, on) => {
                if let Some(slot) = self.selection.suggestions.get_mut(index) {
                    *slot = on;
                }
                Task::none()
            }
            Message::AssistantPrivacy(index, on) => {
                if let Some(slot) = self.selection.vie_privee.get_mut(index) {
                    *slot = on;
                }
                Task::none()
            }
            Message::AssistantInstall => {
                if self.op_running() {
                    return Task::none();
                }
                let selection = self.selection.clone();
                self.assistant_installing = true;
                self.assistant_bilan = None;
                self.launch(t!(
                    "Installation de vos applications",
                    "Installing your applications"
                ).into(), move |on_line| {
                    crate::assistant::apply(&selection, on_line)
                })
            }
            Message::AssistantFinish => {
                // Le bilan est sur la page finale: le panneau d'operation, qui
                // dit la meme chose, n'a plus de raison de rester affiche.
                self.operation = None;
                self.nav.activate_position(0);
                self.update(Message::Page(Page::Apps))
            }

            // --- Operation longue ---
            Message::OpLine(line) => {
                if let Some(op) = self.operation.as_mut() {
                    op.feed(&line);
                }
                Task::none()
            }
            Message::OpFinished(result) => {
                self.job = None;
                let sheet = self.refresh_sheet();
                // Action suivante. Un echec est dit dans le bandeau: le panneau
                // passe a la suivante, son message y serait perdu.
                if let Some(next) = self.queue.pop_front() {
                    let failed = (!result.ok).then(|| {
                        let title = self.operation.as_ref().map(|o| o.title.clone()).unwrap_or_default();
                        ActionResult::err(tf!(
                            "{title} — échec: {}",
                            "{title} — failed: {}",
                            result.message
                        ))
                    });
                    self.operation = None;
                    let task = self.submit(next);
                    self.toast = failed;
                    return Task::batch(vec![sheet, task]);
                }
                // Fin de l'installation de l'assistant: on passe a la page
                // finale, qui dit ce qui est installe et ce qui a echoue, au
                // lieu de laisser le recapitulatif et son bouton « Installer ».
                if std::mem::take(&mut self.assistant_installing) {
                    // Relue a la prochaine visite: sinon les applications que
                    // l'assistant vient d'installer y restent « a installer ».
                    if self.page != Page::Apps {
                        self.apps = Loading::Idle;
                    }
                    self.assistant_bilan = Some(crate::assistant::bilan(
                        &self.selection,
                        &result,
                        |app| app.desktop_file().1.exists(),
                    ));
                }
                if let Some(op) = self.operation.as_mut() {
                    op.result = Some(result);
                }
                // La liste des mises a jour est perimee des qu'un paquet a
                // bouge. Si l'utilisateur est sur une autre page, elle sera
                // relue a sa prochaine visite: sinon il verrait encore les
                // paquets qu'il vient de mettre a jour, et recommencerait.
                if self.page != Page::Updates {
                    self.updates = Loading::Idle;
                }
                // Meme raison pour la verification d'integrite: elle sera
                // refaite a la demande (sur la page Sante, elle l'est tout de
                // suite par reload_current_page).
                if self.page != Page::Health {
                    self.integrity = Loading::Idle;
                }
                // Meme raison pour les noyaux: une mise a jour du systeme ou la
                // page Sources peuvent les avoir changes.
                if self.page != Page::Apps || self.apps_view != AppsView::Kernel {
                    self.kernel = Loading::Idle;
                }
                // Le Center est un paquet DEB depuis la 0.2.1: une mise a jour
                // du systeme peut l'avoir remplace pendant qu'il tourne. Le
                // binaire en memoire reste l'ancien jusqu'a sa reouverture.
                // Une nouvelle version d'AuxiNux OS a pu etre installee:
                // os-release a change.
                self.os_version = crate::updates::os_version();
                // KDE Plasma installe ou retire depuis Reglages: la carte
                // « Bureau » doit montrer l'etat reel.
                self.desktop = crate::session::state();
                if let Some(version) = crate::updates::center_updated() {
                    self.toast = Some(ActionResult::ok(tf!(
                        "AuxiNux OS Center a été mis à jour (version {version}). Fermez-le et \
                         rouvrez-le pour utiliser la nouvelle version.",
                        "AuxiNux OS Center has been updated (version {version}). Close it and \
                         open it again to use the new version."
                    )));
                }
                Task::batch(vec![sheet, self.reload_current_page()])
            }
            Message::ClearQueue => {
                self.queue.clear();
                Task::none()
            }
            Message::ToggleLog => {
                if let Some(op) = self.operation.as_mut() {
                    op.show_log = !op.show_log;
                }
                Task::none()
            }
            Message::CopyLog => match &self.operation {
                Some(op) => cosmic::iced::clipboard::write::<cosmic::Action<Message>>(op.log_text()),
                None => Task::none(),
            },
            Message::DismissOperation => {
                if !self.op_running() {
                    self.operation = None;
                }
                Task::none()
            }

            // --- Transverse ---
            Message::Done(result) => {
                self.finish();
                // La politique APT affichee doit refleter l'etat REEL: si
                // l'utilisateur annule l'invite polkit, le bouton doit revenir
                // en arriere au lieu de mentir.
                self.apt_direct = crate::sources::apt_wrapper_enabled();
                self.deb_apps = crate::sources::deb_apps_enabled();
                // Meme raison pour le profil d'usage: si l'invite polkit est
                // annulee, la carte doit afficher le profil REEL, pas celui
                // qu'on vient de cliquer.
                self.profile = crate::profile::state();
                self.desktop = crate::session::state();
                self.toast = Some(result);
                self.reload_current_page()
            }
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
            Message::TaskPanicked => {
                self.finish();
                self.toast = Some(ActionResult::err(
                    t!(
                        "L'opération s'est interrompue de façon inattendue. Réessayez; si le \
                         problème persiste, lancez la même action dans un terminal avec « auxi » \
                         pour voir le message complet.",
                        "The operation stopped unexpectedly. Try again; if the problem persists, \
                         run the same action in a terminal with “auxi” to see the full message."
                    ),
                ));
                Task::none()
            }
        }
    }

    fn subscription(&self) -> cosmic::iced::Subscription<Self::Message> {
        // Une lecture de dates toutes les deux secondes, fenetre ouverte et
        // dans la session AuxiNux seulement: le clair/sombre automatique du
        // shell bascule au coucher du soleil, sans autre signal.
        if self.apparence.is_some() {
            cosmic::iced::time::every(std::time::Duration::from_secs(2)).map(|_| Message::Apparence)
        } else {
            cosmic::iced::Subscription::none()
        }
    }

    fn view(&self) -> Element<'_, Self::Message> {
        // libcosmic recharge sa configuration (police Open Sans comprise)
        // juste apres le lancement, apres notre reglage: on la repose avant
        // de dessiner. Une simple lecture quand rien n'a change.
        if let Some(famille) = &self.police {
            apparence::garder_police(famille);
        }
        let content = match self.page {
            Page::Apps => apps_page::view(self),
            Page::Updates => updates_page::view(self),
            Page::Health => health_page::view(self),
            Page::Recovery => recovery_page::view(self),
            Page::Sources => sources_page::view(self),
            Page::Features => features_page::view(self),
            Page::Settings => settings_page::view(self),
            Page::Assistant => assistant_page::view(self),
        };

        let mut column = cosmic::widget::Column::new().spacing(12).push(content);

        if self.busy > 0 {
            column = column.push(widgets::activity(self.busy));
        }

        // Reste affichee d'une page a l'autre: on peut naviguer pendant une
        // mise a jour, et en retrouver le resultat ensuite.
        if let Some(op) = &self.operation {
            column = column.push(operation::view(op, &self.queue));
        }

        if let Some(toast) = &self.toast {
            column = column.push(widgets::toast(toast));
        }

        cosmic::widget::container(column)
            .padding(20)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .into()
    }
}

// ---------------------------------------------------------------------------
// Fragments partages entre les pages
// ---------------------------------------------------------------------------

pub mod widgets {
    use super::*;
    use cosmic::widget;

    /// Bandeau de resultat. Les erreurs d'apt/flatpak sont verbeuses: on les
    /// affiche telles quelles plutot que de les resumer, car c'est ce texte que
    /// l'utilisateur copiera pour demander de l'aide.
    pub fn toast(result: &ActionResult) -> Element<'_, Message> {
        let icon = if result.ok {
            super::icon("emblem-ok-symbolic", &["object-select-symbolic"])
        } else {
            super::icon("dialog-error-symbolic", &["dialog-error", "data-error"])
        };
        widget::container(
            widget::Row::new()
                .spacing(10)
                .align_y(iced::Alignment::Center)
                .push(icon.size(16))
                .push(widget::text::body(result.message.clone()).width(iced::Length::Fill))
                .push(
                    widget::button::text(t!("Fermer", "Close"))
                        .on_press(Message::DismissToast),
                ),
        )
        .class(apparence::carte())
        .padding(12)
        .width(iced::Length::Fill)
        .into()
    }

    /// En-tete de page: titre, sous-titre et actions a droite.
    pub fn header<'a>(
        title: &'a str,
        subtitle: impl Into<String>,
        actions: Vec<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let mut right = widget::Row::new().spacing(8).align_y(iced::Alignment::Center);
        for action in actions {
            right = right.push(action);
        }
        widget::Row::new()
            .spacing(16)
            .align_y(iced::Alignment::Center)
            .push(
                widget::Column::new()
                    .spacing(2)
                    .width(iced::Length::Fill)
                    .push(widget::text::title3(title))
                    .push(widget::text::caption(subtitle.into())),
            )
            .push(right)
            .into()
    }

    /// Bandeau d'activite global. Il compte les operations en cours pour que
    /// l'utilisateur sache qu'il se passe quelque chose meme quand il a change
    /// de page entre-temps -- ce qui est justement ce que l'asynchrone permet.
    pub fn activity(count: usize) -> Element<'static, Message> {
        widget::container(
            widget::Row::new()
                .spacing(10)
                .align_y(iced::Alignment::Center)
                .push(super::icon("content-loading-symbolic", &["process-working-symbolic"]).size(16))
                .push(widget::text::caption(if count > 1 {
                    tf!("{count} opérations en cours…", "{count} operations in progress…")
                } else {
                    t!("Opération en cours…", "Operation in progress…").to_string()
                })),
        )
        .class(apparence::carte())
        .padding(10)
        .width(iced::Length::Fill)
        .into()
    }

    /// Etat « en cours de chargement », avec un texte qui dit CE QUI est en
    /// cours: un indicateur muet ne distingue pas une attente d'un blocage.
    pub fn busy(what: &str) -> Element<'_, Message> {
        loading(what, "")
    }

    /// Etape d'un chargement, ou un texte d'attente tant que le fil de travail
    /// ne l'a pas encore annoncee: la page ne saute pas a la premiere etape.
    pub fn stage_or_start(stage: &str) -> &str {
        if stage.is_empty() {
            t!("Démarrage…", "Starting…")
        } else {
            stage
        }
    }

    /// `busy`, avec une barre animee et l'etape en cours (`detail`, vide si
    /// le chargement ne l'a pas encore annoncee). La barre bouge tant que
    /// l'interface vit: c'est ce qui distingue une attente d'un gel.
    pub fn loading<'a>(what: &'a str, detail: &'a str) -> Element<'a, Message> {
        let mut col = widget::Column::new()
            .spacing(10)
            .align_x(iced::Alignment::Center)
            .push(widget::text::body(what))
            .push(
                widget::container(
                    widget::progress_bar::indeterminate_linear().width(iced::Length::Fill),
                )
                .max_width(420),
            );
        if !detail.is_empty() {
            col = col.push(widget::text::caption(detail));
        }
        widget::container(col.push(widget::text::caption(
            t!(
                "Vous pouvez continuer à naviguer pendant l'opération.",
                "You can keep browsing during the operation."
            ),
        )))
        .center_x(iced::Length::Fill)
        .padding(40)
        .into()
    }

    /// Etat vide, avec une piste d'action plutot qu'un simple constat.
    pub fn empty<'a>(title: &'a str, hint: &'a str) -> Element<'a, Message> {
        widget::container(
            widget::Column::new()
                .spacing(6)
                .align_x(iced::Alignment::Center)
                .push(widget::text::title4(title))
                .push(widget::text::caption(hint)),
        )
        .center_x(iced::Length::Fill)
        .padding(40)
        .into()
    }

    pub fn source_label(source: &str) -> &'static str {
        match source {
            SOURCE_DEB => "DEB",
            SOURCE_FLATHUB => "Flathub",
            _ => t!("Autre", "Other"),
        }
    }
}

/// Aucune entree de la barre laterale active: l'assistant n'y est plus.
/// `Model::deactivate()` de libcosmic ne fait rien (il vise l'identifiant nul
/// au lieu de l'entree active).
fn deselect(nav: &mut nav_bar::Model) {
    let active = nav.active();
    cosmic::widget::segmented_button::Selectable::deactivate(nav, active);
}

/// Icone du theme, avec des noms de repli si le theme ne porte pas le premier.
///
/// Sans repli explicite, libcosmic retire les suffixes un a un
/// (« software-update-available-symbolic » → « software-update » →
/// « software »), ce qui ne tombe sur rien dans Breeze.
pub fn icon(name: &'static str, fallbacks: &[&'static str]) -> cosmic::widget::icon::Named {
    let named = cosmic::widget::icon::from_name(name);
    if fallbacks.is_empty() {
        return named;
    }
    named.fallback(Some(cosmic::widget::icon::IconFallback::Names(
        fallbacks.iter().map(|&f| f.into()).collect(),
    )))
}

pub fn run(ouverture: Ouverture) -> Result<(), Box<dyn std::error::Error>> {
    // Session AuxiNux Shell: apparence du shell et barre de titre de labwc
    // (voir crate::apparence). La police est posee AVANT Settings::default(),
    // qui la lit.
    let apparence = crate::apparence::lire();
    if let Some(a) = &apparence {
        apparence::appliquer_police(a);
        apparence::retenir_carte(a);
    }
    let mut settings = Settings::default();
    if let Some(a) = &apparence {
        settings = settings
            .theme(apparence::theme(a))
            .client_decorations(false)
            .transparent(false);
    }
    // Voir system::icon_theme(): sans cela, le theme « Cosmic », absent sous
    // Plasma, et une fenetre sans aucune icone -- boutons reduire, agrandir et
    // fermer compris.
    if let Some(theme) = crate::system::icon_theme() {
        settings = settings.default_icon_theme(theme);
    }
    cosmic::app::run::<App>(settings, ouverture)?;
    Ok(())
}
