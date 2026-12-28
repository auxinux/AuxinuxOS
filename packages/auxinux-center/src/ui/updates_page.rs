//! Page MISES A JOUR: nouvelle version d'AuxiNux OS, applications Flatpak une
//! par une, et paquets du systeme en un seul bloc.
//!
//! Le message central de cette page est le filet de securite: chaque mise a
//! jour DEB est precedee d'un instantane cree par `auxi`. Le dire ici evite
//! que l'utilisateur repousse indefiniment ses mises a jour par crainte de
//! casser sa machine.

use cosmic::{iced, widget, Element};

use crate::model::{AppEntry, SOURCE_DEB, SOURCE_FLATHUB};
use crate::ui::store::Kind;
use crate::ui::{widgets, App, Loading, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    // Une seule transaction a la fois: pendant une mise a jour, les boutons qui
    // en lanceraient une autre sont inactifs (verrou de dpkg).
    let idle = !app.op_running();

    let header = widgets::header(
        t!("Mises à jour", "Updates"),
        app.os_version.clone(),
        vec![widget::button::standard(t!("Rechercher les mises à jour", "Check for updates"))
            .on_press_maybe(idle.then_some(Message::RefreshIndexes))
            .into()],
    );
    let mut page = widget::Column::new().spacing(16).push(header);

    let list = match &app.updates {
        Loading::Idle | Loading::Busy => {
            return page
                .push(widgets::loading(
                    t!("Recherche des mises à jour…", "Looking for updates…"),
                    widgets::stage_or_start(&app.updates_stage),
                ))
                .into();
        }
        Loading::Ready(list) => list,
    };

    let mut col = widget::Column::new().spacing(12).padding([0, 12, 12, 0]);
    if let Some(update) = &app.os_update {
        col = col.push(os_update_card(app, update, idle));
    }
    if list.is_empty() {
        col = col.push(match &app.updates_warning {
            Some(warning) => widgets::empty(
                t!("Recherche des mises à jour incomplète", "The search for updates is incomplete"),
                warning,
            ),
            None => widgets::empty(
                t!("Votre système est à jour", "Your system is up to date"),
                t!("Rien à installer pour le moment.", "Nothing to install for now."),
            ),
        });
        return page.push(widget::scrollable(col).height(iced::Length::Fill)).into();
    }
    if let Some(warning) = &app.updates_warning {
        col = col.push(widget::text::caption(warning.clone()));
    }

    let apps: Vec<&AppEntry> = list.iter().filter(|e| e.default_source == SOURCE_FLATHUB).collect();
    let debs: Vec<&AppEntry> = list.iter().filter(|e| e.default_source == SOURCE_DEB).collect();
    page = page.push(banner(apps.len(), debs.len(), idle));

    if !debs.is_empty() {
        col = col.push(system_card(app, &debs, idle));
    }
    if !apps.is_empty() {
        let mut row = widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(widget::text::heading(t!("Applications", "Applications")).width(iced::Length::Fill));
        if apps.len() > 1 {
            row = row.push(
                widget::button::standard(t!("Mettre à jour les applications", "Update applications"))
                    .on_press_maybe(idle.then_some(Message::UpdateApps)),
            );
        }
        col = col.push(row);
        for entry in apps {
            col = col.push(app_card(app, entry));
        }
    }
    page.push(widget::scrollable(col).height(iced::Length::Fill)).into()
}

fn banner(apps: usize, debs: usize, idle: bool) -> Element<'static, Message> {
    let count = apps + debs;
    card(
        widget::Row::new()
            .spacing(16)
            .align_y(iced::Alignment::Center)
            .push(
                widget::Column::new()
                    .spacing(4)
                    .width(iced::Length::Fill)
                    .push(widget::text::heading(tf!(
                        "Mises à jour disponibles: {count}",
                        "Updates available: {count}"
                    )))
                    .push(widget::text::caption(t!(
                        "Un point de restauration est créé avant la mise à jour du système. En cas de \
                         problème, l'onglet Restauration ramène à l'état précédent.",
                        "A restore point is created before the system is updated. If something goes \
                         wrong, the Restore tab brings back the previous state."
                    ))),
            )
            .push(
                widget::button::suggested(t!("Tout mettre à jour", "Update everything"))
                    .on_press_maybe(idle.then_some(Message::UpgradeAll)),
            ),
    )
}

