//! Page RESTAURATION: points de restauration BTRFS.
//!
//! Deux garde-fous d'interface, parce que l'action remplace la racine du
//! systeme: la restauration demande une confirmation explicite, et l'ecran
//! rappelle systematiquement que /home n'est jamais touche -- c'est la
//! premiere crainte exprimee devant ce genre de bouton.
//!
//! Depuis la 0.7.2, le bas de la page porte aussi la reinitialisation du
//! systeme (voir crate::reset), dont une version, elle, efface /home: elle
//! exige un nouveau compte et une case cochee, jamais un seul clic.

use cosmic::{iced, widget, Element};

use crate::recovery::{Origine, Point};
use crate::reset::Version;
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
            let supprimables = crate::recovery::supprimables(&points, state.demarre_sur);
            if !supprimables.is_empty() {
                col = col.push(selection_bar(app, supprimables.len()));
            }
            let recent = points.iter().find(|p| p.origine != Origine::Installation).map(|p| p.number);
            let original = points.iter().any(|p| p.origine == Origine::Installation);
            // L'etat d'origine, toujours affiche, n'est pas un point cache.
            let caches =
                points.iter().skip(VISIBLES).filter(|p| p.origine != Origine::Installation).count();
            for (i, point) in points.into_iter().enumerate() {
                // L'etat d'origine reste toujours visible: c'est le retour
                // ultime, celui qu'on cherche quand tout le reste a echoue.
                if app.recovery_show_all || i < VISIBLES || point.origine == Origine::Installation {
                    let coche = supprimables
                        .contains(&point.number)
                        .then(|| app.selected_snapshots.contains(&point.number));
                    let dernier = recent == Some(point.number);
                    col = col.push(point_card(app, point, coche, dernier));
                }
            }
            if caches > 0 {
                col = col.push(
                    widget::button::text(if app.recovery_show_all {
                        t!(
                            "Afficher seulement les plus récents",
                            "Show only the most recent"
                        ).to_string()
                    } else if caches == 1 {
                        t!("Afficher l'autre point", "Show the other point").to_string()
                    } else {
                        tf!("Afficher les {caches} autres points", "Show the {caches} other points")
                    })
                    .on_press(Message::ToggleAllSnapshots),
                );
            }
            if state.demarre_sur.is_none() && crate::reset::installed() {
                col = col.push(reset_card(app, original));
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

    // Reinitialisation prete: plus rien d'autre n'a de sens avant le
    // redemarrage, et auxi refuse d'ailleurs toute restauration.
    if crate::reset::pending() {
        return column.push(pending_card()).into();
    }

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

fn pending_card<'a>() -> Element<'a, Message> {
    widget::container(
        widget::Column::new()
            .spacing(10)
            .push(widget::text::heading(t!(
                "Réinitialisation prête",
                "The reset is ready"
            )))
            .push(widget::text::body(t!(
                "Enregistrez votre travail, puis redémarrez: l'ordinateur démarrera sur le système \
                 réinitialisé. L'ancien système est effacé à la première ouverture de session.",
                "Save your work, then restart: the computer will start on the reset system. The old \
                 system is erased when someone first signs in."
            )))
            .push(
                widget::button::suggested(t!("Redémarrer maintenant", "Restart now"))
                    .on_press(Message::Restart),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill)
    .into()
}

/// Barre de selection: tout cocher, et supprimer ce qui est coche.
fn selection_bar(app: &App, total: usize) -> Element<'_, Message> {
    let n = app.selected_snapshots.len();
    if app.pending_delete {
        return widget::container(
            widget::Column::new()
                .spacing(8)
                .push(widget::text::body(tf!(
                    "Supprimer {n} point(s) de restauration? Vous ne pourrez plus revenir à ces états. \
                     Votre système actuel et vos fichiers ne sont pas modifiés.",
                    "Delete {n} restore point(s)? You will no longer be able to go back to those states. \
                     Your current system and your files are not changed."
                )))
                .push(
                    widget::Row::new()
                        .spacing(8)
                        .push(
                            widget::button::destructive(t!("Supprimer", "Delete"))
                                .on_press(Message::DeleteSnapshots),
                        )
                        .push(
                            widget::button::standard(t!("Annuler", "Cancel"))
                                .on_press(Message::ConfirmDeleteSnapshots(false)),
                        ),
                ),
        )
        .class(super::apparence::carte())
        .padding(12)
        .width(iced::Length::Fill)
        .into();
    }
    let label = if n == 0 {
        t!("Tout sélectionner, sauf le plus récent", "Select all but the most recent").to_string()
    } else {
        tf!("{n} sur {total} sélectionné(s)", "{n} of {total} selected")
    };
    widget::Row::new()
        .spacing(10)
        .align_y(iced::Alignment::Center)
        .padding([0, 12])
        .push(widget::checkbox(n == total).on_toggle(Message::SelectAllSnapshots))
        .push(widget::text::body(label).width(iced::Length::Fill))
        .push(
            widget::button::destructive(t!("Supprimer la sélection", "Delete selection"))
                .on_press_maybe((n > 0).then_some(Message::ConfirmDeleteSnapshots(true))),
        )
        .into()
}

/// Reinitialiser AuxiNux OS, en bas de la page.
fn reset_card(app: &App, original: bool) -> Element<'_, Message> {
    let mut col = widget::Column::new()
        .spacing(10)
        .push(widget::text::heading(t!("Réinitialiser AuxiNux OS", "Reset AuxiNux OS")))
        .push(widget::text::caption(t!(
            "Remet le système comme après son installation, à jour, en quelques minutes et sans clé USB. \
             Le changement prend effet au redémarrage.",
            "Puts the system back as it was after installation, up to date, in a few minutes and without \
             a USB key. The change takes effect at the next restart."
        )));
    if !original {
        return carte(col.push(widget::text::body(t!(
            "Indisponible: l'état d'origine n'existe plus sur cet ordinateur.",
            "Unavailable: the original state no longer exists on this computer."
        ))));
    }
    let libre = !app.op_running();
    match app.reset {
        None => {
            for (version, titre, detail) in [
                (
                    Version::Garder,
                    t!("Garder mes données", "Keep my data"),
                    t!(
                        "Garde les comptes, les fichiers personnels, les applications Flatpak, le Wi-Fi et \
                         le nom de l'ordinateur. Retire les applications DEB et les réglages du système.",
                        "Keeps accounts, personal files, Flatpak applications, Wi-Fi and the computer name. \
                         Removes DEB applications and system settings."
                    ),
                ),
                (
                    Version::Effacer,
                    t!("Tout effacer", "Erase everything"),
                    t!(
                        "Efface les comptes, les fichiers personnels, les applications, les réglages et les \
                         points de restauration, comme après une nouvelle installation. Seul le nom de \
                         l'ordinateur est gardé.",
                        "Erases accounts, personal files, applications, settings and restore points, as after \
                         a new installation. Only the computer name is kept."
                    ),
                ),
            ] {
                let info = widget::Column::new()
                    .spacing(2)
                    .width(iced::Length::Fill)
                    .push(widget::text::body(titre))
                    .push(widget::text::caption(detail));
                let button = match version {
                    Version::Garder => widget::button::standard(t!("Réinitialiser…", "Reset…")),
                    Version::Effacer => widget::button::destructive(t!("Tout effacer…", "Erase everything…")),
                };
                col = col.push(
                    widget::Row::new()
                        .spacing(12)
                        .align_y(iced::Alignment::Center)
                        .push(info)
                        .push(button.on_press_maybe(libre.then_some(Message::ResetChoose(Some(version))))),
                );
            }
        }
        Some(Version::Garder) => {
            col = col
                .push(widget::text::body(t!(
                    "Réinitialiser en gardant vos données? Les applications DEB et les réglages du système \
                     seront retirés. Un point « Avant la réinitialisation » permettra de revenir en arrière.",
                    "Reset and keep your data? DEB applications and system settings will be removed. A \
                     “Before the reset” point will let you go back."
                )))
                .push(reset_buttons(
                    t!("Réinitialiser", "Reset"),
                    libre.then_some(Message::ResetStart),
                ));
        }
        Some(Version::Effacer) => {
            let compte = &app.reset_account;
            let probleme = compte.probleme();
            let pret = libre && probleme.is_none() && app.reset_understood;
            col = col
                .push(widget::text::body(t!(
                    "TOUS les comptes et TOUS les fichiers de cet ordinateur seront effacés, sans retour \
                     possible. Copiez d'abord ce que vous voulez garder sur un autre disque.",
                    "ALL accounts and ALL files on this computer will be erased, with no way back. First \
                     copy what you want to keep to another disk."
                )))
                .push(widget::text::caption(t!(
                    "Compte à créer sur le système neuf (administrateur):",
                    "Account to create on the fresh system (administrator):"
                )))
                .push(
                    widget::text_input(t!("Nom complet", "Full name"), &compte.nom_complet)
                        .on_input(Message::ResetFullName),
                )
                .push(
                    widget::text_input(
                        t!("Nom d'utilisateur (ex. marie)", "User name (e.g. marie)"),
                        &compte.utilisateur,
                    )
                    .on_input(Message::ResetUser),
                )
                .push(
                    widget::text_input::secure_input(
                        t!("Mot de passe", "Password"),
                        &compte.mot_de_passe,
                        None,
                        true,
                    )
                    .on_input(Message::ResetPassword),
                )
                .push(
                    widget::text_input::secure_input(
                        t!("Mot de passe, encore une fois", "Password, once more"),
                        &compte.confirmation,
                        None,
                        true,
                    )
                    .on_input(Message::ResetPasswordAgain),
                );
            // Pas de reproche tant que rien n'est tape.
            if let Some(texte) = probleme.filter(|_| !compte.utilisateur.is_empty()) {
                col = col.push(widget::text::caption(texte));
            }
            col = col
                .push(
                    widget::Row::new()
                        .spacing(10)
                        .align_y(iced::Alignment::Center)
                        .push(widget::checkbox(app.reset_understood).on_toggle(Message::ResetUnderstood))
                        .push(widget::text::body(t!(
                            "Je comprends que tous les fichiers de cet ordinateur seront effacés",
                            "I understand that all files on this computer will be erased"
                        ))),
                )
                .push(reset_buttons(
                    t!("Tout effacer et réinitialiser", "Erase everything and reset"),
                    pret.then_some(Message::ResetStart),
                ));
        }
    }
    carte(col)
}

