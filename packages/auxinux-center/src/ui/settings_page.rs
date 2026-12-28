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
        t!("Réglages", "Settings"),
        t!(
            "Bureau, politique de paquets et profil d'usage",
            "Desktop, package policy and usage profile"
        ),
        vec![],
    );

    let apt = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading(t!("Commandes APT directes", "Direct APT commands")))
            .push(widget::text::caption(
                t!(
                    "Par défaut, « apt » et « apt-get » fonctionnent directement: un point de \
                     restauration est créé avant chaque opération, et le noyau, le bureau et ce \
                     centre ne peuvent pas être retirés par mégarde. Les masquer renvoie ces \
                     commandes vers « auxi », qui met Flatpak en avant.",
                    "By default, “apt” and “apt-get” work directly: a restore point is created \
                     before each operation, and the kernel, the desktop and this center cannot \
                     be removed by accident. Hiding them sends these commands to “auxi”, which \
                     puts Flatpak first."
                ),
            ))
            .push(
                widget::Row::new()
                    .spacing(12)
                    .align_y(iced::Alignment::Center)
                    .push(
                        widget::text::body(if app.apt_direct {
                            t!("APT direct: actif (par défaut)", "Direct APT: on (default)")
                        } else {
                            t!(
                                "APT direct: masqué, renvoyé vers auxi",
                                "Direct APT: hidden, sent to auxi"
                            )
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
            .push(widget::text::heading(t!(
                "Applications DEB en ligne de commande",
                "DEB applications on the command line"
            )))
            .push(widget::text::caption(
                t!(
                    "Les applications s'installent depuis Flatpak (Flathub), isolées du système; \
                     la page Applications permet toujours de choisir DEB. Ce réglage concerne « \
                     auxi install NOM »: activé, il prend le paquet DEB quand aucun Flatpak \
                     n'existe.",
                    "Applications are installed from Flatpak (Flathub), isolated from the \
                     system; the Applications page always lets you choose DEB. This setting is \
                     about “auxi install NAME”: when on, it takes the DEB package if no Flatpak \
                     exists."
                ),
            ))
            .push(
                widget::Row::new()
                    .spacing(12)
                    .align_y(iced::Alignment::Center)
                    .push(
                        widget::text::body(if app.deb_apps {
                            t!("Repli DEB d'auxi install: activé", "DEB fallback of auxi install: on")
                        } else {
                            t!(
                                "Repli DEB d'auxi install: désactivé (recommandé)",
                                "DEB fallback of auxi install: off (recommended)"
                            )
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
        .push(widget::text::heading(t!("Profil d'usage", "Usage profile")));

    if app.profile.available {
        let (label, effect) = crate::profile::describe(&app.profile.current);
        profile_col = profile_col
            .push(widget::text::caption(tf!(
                "Actuel: {label} — {effect}", "Current: {label} — {effect}"
            )))
            .push(widget::text::caption(tf!(
                "Alimentation {}, quantum audio {} échantillons, rtprio {}.",
                "Power {}, audio quantum {} samples, rtprio {}.",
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
            t!(
                "« auxinux-profile » est introuvable sur ce système: les profils d'usage ne sont \
                 pas disponibles.",
                "“auxinux-profile” was not found on this system: usage profiles are not available."
            ),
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
        .push(widget::text::heading(t!("Bureau", "Desktop")))
        .push(widget::text::caption(tf!(
            "Ouvert à la connexion: {}. Le changement s'applique à la prochaine ouverture de \
             session; l'écran de connexion permet aussi de choisir l'autre bureau pour une seule \
             session.",
            "Opened at login: {}. The change applies the next time you log in; the login screen \
             also lets you choose the other desktop for a single session.",
            crate::session::label(&app.desktop.default)
        )));
    if let Some(running) = &app.desktop.running {
        desktop_col = desktop_col.push(widget::text::caption(tf!(
            "Session en cours: {}.", "Current session: {}.",
            crate::session::label(running)
        )));
    }
    for (id, label, description) in crate::session::DESKTOPS {
        let installed = app.desktop.installed.iter().any(|i| i == id);
        // Plasma absent: son bouton « Installer », plus bas, suffit.
        if !installed && id == "plasma" {
            continue;
        }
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
                    tf!("{description} (non installé)", "{description} (not installed)")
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
                .push(widget::button::standard(t!(
                    "Installer KDE Plasma",
                    "Install KDE Plasma"
                )).on_press(Message::InstallPlasma))
                .push(widget::text::caption(
                    t!(
                        "Bureau secondaire, à télécharger (Internet requis, environ 1 Go une \
                         fois installé). AuxiNux Shell reste le bureau par défaut.",
                        "Secondary desktop, to be downloaded (Internet required, about 1 GB once \
                         installed). AuxiNux Shell remains the default desktop."
                    ),
                )),
        );
    } else if !plasma_running {
        desktop_col = desktop_col.push(
            widget::Row::new()
                .spacing(12)
                .align_y(iced::Alignment::Center)
                .push(widget::button::destructive(t!(
                    "Retirer KDE Plasma",
                    "Remove KDE Plasma"
                )).on_press(Message::RemovePlasma))
                .push(widget::text::caption(
                    t!(
                        "Libère de la place. AuxiNux Shell redevient le bureau ouvert à la \
                         connexion.",
                        "Frees up space. AuxiNux Shell becomes the desktop opened at login again."
                    ),
                )),
        );
    } else {
        desktop_col = desktop_col.push(widget::text::caption(
            t!(
                "Pour retirer KDE Plasma, ouvrez une session AuxiNux Shell.",
                "To remove KDE Plasma, open an AuxiNux Shell session."
            ),
        ));
    }
    let desktop_choice = widget::container(desktop_col)
        .class(super::apparence::carte())
        .padding(14)
        .width(iced::Length::Fill);

    let assistant = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading(t!("Assistant de configuration", "Setup assistant")))
            .push(widget::text::caption(
                t!(
                    "L'assistant du premier démarrage: navigateur, lecteur multimédia, \
                     applications selon votre profil, outils de vie privée. Le relancer n'enlève \
                     rien: il installe ce que vous ajoutez.",
                    "The first start assistant: browser, media player, applications for your \
                     profile, privacy tools. Running it again removes nothing: it installs what \
                     you add."
                ),
            ))
            .push(
                widget::button::suggested(t!("Relancer l'assistant", "Run the assistant again"))
                    .on_press(Message::AssistantRestart),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    let desktop = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading(t!("Réglages du bureau", "Desktop settings")))
            .push(widget::text::caption(
                t!(
                    "Affichage, apparence, clavier, langue, réseau et comptes se configurent \
                     dans les Paramètres d'AuxiNux Shell.",
                    "Display, appearance, keyboard, language, network and accounts are \
                     configured in the AuxiNux Shell Settings."
                ),
            ))
            .push(
                widget::button::suggested(t!(
                    "Ouvrir les réglages du bureau",
                    "Open the desktop settings"
                ))
                    .on_press(Message::OpenSystemSettings),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    let about = widget::container(
        widget::Column::new()
            .spacing(8)
            .push(widget::text::heading(t!("À propos", "About")))
            .push(widget::text::body(app.os_version.clone()))
            .push(widget::text::caption(
                t!(
                    "AuxiNux OS Center — centre de contrôle: applications, mises à jour, santé, \
                     sources, réglages et restauration.",
                    "AuxiNux OS Center — control center: applications, updates, health, sources, \
                     settings and restore."
                ),
            ))
            .push(
                widget::button::text(t!("Site du projet", "Project website"))
                    .on_press(Message::OpenUrl("https://os.auxinux.ca/auxinuxos".into())),
            ),
    )
    .class(super::apparence::carte())
    .padding(14)
    .width(iced::Length::Fill);

    let mut cards = widget::Column::new()
        .spacing(12)
        .push(desktop_choice)
        .push(assistant)
        .push(deb)
        .push(apt)
        .push(profile);
    // Les Parametres du Shell ont deja ces deux cartes (demande d'aporler,
    // 2026-12-28): elles ne servent que sous un autre bureau.
    if !app.in_shell {
        cards = cards.push(desktop).push(about);
    }

    widget::Column::new()
        .spacing(16)
        .push(header)
        .push(widget::scrollable(cards).height(iced::Length::Fill))
        .into()
}