/// Paquets du systeme: un seul bloc, dont le detail s'ouvre. Cent lignes de
/// bibliotheques noyaient les applications que l'on reconnait.
fn system_card<'a>(app: &'a App, debs: &[&'a AppEntry], idle: bool) -> Element<'a, Message> {
    let count = debs.len();
    let mut col = widget::Column::new().spacing(8).push(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(crate::ui::icon("computer-symbolic", &["system"]).size(32))
            .push(
                widget::Column::new()
                    .spacing(2)
                    .width(iced::Length::Fill)
                    .push(widget::text::heading(t!("Système (paquets DEB)", "System (DEB packages)")))
                    .push(widget::text::caption(tf!("{count} paquet(s)", "{count} package(s)"))),
            )
            .push(
                widget::button::text(if app.updates_open {
                    t!("Masquer le détail", "Hide details")
                } else {
                    t!("Voir le détail", "Show details")
                })
                .on_press(Message::ToggleSystemUpdates),
            ),
    );
    if app.updates_open {
        for e in debs {
            // `summary`: version installee (voir apps::scan_updates_with).
            let versions = if e.summary.is_empty() {
                e.version.clone()
            } else {
                format!("{} → {}", e.summary, e.version)
            };
            let target = e.target(SOURCE_DEB);
            let action: Element<Message> = match app.job_state(&target) {
                Some(state) => widget::text::caption(state).into(),
                None => widget::button::text(t!("Mettre à jour", "Update"))
                    .on_press_maybe(idle.then_some(Message::Do(Kind::Update, target)))
                    .into(),
            };
            col = col.push(
                widget::Row::new()
                    .spacing(12)
                    .align_y(iced::Alignment::Center)
                    .push(widget::text::body(e.name.clone()).width(iced::Length::FillPortion(2)))
                    .push(widget::text::caption(versions).width(iced::Length::FillPortion(3)))
                    .push(action),
            );
        }
    }
    card(col)
}

fn app_card<'a>(app: &'a App, entry: &'a AppEntry) -> Element<'a, Message> {
    let target = entry.target(SOURCE_FLATHUB);
    let mut facts = Vec::new();
    if !entry.version.is_empty() {
        let version = &entry.version;
        facts.push(tf!("Nouvelle version: {version}", "New version: {version}"));
    }
    if !entry.size.is_empty() {
        let size = &entry.size;
        facts.push(tf!("{size} à télécharger au plus", "at most {size} to download"));
    }
    let info = widget::Column::new()
        .spacing(2)
        .width(iced::Length::Fill)
        .push(widget::text::heading(entry.name.clone()))
        .push(widget::text::caption(facts.join(" · ")));
    let action = match app.job_state(&target) {
        Some(state) => widget::button::standard(state),
        None => widget::button::standard(t!(
            "Mettre à jour",
            "Update"
        )).on_press(Message::Do(Kind::Update, target)),
    };
    let open = app.notes_open.contains(&entry.id);
    let mut row = widget::Row::new()
        .spacing(12)
        .align_y(iced::Alignment::Center)
        .push(super::apps_page::app_icon(&entry.icon, 40))
        .push(info);
    if !entry.notes.is_empty() {
        row = row.push(
            widget::button::text(if open { t!(
                "Masquer",
                "Hide"
            ) } else { t!("Nouveautés", "What's new") })
                .on_press(Message::ToggleNotes(entry.id.clone())),
        );
    }
    let mut col = widget::Column::new().spacing(8).push(row.push(action));
    if open {
        col = col.push(widget::text::body(entry.notes.clone()));
    }
    card(col)
}

/// Nouvelle version d'AuxiNux OS (une edition par ISO publiee): ce qu'elle
/// apporte, et la mise a jour en un clic: `auxi os upgrade` pose un instantane
/// nomme, puis installe ou met a jour le paquet auxinuxos-release, qui tire le
/// reste.
fn os_update_card<'a>(
    app: &'a App,
    update: &'a crate::updates::OsUpdate,
    idle: bool,
) -> Element<'a, Message> {
    let current = &app.os_version;
    let mut col = widget::Column::new()
        .spacing(6)
        .push(widget::text::heading(t!(
            "Nouvelle version d'AuxiNux OS disponible",
            "A new version of AuxiNux OS is available"
        )))
        .push(widget::text::body(update.available.clone()))
        .push(widget::text::caption(tf!(
            "Version installée : {current}",
            "Installed version: {current}"
        )));
    for note in &update.notes {
        col = col.push(widget::text::caption(format!("• {note}")));
    }
    col = col.push(
        widget::button::suggested(t!("Mettre à jour vers cette version", "Update to this version"))
            .on_press_maybe(idle.then_some(Message::UpgradeOs)),
    );
    card(col)
}

fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    widget::container(content)
        .class(super::apparence::carte())
        .padding(14)
        .width(iced::Length::Fill)
        .into()
}
