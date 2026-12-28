//! Vue NOYAU de la page Applications: noyau actif, noyaux installes, mises a
//! jour, noyaux en essai.
//!
//! Chaque bouton correspond a une commande `auxi kernel` (voir kernel.rs). Les
//! boutons qu'auxi refuserait (desinstaller le noyau en cours ou le dernier
//! noyau stable) ne sont pas proposes: echouer APRES l'authentification
//! n'apprend rien a l'utilisateur.

use cosmic::{iced, widget, Element};

use crate::kernel::{Kernel, KernelState};
use crate::ui::{widgets, App, Loading, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    match &app.kernel {
        Loading::Idle | Loading::Busy => widgets::loading(t!(
            "Lecture des noyaux…",
            "Reading kernels…"
        ), ""),
        Loading::Ready(Err(reason)) => widgets::empty(t!(
            "Lecture des noyaux impossible",
            "The kernels could not be read"
        ), reason),
        Loading::Ready(Ok(state)) => {
            let mut col = widget::Column::new().spacing(12).push(active_card(app, state));
            for dev in [false, true] {
                if let Some(newer) = state.update_for(dev) {
                    col = col.push(update_card(app, newer));
                }
            }

            col = col.push(widget::text::heading(t!("Noyaux installés", "Installed kernels")));
            for kernel in state.installed() {
                col = col.push(installed_card(app, state, kernel));
            }

            let stables = state.available(false);
            if !stables.is_empty() {
                col = col.push(widget::text::heading(t!(
                    "Autres noyaux stables disponibles",
                    "Other stable kernels available"
                )));
                for kernel in stables {
                    col = col.push(available_card(app, kernel));
                }
            }

            col = col.push(dev_card(app, state));
            widget::scrollable(col).height(iced::Length::Fill).into()
        }
    }
}

fn channel(kernel: &Kernel) -> &'static str {
    if kernel.dev {
        t!("En essai", "Test")
    } else {
        "Stable"
    }
}

/// Bouton inactif pendant une operation: deux transactions se disputeraient le
/// verrou de dpkg.
fn action(app: &App, message: Message) -> Option<Message> {
    if app.op_running() {
        None
    } else {
        Some(message)
    }
}

fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    widget::container(content)
        .class(super::apparence::carte())
        .padding(12)
        .width(iced::Length::Fill)
        .into()
}

fn active_card<'a>(app: &'a App, state: &'a KernelState) -> Element<'a, Message> {
    let mut col = widget::Column::new()
        .spacing(4)
        .push(widget::text::heading(tf!("Noyau actif: {}", "Running kernel: {}", state.running)));

    if !state.default.is_empty() && state.default != state.running {
        col = col.push(widget::text::body(tf!(
            "Au prochain démarrage: {}. Redémarrez l'ordinateur pour l'utiliser.",
            "At the next start: {}. Restart the computer to use it.",
            state.default
        )));
    }
    col = col.push(widget::text::caption(if state.pinned {
        t!(
            "Le noyau de démarrage a été choisi à la main: les nouveaux noyaux s'installent, \
             mais ne sont pas utilisés tant que vous ne revenez pas au plus récent.",
            "The boot kernel was chosen by hand: new kernels are installed, but not used until \
             you go back to the latest one."
        )
    } else {
        t!(
            "L'ordinateur démarre toujours sur le noyau le plus récent. Les autres restent \
             proposés dans le menu de démarrage, « Options avancées ».",
            "The computer always starts on the latest kernel. The others remain available in the \
             boot menu, “Advanced options”."
        )
    }));
    if state.pinned {
        col = col.push(
            widget::button::standard(t!("Revenir au plus récent", "Go back to the latest"))
                .on_press_maybe(action(app, Message::KernelActivate("latest".into()))),
        );
    }
    card(col)
}

fn update_card<'a>(app: &'a App, newer: &'a Kernel) -> Element<'a, Message> {
    card(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(
                widget::Column::new()
                    .spacing(2)
                    .width(iced::Length::Fill)
                    .push(widget::text::heading(tf!(
                        "Nouveau noyau disponible: {}", "New kernel available: {}",
                        newer.version
                    )))
                    .push(widget::text::caption(if newer.dev {
                        t!(
                            "Canal en essai. L'ancien noyau reste installé.",
                            "Test channel. The old kernel stays installed."
                        )
                    } else {
                        t!(
                            "Canal stable. L'ancien noyau reste installé: c'est votre recours si \
                             le nouveau pose problème.",
                            "Stable channel. The old kernel stays installed: it is your way out \
                             if the new one causes problems."
                        )
                    })),
            )
            .push(
                widget::button::suggested(t!("Mettre à jour", "Update"))
                    .on_press_maybe(action(app, Message::KernelUpdate)),
            ),
    )
}

