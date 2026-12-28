//! Page SANTE: diagnostic lisible, avec un conseil par probleme.
//!
//! Un centre de controle ne doit pas se contenter d'afficher des pourcentages.
//! Chaque constat en anomalie porte donc la phrase « voici quoi faire », en
//! francais courant.

use cosmic::{iced, widget, Element};

use crate::model::{HealthCheck, IntegrityReport, Severity};
use crate::ui::{widgets, App, Loading, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let header = widgets::header(
        t!("Santé du système", "System health"),
        t!(
            "Diagnostic de l'espace disque, de la mémoire, des services et des sauvegardes",
            "Diagnosis of disk space, memory, services and backups"
        ),
        vec![
            widget::button::standard(t!("Vérifier l'intégrité", "Check integrity"))
                .on_press_maybe(
                    (!matches!(app.integrity, Loading::Busy)).then_some(Message::CheckIntegrity),
                )
                .into(),
            widget::button::standard(t!("Réanalyser", "Analyse again"))
                .on_press(Message::RefreshHealth)
                .into(),
        ],
    );

    let body: Element<Message> = match &app.health {
        Loading::Idle | Loading::Busy => widgets::busy(t!(
            "Analyse du système…",
            "Analysing the system…"
        )),
        Loading::Ready(report) => {
            let mut col = widget::Column::new()
                .spacing(8)
                .push(summary(report))
                .push(integrity_section(app));
            for c in &report.checks {
                col = col.push(check_card(c));
            }
            // Deja dans Parametres > Systeme > A propos du Shell.
            if let Some(system) = app.system.ready().filter(|_| !app.in_shell) {
                col = col.push(hardware_card(system));
            }
            widget::scrollable(col).height(iced::Length::Fill).into()
        }
    };

    widget::Column::new().spacing(16).push(header).push(body).into()
}

/// Integrite d'AuxiNux OS (`auxi check`): le Shell, les commandes et
/// applications AuxiNux, leurs dependances et leurs fichiers. A la demande:
/// le diagnostic courant ne voit pas un Shell RETENU par la mise a jour.
fn integrity_section(app: &App) -> Element<'_, Message> {
    let report = match &app.integrity {
        Loading::Idle => {
            return widget::container(
                widget::Row::new()
                    .spacing(12)
                    .align_y(iced::Alignment::Center)
                    .push(widget::icon::from_name("system-search-symbolic").size(20))
                    .push(
                        widget::Column::new()
                            .spacing(2)
                            .width(iced::Length::Fill)
                            .push(widget::text::heading(t!(
                                "Intégrité d'AuxiNux OS",
                                "AuxiNux OS integrity"
                            )))
                            .push(widget::text::caption(
                                t!(
                                    "Vérifie AuxiNux Shell, les commandes et applications \
                                     AuxiNux, leurs dépendances et leurs fichiers. Utile si \
                                     quelque chose fonctionne mal après une mise à jour, même \
                                     quand tout semble aller.",
                                    "Checks AuxiNux Shell, the AuxiNux commands and \
                                     applications, their dependencies and their files. Useful if \
                                     something works badly after an update, even when everything \
                                     looks fine."
                                ),
                            )),
                    )
                    .push(
                        widget::button::standard(t!(
                            "Vérifier",
                            "Check"
                        )).on_press(Message::CheckIntegrity),
                    ),
            )
            .class(super::apparence::carte())
            .padding(12)
            .width(iced::Length::Fill)
            .into();
        }
        Loading::Busy => return widgets::busy(t!(
            "Actualisation des listes et vérification de l'intégrité d'AuxiNux OS…",
            "Refreshing the lists and checking the integrity of AuxiNux OS…"
        )),
        Loading::Ready(report) => report,
    };

    let mut col = widget::Column::new()
        .spacing(8)
        .push(integrity_summary(app, report));
    for c in &report.report.checks {
        col = col.push(check_card(c));
    }
    col.into()
}

