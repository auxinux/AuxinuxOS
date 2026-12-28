//! Page RESTAURATION: points de restauration BTRFS.
//!
//! Deux garde-fous d'interface, parce que l'action remplace la racine du
//! systeme: la restauration demande une confirmation explicite, et l'ecran
//! rappelle systematiquement que /home n'est jamais touche -- c'est la
//! premiere crainte exprimee devant ce genre de bouton.

use cosmic::{iced, widget, Element};

use crate::recovery::{Origine, Point};
use crate::ui::{widgets, App, Loading, Message};

/// Points montres d'emblee. Au-dela, « Afficher les autres »: une longue
/// liste de retours en arriere possibles inquiete plus qu'elle ne rassure.
const VISIBLES: usize = 5;

pub fn view(app: &App) -> Element<'_, Message> {
    let header = widgets::header(
        t!("Restauration", "Restore"),
        t!("Revenir à un état antérieur du système", "Go back to an earlier state of the system"),
        vec![widget::button::standard(t!("Actualiser", "Refresh"))
            .on_press(Message::RefreshRecovery)
            .into()],
    );

    let body: Element<Message> = match &app.recovery {
        Loading::Idle | Loading::Busy => widgets::busy(t!(
            "Lecture des points de restauration…",
            "Reading restore points…"
        )),
        Loading::Ready(state) if !state.available => widget::container(
            widget::Column::new()
                .spacing(8)
                .align_x(iced::Alignment::Center)
                .push(widget::text::title4(t!("Restauration indisponible", "Restore unavailable")))
                .push(widget::text::body(state.reason.clone()))
                .push(widget::text::caption(
                    t!(
                        "La restauration exige une installation sur BTRFS. Elle ne peut pas être \
                         activée après coup sur un système installé en ext4.",
                        "Restoring requires an installation on BTRFS. It cannot be enabled \
                         afterwards on a system installed on ext4."
                    ),
                )),
        )
        .center_x(iced::Length::Fill)
        .padding(40)
        .into(),
        Loading::Ready(state) if state.snapshots.is_empty() => widgets::empty(
            t!("Aucun point de restauration", "No restore point"),
            t!(
                "Créez-en un maintenant: c'est la sauvegarde à laquelle vous reviendrez si une \
                 mise à jour tourne mal.",
                "Create one now: it is the backup you will go back to if an update goes wrong."
            ),
        ),
        Loading::Ready(state) => {
            let points = crate::recovery::points(&state.snapshots);
            let mut col = widget::Column::new().spacing(8).push(widget::text::caption(
                t!(
                    "En cas de problème, choisissez le point le plus récent d'AVANT le problème. \
                     Vos fichiers personnels ne sont jamais touchés.",
                    "If something goes wrong, choose the most recent point from BEFORE the \
                     problem. Your personal files are never touched."
                ),
            ));
            // L'espace qui reste, et comment en regagner: supprimer les points
            // dont on n'a plus besoin (snapper fait aussi le menage seul).
            if let Some(espace) = state.espace {
                col = col.push(widget::text::caption(tf!(
                    "Disque du système: {}. Supprimer un point dont vous n'avez plus besoin \
                     libère sa place; les plus anciens sont aussi retirés automatiquement.",
                    "System disk: {}. Deleting a point you no longer need frees its space; the \
                     oldest ones are also removed automatically.",
                    crate::recovery::espace_lisible(espace)
                )));
            }
            let caches = points.len().saturating_sub(VISIBLES);
            for (i, point) in points.into_iter().enumerate() {
                // L'etat d'origine reste toujours visible: c'est le retour
                // ultime, celui qu'on cherche quand tout le reste a echoue.
                if app.recovery_show_all || i < VISIBLES || point.origine == Origine::Installation {
                    col = col.push(point_card(app, point));
                }
            }
            if caches > 0 {
                col = col.push(
                    widget::button::text(if app.recovery_show_all {
                        t!(
                            "Afficher seulement les plus récents",
                            "Show only the most recent"
                        ).to_string()
                    } else {
                        tf!("Afficher les {caches} autres points", "Show the {caches} other points")
                    })
                    .on_press(Message::ToggleAllSnapshots),
                );
            }
            widget::scrollable(col).height(iced::Length::Fill).into()
        }
    };

    let available = app
        .recovery
        .ready()
        .map(|s| s.available)
        .unwrap_or(false);

    let mut column = widget::Column::new().spacing(16).push(header);

    let demarre_sur = app.recovery.ready().and_then(|s| s.demarre_sur);
    if let Some(n) = demarre_sur {
        column = column.push(temporary_card(app, n));
    } else if available {
        column = column.push(create_card(app));
    }

    column.push(body).into()
}

