//! Page FONCTIONNALITES AUXINUX: lecteurs virtuels a la Windows et fonctions
//! de l'activation (dont le mode PRO). Logique: crate::features.

use cosmic::{iced, widget, Element};

use crate::ui::{widgets, App, Loading, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let header = widgets::header(
        t!("Fonctionnalités AuxiNux", "AuxiNux features"),
        t!("Ce qui n'existe que dans AuxiNux OS", "What only exists in AuxiNux OS"),
        vec![widget::button::standard(t!(
            "Actualiser",
            "Refresh"
        )).on_press(Message::RefreshFeatures).into()],
    );

    let Some(state) = app.features.ready() else {
        return widget::Column::new()
            .spacing(16)
            .push(header)
            .push(widget::text::body(if matches!(app.features, Loading::Busy) {
                t!("Lecture des fonctionnalités…", "Reading the features…")
            } else {
                ""
            }))
            .into();
    };

    // --- Lecteurs virtuels ----------------------------------------------------
    let drives = &state.drives;
    let mut drives_col = widget::Column::new()
        .spacing(8)
        .push(widget::text::heading(t!(
            "Lecteurs virtuels à la Windows",
            "Windows-style virtual drives"
        )))
        .push(widget::text::caption(
            t!(
                "C:\\ est la racine du système, C:\\Users\\<compte> votre dossier personnel ; \
                 les disques, clés USB et partages réseau reçoivent une lettre à partir de D:. \
                 AuxiFiles accepte les chemins Windows, et dans le terminal toutes les commandes \
                 les comprennent (ls c:\\, cd C:\\Users\\…, cp D:\\a.txt …). Rien n'est monté, \
                 déplacé ni renommé : c'est une traduction, réversible.",
                "C:\\ is the root of the system, C:\\Users\\<account> your home folder; disks, \
                 USB keys and network shares get a letter from D: onwards. AuxiFiles accepts \
                 Windows paths, and in the terminal every command understands them (ls c:\\, cd \
                 C:\\Users\\…, cp D:\\a.txt …). Nothing is mounted, moved or renamed: it is a \
                 translation, and it can be undone."
            ),
        ));
    if drives.available {
        drives_col = drives_col
            .push(
                widget::Row::new()
                    .spacing(12)
                    .align_y(iced::Alignment::Center)
                    .push(
                        widget::text::body(if drives.enabled {
                            t!(
                                "Lecteurs virtuels : activés (AuxiFiles et terminal)",
                                "Virtual drives: on (AuxiFiles and terminal)"
                            )
                        } else {
                            t!("Lecteurs virtuels : désactivés", "Virtual drives: off")
                        })
                        .width(iced::Length::Fill),
                    )
                    .push(widget::toggler(drives.enabled).on_toggle(Message::SetDrives)),
            )
            .push(widget::text::caption(
                t!(
                    "Le terminal en tient compte à son prochain lancement (Bash et Zsh).",
                    "The terminal applies it the next time it starts (Bash and Zsh)."
                ),
            ));
        if drives.enabled {
            let mut display = widget::Row::new()
                .spacing(8)
                .align_y(iced::Alignment::Center)
                .push(widget::text::body(t!("Chemins dans AuxiFiles :", "Paths in AuxiFiles:")));
            for (mode, label) in [("linux", t!(
                "Linux (/home/…)",
                "Linux (/home/…)"
            )), ("windows", t!("Windows (C:\\Users\\…)", "Windows (C:\\Users\\…)"))] {
                display = display.push(if drives.display == mode {
                    widget::button::suggested(label)
                } else {
                    widget::button::standard(label).on_press(Message::SetDrivesDisplay(mode.to_string()))
                });
            }
            drives_col = drives_col.push(display).push(
                widget::button::standard(t!(
                    "Lettres et réservations…",
                    "Letters and reservations…"
                )).on_press(Message::OpenDriveOptions),
            );
        }
    } else {
        drives_col = drives_col.push(widget::text::caption(
            t!(
                "Non disponible : les lecteurs virtuels viennent d'AuxiNux Shell 0.3.19 ou plus \
                 récent (commande auxidrive). Mettez le système à jour.",
                "Not available: virtual drives come from AuxiNux Shell 0.3.19 or later \
                 (auxidrive command). Update the system."
            ),
        ));
    }
    let drives_card = widget::container(drives_col)
        .class(super::apparence::carte())
        .padding(14)
        .width(iced::Length::Fill);

    // --- Activation et fonctions PRO -----------------------------------------
    let activation = &state.activation;
    let mut act_col = widget::Column::new().spacing(8).push(widget::text::heading(t!(
        "Activation et mode PRO",
        "Activation and PRO mode"
    )));
    if activation.available {
        act_col = act_col.push(widget::text::body(match activation.edition.as_deref() {
            Some("pro") => t!("Édition PRO activée.", "PRO edition activated."),
            Some(_) => t!(
                "AuxiNux OS est activé (activation gratuite).",
                "AuxiNux OS is activated (free activation)."
            ),
            None => t!(
                "AuxiNux OS n'est pas activé : édition de base. Tout ce que vous utilisez reste \
                 gratuit.",
                "AuxiNux OS is not activated: basic edition. Everything you use stays free."
            ),
        }));
        for feature in &activation.features {
            let (label, description, page) = crate::features::describe(&feature.id);
            let status = if feature.pro && feature.offered {
                t!("PRO — offerte pendant la bêta", "PRO — offered during the beta")
            } else if feature.entitled {
                if feature.pro { t!(
                    "PRO — incluse",
                    "PRO — included"
                ) } else { t!("Débloquée", "Unlocked") }
            } else if feature.pro {
                t!("PRO — édition PRO requise", "PRO — PRO edition required")
            } else {
                t!("Débloquée par l'activation gratuite", "Unlocked by the free activation")
            };
            let mut row = widget::Row::new()
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .push(
                    widget::Column::new()
                        .spacing(2)
                        .push(widget::text::body(label))
                        .push(widget::text::caption(format!("{status}. {description}")))
                        .width(iced::Length::Fill),
                );
            if let (Some(page), true) = (page, feature.entitled) {
                row = row.push(
                    widget::button::standard(t!("Configurer", "Configure"))
                        .on_press(Message::OpenShellSettings(page.to_string())),
                );
            }
            act_col = act_col.push(row);
        }
        act_col = act_col.push(
            widget::button::suggested(if activation.edition.is_some() {
                t!("Gérer l'activation", "Manage activation")
            } else {
                t!("Activer AuxiNux OS", "Activate AuxiNux OS")
            })
            .on_press(Message::OpenShellSettings("activation".into())),
        );
    } else {
        act_col = act_col.push(widget::text::caption(
            t!(
                "Non disponible : l'activation vient d'AuxiNux Shell (Paramètres > Activation), \
                 introuvable sur ce système.",
                "Not available: activation comes from AuxiNux Shell (Settings > Activation), \
                 which was not found on this system."
            ),
        ));
    }
    let act_card = widget::container(act_col)
        .class(super::apparence::carte())
        .padding(14)
        .width(iced::Length::Fill);

    widget::Column::new()
        .spacing(16)
        .push(header)
        .push(
            widget::scrollable(widget::Column::new().spacing(12).push(drives_card).push(act_card))
                .height(iced::Length::Fill),
        )
        .into()
}
