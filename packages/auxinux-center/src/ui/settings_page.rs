//! Page REGLAGES: bureau (AuxiNux Shell / KDE Plasma), assistant de
//! configuration, applications DEB, politique APT
//! maison, profil d'usage et acces aux reglages du bureau.
//!
//! Le Center ne reimplemente pas les reglages du bureau: il y renvoie.
//! Dupliquer les panneaux du bureau produirait deux endroits pour changer la
//! meme chose, avec des valeurs qui finissent par diverger.

use cosmic::{iced, widget, Element};

use crate::ui::{widgets, App, Message};

pub fn view(app: &App) -> Element<'_, Message> {
    let header = widgets::header(
        "Réglages",
        "Politique de paquets et accès aux réglages du bureau",
        vec![],
    );

    let apt = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading("Commandes APT directes"))
            .push(widget::text::caption(
                "Par défaut, « apt » et « apt-get » fonctionnent directement: un \
                 point de restauration est créé avant chaque opération, et le \
                 noyau, le bureau et ce centre ne peuvent pas être retirés par \
                 mégarde. Les masquer renvoie ces commandes vers « auxi », qui \
                 met Flatpak en avant.",
            ))
            .push(
                widget::Row::new()
                    .spacing(12)
                    .align_y(iced::Alignment::Center)
                    .push(
                        widget::text::body(if app.apt_direct {
                            "APT direct: actif (par défaut)"
                        } else {
                            "APT direct: masqué, renvoyé vers auxi"
                        })
                        .width(iced::Length::Fill),
                    )
                    .push(
                        widget::toggler(app.apt_direct).on_toggle(Message::ToggleAptPolicy),
                    ),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    // Depuis la 0.7.0, la page Applications offre toujours Flatpak/DEB: ce
    // reglage ne gouverne plus que le repli DEB de `auxi install NOM`.
    let deb = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading("Applications DEB en ligne de commande"))
            .push(widget::text::caption(
                "Les applications s'installent depuis Flatpak (Flathub), isolées du \
                 système; la page Applications permet toujours de choisir DEB. Ce \
                 réglage concerne « auxi install NOM »: activé, il prend le paquet \
                 DEB quand aucun Flatpak n'existe.",
            ))
            .push(
                widget::Row::new()
                    .spacing(12)
                    .align_y(iced::Alignment::Center)
                    .push(
                        widget::text::body(if app.deb_apps {
                            "Repli DEB d'auxi install: activé"
                        } else {
                            "Repli DEB d'auxi install: désactivé (recommandé)"
                        })
                        .width(iced::Length::Fill),
                    )
                    .push(widget::toggler(app.deb_apps).on_toggle(Message::ToggleDebApps)),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    // --- Profil d'usage -----------------------------------------------------
    // Les trois usages annonces par AuxiNuxOS. Le Center n'ecrit rien lui-meme:
    // il appelle `auxinux-profile`, seul proprietaire de ces reglages.
    let mut profile_col = widget::Column::new()
        .spacing(8)
        .push(widget::text::heading("Profil d'usage"));

    if app.profile.available {
        let (label, effect) = crate::profile::describe(&app.profile.current);
        profile_col = profile_col
            .push(widget::text::caption(format!(
                "Actuel: {label} — {effect}"
            )))
            .push(widget::text::caption(format!(
                "Alimentation {}, quantum audio {} échantillons, rtprio {}.",
                app.profile.power, app.profile.quantum, app.profile.rtprio
            )));

        let mut row = widget::Row::new().spacing(8);
        for name in crate::profile::PROFILES {
            let (label, _) = crate::profile::describe(name);
            // Le profil courant reste affiche mais non cliquable: reappliquer
            // le meme profil n'apporte rien et couterait une invite polkit.
            let button = if name == app.profile.current.as_str() {
                widget::button::suggested(label)
            } else {
                widget::button::standard(label).on_press(Message::SetProfile(name.to_string()))
            };
            row = row.push(button);
        }
        profile_col = profile_col.push(row);
    } else {
        profile_col = profile_col.push(widget::text::caption(
            "« auxinux-profile » est introuvable sur ce système: les profils \
             d'usage ne sont pas disponibles.",
        ));
    }

    let profile = widget::container(profile_col)
        .class(super::apparence::carte())
        .padding(14)
        .width(iced::Length::Fill);

    // --- Bureau ---------------------------------------------------------------
    // AuxiNux Shell par defaut (decision d'aporler, 2026-10-10), KDE Plasma au
    // choix, installe a la demande depuis 2026-10-23. Comme les profils: le choix courant est affiche, non cliquable.
    let mut desktop_col = widget::Column::new()
        .spacing(8)
        .push(widget::text::heading("Bureau"))
        .push(widget::text::caption(format!(
            "Ouvert à la connexion: {}. Le changement s'applique à la prochaine \
             ouverture de session; l'écran de connexion permet aussi de choisir \
             l'autre bureau pour une seule session.",
            crate::session::label(&app.desktop.default)
        )));
    if let Some(running) = &app.desktop.running {
        desktop_col = desktop_col.push(widget::text::caption(format!(
            "Session en cours: {}.",
            crate::session::label(running)
        )));
    }
    for (id, label, description) in crate::session::DESKTOPS {
        let installed = app.desktop.installed.iter().any(|i| i == id);
        let button = if id == app.desktop.default.as_str() {
            widget::button::suggested(label)
        } else if installed {
            widget::button::standard(label).on_press(Message::SetDesktopSession(id.to_string()))
        } else {
            widget::button::standard(label)
        };
        desktop_col = desktop_col.push(
            widget::Row::new()
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .push(button)
                .push(widget::text::caption(if installed {
                    description.to_string()
                } else {
                    format!("{description} (non installé)")
                })),
        );
    }
    // KDE Plasma n'est plus dans l'image (2026-10-23): installe ou retire a
    // la demande. Jamais retire depuis une session Plasma ouverte.
    let plasma_installed = app.desktop.installed.iter().any(|i| i == "plasma");
    let plasma_running = app.desktop.running.as_deref() == Some("plasma");
    if !plasma_installed {
        desktop_col = desktop_col.push(
            widget::Row::new()
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .push(widget::button::standard("Installer KDE Plasma").on_press(Message::InstallPlasma))
                .push(widget::text::caption(
                    "Bureau secondaire, à télécharger (Internet requis, environ 1 Go \
                     une fois installé). AuxiNux Shell reste le bureau par défaut.",
                )),
        );
    } else if !plasma_running {
        desktop_col = desktop_col.push(
            widget::Row::new()
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .push(widget::button::destructive("Retirer KDE Plasma").on_press(Message::RemovePlasma))
                .push(widget::text::caption(
                    "Libère de la place. AuxiNux Shell redevient le bureau ouvert à la connexion.",
                )),
        );
    } else {
        desktop_col = desktop_col.push(widget::text::caption(
            "Pour retirer KDE Plasma, ouvrez une session AuxiNux Shell.",
        ));
    }
    let desktop_choice = widget::container(desktop_col)
        .class(super::apparence::carte())
        .padding(14)
        .width(iced::Length::Fill);

    let assistant = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading("Assistant de configuration"))
            .push(widget::text::caption(
                "L'assistant du premier démarrage: navigateur, lecteur \
                 multimédia, applications selon votre profil, outils de vie privée. \
                 Le relancer n'enlève rien: il installe ce que vous ajoutez.",
            ))
            .push(
                widget::button::suggested("Relancer l'assistant")
                    .on_press(Message::AssistantRestart),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    let desktop = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading("Réglages du bureau"))
            .push(widget::text::caption(
                "Affichage, apparence, clavier, langue, réseau et comptes se \
                 configurent dans les Paramètres d'AuxiNux Shell.",
            ))
            .push(
                widget::button::suggested("Ouvrir les réglages du bureau")
                    .on_press(Message::OpenSystemSettings),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    let about = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading("À propos"))
            .push(widget::text::body(app.os_version.clone()))
            .push(widget::text::caption(
                "AuxiNux OS Center — centre de contrôle: applications, mises à jour, \
                 santé, sources, réglages et restauration.",
            ))
            .push(
                widget::button::text("Site du projet")
                    .on_press(Message::OpenUrl("https://os.auxinux.ca/auxinuxos".into())),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    widget::Column::new()
        .spacing(16)
        .push(header)
        .push(
            widget::scrollable(
                widget::Column::new()
                    .spacing(12)
                    .push(desktop_choice)
                    .push(assistant)
                    .push(deb)
                    .push(apt)
                    .push(profile)
                    .push(desktop)
                    .push(about),
            )
            .height(iced::Length::Fill),
        )
        .into()
}
