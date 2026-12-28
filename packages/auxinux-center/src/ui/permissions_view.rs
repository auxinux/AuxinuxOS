//! Vue PERMISSIONS de la page Applications (0.7.0): ce que chaque application
//! Flatpak a le droit de faire, et un interrupteur pour le retirer ou
//! l'accorder (voir permissions.rs).
//!
//! Les changements valent pour le compte courant seulement et ne demandent
//! aucun mot de passe; « Rétablir » rend les permissions que l'application
//! declare elle-meme.

use cosmic::{iced, widget, Element};

use crate::permissions::{AppPerms, PERMISSIONS};
use crate::ui::{widgets, App, Loading, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    match &app.permissions {
        Loading::Idle | Loading::Busy => widgets::loading(t!(
            "Lecture des applications Flatpak…",
            "Reading Flatpak applications…"
        ), ""),
        Loading::Ready(Err(reason)) => widgets::empty(t!(
            "Lecture des permissions impossible",
            "The permissions could not be read"
        ), reason),
        Loading::Ready(Ok(list)) if list.is_empty() => widgets::empty(
            t!("Aucune application Flatpak installée", "No Flatpak application installed"),
            t!(
                "Les applications installées depuis Flathub apparaîtront ici.",
                "Applications installed from Flathub will appear here."
            ),
        ),
        Loading::Ready(Ok(list)) => {
            let mut col = widget::Column::new().spacing(8).push(widget::text::caption(
                t!(
                    "Une application Flatpak est isolée du système: elle n'accède qu'à ce qui \
                     est permis ici. Retirer une permission peut l'empêcher de fonctionner; « \
                     Rétablir » rend celles que ses auteurs ont prévues. Ces réglages ne valent \
                     que pour votre compte.",
                    "A Flatpak application is isolated from the system: it only has access to \
                     what is allowed here. Removing a permission may stop it from working; \
                     “Reset” brings back those its authors intended. These settings only apply \
                     to your account."
                ),
            ));
            for entry in list {
                col = col.push(card(app, entry));
            }
            widget::scrollable(col).height(iced::Length::Fill).into()
        }
    }
}

fn card<'a>(app: &'a App, entry: &'a AppPerms) -> Element<'a, Message> {
    let idle = !app.op_running();
    let mut head = widget::Row::new()
        .spacing(12)
        .align_y(iced::Alignment::Center)
        .push(
            widget::Column::new()
                .spacing(2)
                .width(iced::Length::Fill)
                .push(widget::text::heading(entry.name.clone()))
                .push(widget::text::caption(entry.id.clone())),
        );
    if entry.overridden {
        head = head.push(
            widget::button::text(t!("Rétablir", "Reset"))
                .on_press_maybe(idle.then(|| Message::PermissionsReset(entry.id.clone()))),
        );
    }

    let mut col = widget::Column::new().spacing(6).push(head);
    for (index, (perm, granted)) in PERMISSIONS.iter().zip(&entry.granted).enumerate() {
        let id = entry.id.clone();
        let mut toggler = widget::toggler(*granted);
        if idle {
            toggler = toggler.on_toggle(move |on| Message::PermissionSet(id.clone(), index, on));
        }
        col = col.push(
            widget::Row::new()
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .push(
                    widget::Column::new()
                        .width(iced::Length::Fill)
                        .push(widget::text::body(perm.label.get()))
                        .push(widget::text::caption(perm.detail.get())),
                )
                .push(toggler),
        );
    }

    widget::container(col)
        .class(super::apparence::carte())
        .padding(12)
        .width(iced::Length::Fill)
        .into()
}