/// Demarrage sur un instantane depuis GRUB: dire ou l'on est, que c'est
/// temporaire, et comment le rendre definitif.
fn temporary_card(app: &App, number: u32) -> Element<'_, Message> {
    let titre = app
        .recovery
        .ready()
        .and_then(|s| {
            crate::recovery::points(&s.snapshots)
                .into_iter()
                .find(|p| p.number == number)
                .map(|p| tf!("« {} » du {}", "“{}” from {}", p.titre, p.date))
        })
        .unwrap_or_else(|| tf!("n° {number}", "no. {number}"));

    let action: Element<Message> = if app.pending_rollback == Some(number) {
        widget::Row::new()
            .spacing(8)
            .push(
                widget::button::destructive(t!(
                    "Confirmer: garder cet état",
                    "Confirm: keep this state"
                ))
                    .on_press(Message::Rollback(number)),
            )
            .push(widget::button::standard(t!(
                "Annuler",
                "Cancel"
            )).on_press(Message::ConfirmRollback(None)))
            .into()
    } else {
        widget::button::suggested(t!("Garder cet état définitivement", "Keep this state for good"))
            .on_press(Message::ConfirmRollback(Some(number)))
            .into()
    };

    widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading(t!(
                "Vous utilisez un point de restauration, temporairement",
                "You are using a restore point, temporarily"
            )))
            .push(widget::text::body(tf!(
                "Le système a démarré sur le point {titre}, choisi dans le menu de démarrage. \
                 Rien n'est encore restauré: ce que vous faites maintenant sera perdu au \
                 prochain redémarrage.",
                "The system started on point {titre}, chosen in the boot menu. Nothing has been \
                 restored yet: what you do now will be lost at the next restart."
            )))
            .push(widget::text::caption(
                t!(
                    "Si tout fonctionne, gardez cet état: il remplacera le système au prochain \
                     redémarrage (l'ancien est conservé, et vos fichiers personnels ne sont pas \
                     touchés). Sinon, redémarrez normalement.",
                    "If everything works, keep this state: it will replace the system at the \
                     next restart (the old one is kept, and your personal files are not \
                     touched). Otherwise, restart normally."
                ),
            ))
            .push(action),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill)
    .into()
}

fn create_card(app: &App) -> Element<'_, Message> {
    widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading(t!("Créer un point de restauration", "Create a restore point")))
            .push(widget::text::caption(
                t!(
                    "Utile avant une manipulation risquée. Un point est déjà créé \
                     automatiquement avant chaque installation ou mise à jour de paquets.",
                    "Useful before a risky change. A point is already created automatically \
                     before each installation or package update."
                ),
            ))
            .push(
                widget::Row::new()
                    .spacing(8)
                    .align_y(iced::Alignment::Center)
                    .push(
                        widget::text_input(
                            t!(
                                "Description (ex. « avant essai pilote graphique »)",
                                "Description (e.g. “before trying a graphics driver”)"
                            ),
                            &app.snapshot_description,
                        )
                        .on_input(Message::SnapshotDescription)
                        .on_submit(|_| Message::CreateSnapshot)
                        .width(iced::Length::Fill),
                    )
                    .push(
                        widget::button::suggested(t!("Créer", "Create"))
                            .on_press(Message::CreateSnapshot),
                    ),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill)
    .into()
}