fn reset_buttons<'a>(label: &'a str, action: Option<Message>) -> Element<'a, Message> {
    widget::Row::new()
        .spacing(8)
        .push(widget::button::destructive(label).on_press_maybe(action))
        .push(widget::button::standard(t!("Annuler", "Cancel")).on_press(Message::ResetChoose(None)))
        .into()
}

fn carte<'a>(col: widget::Column<'a, Message, cosmic::Theme>) -> Element<'a, Message> {
    widget::container(col)
        .class(super::apparence::carte())
        .padding(14)
        .width(iced::Length::Fill)
        .into()
}

/// `coche`: etat de la case, ou `None` pour un point qui ne se supprime pas
/// (etat d'origine, point le plus recent).
fn point_card(app: &App, point: Point, coche: Option<bool>, dernier: bool) -> Element<'_, Message> {
    let origine = match point.origine {
        Origine::Installation => t!(
            "Le système tel qu'il était juste après l'installation",
            "The system as it was right after installation"
        ),
        Origine::AvantReinitialisation => t!(
            "Le système tel qu'il était avant sa réinitialisation",
            "The system as it was before it was reset"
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

    let mut info = widget::Column::new()
        .spacing(2)
        .width(iced::Length::Fill)
        .push(widget::text::heading(point.titre))
        .push(widget::text::caption(point.date))
        .push(widget::text::caption(origine));
    if dernier {
        info = info.push(widget::text::caption(t!(
            "Le plus récent: toujours conservé",
            "The most recent: always kept"
        )));
    }

    // Confirmation en deux temps sur la fiche concernee: pas de boite de
    // dialogue modale qui masquerait la date a laquelle on revient.
    let action: Element<Message> = if app.pending_rollback == Some(point.number) {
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
        widget::button::standard(t!("Restaurer", "Restore"))
            .on_press(Message::ConfirmRollback(Some(point.number)))
            .into()
    };

    // En attente de confirmation, la question passe SOUS la fiche: a cote, elle
    // ecrasait le titre et la date en une colonne de quelques lettres.
    let content: Element<Message> = if app.pending_rollback == Some(point.number) {
        widget::Column::new().spacing(10).push(info).push(action).into()
    } else {
        let number = point.number;
        let mut row = widget::Row::new().spacing(12).align_y(iced::Alignment::Center);
        if let Some(on) = coche {
            row = row.push(
                widget::checkbox(on).on_toggle(move |v| Message::SelectSnapshot(number, v)),
            );
        }
        row.push(info).push(action).into()
    };

    widget::container(content)
    .class(super::apparence::carte())
    .padding(12)
    .width(iced::Length::Fill)
    .into()
}