fn integrity_summary<'a>(app: &App, integrity: &'a IntegrityReport) -> Element<'a, Message> {
    let report = &integrity.report;
    let overall = report.overall();
    let (title, detail) = if integrity.repairable {
        (
            t!(
                "Intégrité d'AuxiNux OS: réparation possible",
                "AuxiNux OS integrity: a repair is possible"
            ),
            t!(
                "Un instantané est créé avant: la restauration peut annuler la réparation. Si la \
                 fenêtre de mot de passe ne s'affiche pas, ouvrez un terminal et tapez « sudo \
                 auxi repair ».",
                "A snapshot is created first: a restore can undo the repair. If the password \
                 window does not appear, open a terminal and type “sudo auxi repair”."
            ),
        )
    } else if overall == Severity::Ok {
        (t!(
            "Intégrité d'AuxiNux OS: tout est en place",
            "AuxiNux OS integrity: everything is in place"
        ), "")
    } else {
        (
            t!(
                "Intégrité d'AuxiNux OS: rien à réparer automatiquement",
                "AuxiNux OS integrity: nothing to repair automatically"
            ),
            t!(
                "Suivez le conseil de chaque point ci-dessous.",
                "Follow the advice given for each item below."
            ),
        )
    };

    let mut text = widget::Column::new()
        .spacing(2)
        .width(iced::Length::Fill)
        .push(widget::text::heading(title));
    if !detail.is_empty() {
        text = text.push(widget::text::caption(detail));
    }
    let mut row = widget::Row::new()
        .spacing(12)
        .align_y(iced::Alignment::Center)
        .push(widget::icon::from_name(severity_icon(overall)).size(24))
        .push(text);
    if integrity.repairable {
        row = row.push(
            widget::button::suggested(t!("Réparer", "Repair"))
                .on_press_maybe((!app.op_running()).then_some(Message::RepairSystem)),
        );
    }

    widget::container(row)
        .class(super::apparence::carte())
        .padding(12)
        .width(iced::Length::Fill)
        .into()
}

fn summary(report: &crate::model::HealthReport) -> Element<'_, Message> {
    let critical = report.count(Severity::Critical);
    let warning = report.count(Severity::Warning);

    let (title, detail) = match report.overall() {
        Severity::Ok => (
            t!("Tout va bien", "All is well").to_string(),
            t!("Aucun point d'attention détecté.", "No issue found.").to_string(),
        ),
        Severity::Warning => (
            tf!("{warning} point(s) d'attention", "{warning} item(s) to look at"),
            t!(
                "Rien d'urgent, mais ces points méritent un coup d'œil.",
                "Nothing urgent, but these items deserve a look."
            ).to_string(),
        ),
        Severity::Critical => (
            tf!("{critical} problème(s) à traiter", "{critical} problem(s) to deal with"),
            t!(
                "Ces points peuvent empêcher le système de fonctionner correctement.",
                "These items may prevent the system from working properly."
            )
                .to_string(),
        ),
    };

    widget::container(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(widget::icon::from_name(severity_icon(report.overall())).size(32))
            .push(
                widget::Column::new()
                    .spacing(2)
                    .push(widget::text::title4(title))
                    .push(widget::text::caption(detail)),
            ),
    )
    .class(super::apparence::carte())
    .padding(16)
    .width(iced::Length::Fill)
    .into()
}

fn check_card(c: &HealthCheck) -> Element<'_, Message> {
    let mut col = widget::Column::new()
        .spacing(4)
        .width(iced::Length::Fill)
        .push(widget::text::heading(c.title.clone()))
        .push(widget::text::body(c.detail.clone()));

    if !c.advice.is_empty() {
        col = col.push(widget::text::caption(c.advice.clone()));
    }

    widget::container(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Start)
            .push(widget::icon::from_name(severity_icon(c.severity)).size(20))
            .push(col),
    )
    .class(super::apparence::carte())
    .padding(12)
    .width(iced::Length::Fill)
    .into()
}

fn hardware_card(system: &crate::model::SystemReport) -> Element<'_, Message> {
    let mut col = widget::Column::new()
        .spacing(4)
        .push(widget::text::heading(t!("Matériel et session", "Hardware and session")))
        .push(widget::text::body(tf!(
            "{} — noyau {}", "{} — kernel {}",
            system.os, system.kernel
        )))
        .push(widget::text::body(tf!(
            "{} ({} cœurs)", "{} ({} cores)",
            system.cpu, system.cpu_cores
        )));

    if let Some(gpu) = &system.gpu {
        col = col.push(widget::text::body(tf!("Graphique: {gpu}", "Graphics: {gpu}")));
    }
    if let (Some(desktop), Some(session)) = (&system.desktop, &system.session_type) {
        col = col.push(widget::text::caption(tf!(
            "Bureau: {desktop} · session {session}", "Desktop: {desktop} · session {session}"
        )));
    }
    if let Some(uptime) = system.uptime_min {
        col = col.push(widget::text::caption(tf!(
            "Allumé depuis {} h {:02} min", "Up for {} h {:02} min",
            uptime / 60,
            uptime % 60
        )));
    }

    widget::container(col)
        .class(super::apparence::carte())
        .padding(12)
        .width(iced::Length::Fill)
        .into()
}

/// Icones du theme plutot que des couleurs seules: un code uniquement
/// chromatique est illisible pour une partie des utilisateurs daltoniens.
fn severity_icon(severity: Severity) -> &'static str {
    match severity {
        Severity::Ok => "emblem-ok-symbolic",
        Severity::Warning => "dialog-warning-symbolic",
        Severity::Critical => "dialog-error-symbolic",
    }
}