fn point_card(app: &App, point: Point) -> Element<'_, Message> {
    let origine = match point.origine {
        Origine::Installation => t!(
            "Le système tel qu'il était juste après l'installation",
            "The system as it was right after installation"
        ),
        Origine::AvantModification => t!(
            "Posé automatiquement avant une modification des logiciels",
            "Created automatically before a software change"
        ),
        Origine::Quotidien => t!(
            "Sauvegarde automatique, une par jour",
            "Automatic backup, one per day"
        ),
        Origine::Manuel => t!("Créé par vous", "Created by you"),
    };

    let info = widget::Column::new()
        .spacing(2)
        .width(iced::Length::Fill)
        .push(widget::text::heading(point.titre))
        .push(widget::text::caption(point.date))
        .push(widget::text::caption(origine));

    // Confirmation en deux temps sur la fiche concernee: pas de boite de
    // dialogue modale qui masquerait la date a laquelle on revient.
    // L'etat d'origine ne se supprime pas (auxi le refuse aussi): c'est le
    // retour ultime.
    let supprimable = point.origine != Origine::Installation;
    let action: Element<Message> = if app.pending_delete == Some(point.number) {
        widget::Column::new()
            .spacing(6)
            .push(widget::text::caption(
                t!(
                    "Supprimer ce point? Vous ne pourrez plus revenir à cet état. Votre système \
                     actuel et vos fichiers ne sont pas modifiés.",
                    "Delete this point? You will no longer be able to go back to this state. \
                     Your current system and your files are not changed."
                ),
            ))
            .push(
                widget::Row::new()
                    .spacing(8)
                    .push(
                        widget::button::destructive(t!("Supprimer ce point", "Delete this point"))
                            .on_press(Message::DeleteSnapshot(point.number)),
                    )
                    .push(
                        widget::button::standard(t!("Annuler", "Cancel"))
                            .on_press(Message::ConfirmDeleteSnapshot(None)),
                    ),
            )
            .into()
    } else if app.pending_rollback == Some(point.number) {
        widget::Column::new()
            .spacing(6)
            .push(widget::text::caption(
                t!(
                    "Confirmer? Vos fichiers personnels et vos applications Flatpak ne seront \
                     pas modifiés. Le système actuel est conservé.",
                    "Confirm? Your personal files and Flatpak applications will not be changed. \
                     The current system is kept."
                ),
            ))
            .push(
                widget::Row::new()
                    .spacing(8)
                    .push(
                        widget::button::destructive(t!(
                            "Restaurer et redémarrer plus tard",
                            "Restore and restart later"
                        ))
                            .on_press(Message::Rollback(point.number)),
                    )
                    .push(
                        widget::button::standard(t!("Annuler", "Cancel"))
                            .on_press(Message::ConfirmRollback(None)),
                    ),
            )
            .into()
    } else {
        let mut row = widget::Row::new().spacing(8).push(
            widget::button::standard(t!("Restaurer", "Restore"))
                .on_press(Message::ConfirmRollback(Some(point.number))),
        );
        if supprimable {
            row = row.push(
                widget::button::text(t!("Supprimer", "Delete"))
                    .on_press(Message::ConfirmDeleteSnapshot(Some(point.number))),
            );
        }
        row.into()
    };

    // En attente de confirmation, la question passe SOUS la fiche: a cote, elle
    // ecrasait le titre et la date en une colonne de quelques lettres.
    let content: Element<Message> = if app.pending_rollback == Some(point.number)
        || app.pending_delete == Some(point.number)
    {
        widget::Column::new().spacing(10).push(info).push(action).into()
    } else {
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(info)
            .push(action)
            .into()
    };

    widget::container(content)
    .class(super::apparence::carte())
    .padding(12)
    .width(iced::Length::Fill)
    .into()
}