fn installed_card<'a>(app: &'a App, state: &'a KernelState, kernel: &'a Kernel) -> Element<'a, Message> {
    let mut details = vec![channel(kernel)];
    if kernel.running {
        details.push(t!("en cours d'utilisation", "in use"));
    }
    if kernel.default {
        details.push(t!("démarrage par défaut", "default at startup"));
    }

    let info = widget::Column::new()
        .spacing(2)
        .width(iced::Length::Fill)
        .push(widget::text::heading(kernel.version.clone()))
        .push(widget::text::caption(details.join(" · ")));

    // Confirmation en deux temps, comme pour une restauration.
    if app.pending_kernel_remove.as_deref() == Some(kernel.version.as_str()) {
        return card(
            widget::Column::new()
                .spacing(8)
                .push(info)
                .push(widget::text::caption(
                    t!(
                        "Désinstaller ce noyau? Il disparaîtra aussi du menu de démarrage. Vos \
                         fichiers ne sont pas touchés.",
                        "Uninstall this kernel? It will also disappear from the boot menu. Your \
                         files are not touched."
                    ),
                ))
                .push(
                    widget::Row::new()
                        .spacing(8)
                        .push(
                            widget::button::destructive(t!("Désinstaller", "Uninstall"))
                                .on_press_maybe(action(app, Message::KernelRemove(kernel.version.clone()))),
                        )
                        .push(
                            widget::button::standard(t!("Annuler", "Cancel"))
                                .on_press(Message::KernelConfirmRemove(None)),
                        ),
                ),
        );
    }

    let mut actions = widget::Row::new().spacing(8).align_y(iced::Alignment::Center);
    if !kernel.default {
        actions = actions.push(
            widget::button::standard(t!("Activer", "Activate"))
                .on_press_maybe(action(app, Message::KernelActivate(kernel.version.clone()))),
        );
    }
    if state.removable(kernel) {
        actions = actions.push(
            widget::button::standard(t!("Désinstaller", "Uninstall"))
                .on_press_maybe(action(app, Message::KernelConfirmRemove(Some(kernel.version.clone())))),
        );
    }

    card(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(info)
            .push(actions),
    )
}

fn available_card<'a>(app: &'a App, kernel: &'a Kernel) -> Element<'a, Message> {
    card(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(
                widget::Column::new()
                    .spacing(2)
                    .width(iced::Length::Fill)
                    .push(widget::text::heading(kernel.version.clone()))
                    .push(widget::text::caption(channel(kernel))),
            )
            .push(
                widget::button::standard(t!("Installer", "Install"))
                    .on_press_maybe(action(app, Message::KernelInstall(kernel.version.clone()))),
            ),
    )
}

fn dev_card<'a>(app: &'a App, state: &'a KernelState) -> Element<'a, Message> {
    let toggler = widget::toggler(state.dev_source);
    let toggler = if app.op_running() {
        toggler
    } else {
        toggler.on_toggle(Message::KernelDevSource)
    };

    let mut col = widget::Column::new()
        .spacing(8)
        .push(widget::text::heading(t!("Noyaux en essai (kernel-dev)", "Test kernels (kernel-dev)")))
        .push(widget::text::caption(
            t!(
                "Des noyaux plus récents, avant leur sortie en version stable. À réserver à ceux \
                 qui veulent les essayer: en cas de problème, choisissez l'ancien noyau dans le \
                 menu de démarrage, « Options avancées ».",
                "Newer kernels, before their stable release. For those who want to try them: if \
                 something goes wrong, choose the old kernel in the boot menu, “Advanced \
                 options”."
            ),
        ))
        .push(
            widget::Row::new()
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .push(
                    widget::text::body(if state.dev_source {
                        t!("Noyaux en essai: activés", "Test kernels: on")
                    } else {
                        t!("Noyaux en essai: désactivés", "Test kernels: off")
                    })
                    .width(iced::Length::Fill),
                )
                .push(toggler),
        );

    if state.dev_source {
        let available = state.available(true);
        if available.is_empty() {
            col = col.push(widget::text::caption(
                t!(
                    "Aucun noyau en essai à installer pour l'instant.",
                    "No test kernel to install for now."
                ),
            ));
        }
        for kernel in available {
            col = col.push(available_card(app, kernel));
        }
    }
    card(col)
}
