//! Page ASSISTANT: le choix des applications au premier demarrage.
//!
//! Six etapes, une question par ecran: bienvenue, navigateur, lecteur
//! multimedia, profil d'usage (avec ses applications suggerees), vie
//! privee, recapitulatif. Rien n'est installe avant le dernier ecran, et le
//! recapitulatif montre exactement ce qui le sera. Une fois l'installation
//! finie, une page de bilan le remplace: ce qui est installe, ce qui a echoue. Le catalogue et le calcul de
//! la selection vivent dans assistant.rs, hors de l'interface.

use cosmic::{iced, widget, Element};

use crate::assistant::{self, App as Entry, Profil, LECTEURS, NAVIGATEURS, VIE_PRIVEE};
use crate::ui::{widgets, App, Message};

pub const STEPS: usize = 6;
/// Valeur de bouton radio pour « aucun ».
const AUCUN: usize = usize::MAX;

pub fn view(app: &App) -> Element<'_, Message> {
    if let Some(bilan) = &app.assistant_bilan {
        return fin(app, bilan);
    }
    let sel = &app.selection;
    let step = app.assistant_step.min(STEPS - 1);

    let header = widgets::header(
        t!("Assistant de configuration", "Setup assistant"),
        tf!("Étape {} sur {}", "Step {} of {}", step + 1, STEPS),
        vec![],
    );

    let body: Element<Message> = match step {
        0 => intro(),
        1 => question(
            t!("Quel navigateur voulez-vous ?", "Which browser would you like?"),
            t!(
                "Un seul sera installé. Vous pourrez en ajouter d'autres plus tard depuis la \
                 page Applications.",
                "Only one will be installed. You can add others later from the Applications page."
            ),
            radios(&NAVIGATEURS, sel.navigateur, Message::AssistantBrowser, t!(
                "Aucun pour l'instant",
                "None for now"
            )),
        ),
        2 => question(
            t!("Quel lecteur multimédia voulez-vous ?", "Which media player would you like?"),
            t!(
                "Pour vos vidéos et votre musique. Les codecs sont déjà installés: tout lecteur \
                 saura lire les formats courants.",
                "For your videos and music. The codecs are already installed: any player can \
                 read the common formats."
            ),
            radios(&LECTEURS, sel.lecteur, Message::AssistantPlayer, t!("Aucun", "None")),
        ),
        3 => profil(sel),
        4 => question(
            t!("Outils de vie privée", "Privacy tools"),
            t!("Proposés par AuxiNux, cochés d'avance. Décochez ceux dont vous ne \
             voulez pas.", "Suggested by AuxiNux, ticked in advance. Untick the ones you do not want."),
            checkboxes(
                VIE_PRIVEE.iter().copied().zip(sel.vie_privee.iter().copied()),
                Message::AssistantPrivacy,
            ),
        ),
        _ => recap(app),
    };

    // Navigation. « Suivant » n'existe pas au dernier ecran: c'est
    // « Installer », qui seul agit sur le systeme.
    let idle = !app.op_running();
    let mut nav = widget::Row::new().spacing(8).align_y(iced::Alignment::Center);
    nav = nav.push(
        widget::button::text(t!("Passer l'assistant", "Skip the assistant"))
            .on_press_maybe(idle.then_some(Message::AssistantSkip)),
    );
    nav = nav.push(widget::Space::new().width(iced::Length::Fill));
    if step > 0 {
        nav = nav.push(
            widget::button::standard(t!("Précédent", "Previous"))
                .on_press_maybe(idle.then_some(Message::AssistantBack)),
        );
    }
    if step + 1 < STEPS {
        nav = nav.push(
            widget::button::suggested(if step == 0 { t!(
                "Commencer",
                "Start"
            ) } else { t!("Suivant", "Next") })
                .on_press(Message::AssistantNext),
        );
    } else {
        nav = nav.push(
            widget::button::suggested(if app.assistant_installing {
                t!("Installation en cours…", "Installing…")
            } else {
                t!("Installer", "Install")
            })
            .on_press_maybe(idle.then_some(Message::AssistantInstall)),
        );
    }

    widget::Column::new()
        .spacing(16)
        .push(header)
        .push(widget::scrollable(body).height(iced::Length::Fill))
        .push(nav)
        .into()
}

fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    widget::container(content)
        .class(super::apparence::carte())
        .padding(16)
        .width(iced::Length::Fill)
        .into()
}

fn question<'a>(
    title: &'a str,
    hint: &'a str,
    choices: Element<'a, Message>,
) -> Element<'a, Message> {
    card(
        widget::Column::new()
            .spacing(12)
            .push(widget::text::title4(title))
            .push(widget::text::body(hint))
            .push(choices),
    )
}

fn intro<'a>() -> Element<'a, Message> {
    // Edition ARM: pas de couche Windows (Wine x86 indisponible), on ne la
    // promet pas.
    let socle = if assistant::couche_windows() {
        t!(
            "Votre système est installé avec le strict nécessaire: le bureau AuxiNux Shell, \
             l'éditeur AuxiText, le catalogue AuxiPak, quelques outils de KDE (lecteur PDF \
             Okular, images, captures). Ouvrez un programme Windows (.exe, .msi): ce qu'il faut \
             pour l'exécuter s'installe à ce moment-là. La suite bureautique LibreOffice et Bottles s'ajoutent à votre choix. KDE Plasma \
             s'installe depuis Réglages.",
            "Your system is installed with the bare minimum: the AuxiNux Shell desktop, the \
             AuxiText editor, the AuxiPak catalogue, a few KDE tools (Okular PDF reader, \
             pictures, screenshots). Open a Windows program (.exe, .msi): what it needs to run is \
             installed at that moment. The LibreOffice suite and Bottles are added to your choices. KDE Plasma can be \
             installed from Settings."
        )
    } else {
        t!(
            "Votre système est installé avec le strict nécessaire: le bureau AuxiNux Shell, \
             l'éditeur AuxiText, le catalogue AuxiPak et quelques outils de KDE (lecteur PDF \
             Okular, images, captures). La suite bureautique LibreOffice s'ajoute à votre choix. \
             KDE Plasma s'installe depuis Réglages.",
            "Your system is installed with the bare minimum: the AuxiNux Shell desktop, the \
             AuxiText editor, the AuxiPak catalogue and a few KDE tools (Okular PDF reader, \
             pictures, screenshots). The LibreOffice suite is added to your choices. KDE Plasma \
             can be installed from Settings."
        )
    };
    card(
        widget::Column::new()
            .spacing(12)
            .push(widget::text::title3(t!("Bienvenue dans AuxiNux OS", "Welcome to AuxiNux OS")))
            .push(widget::text::body(socle))
            .push(widget::text::body(
                t!(
                    "Aucune autre application n'a été choisie à votre place. Cet assistant vous \
                     demande ce que vous voulez: navigateur, lecteur multimédia, et des \
                     applications selon l'usage que vous faites de votre ordinateur.",
                    "No other application was chosen for you. This assistant asks what you want: \
                     browser, media player, and applications that match the way you use your \
                     computer."
                ),
            ))
            .push(widget::text::caption(
                t!(
                    "Rien n'est installé avant le dernier écran, qui récapitule vos choix. Une \
                     connexion Internet est nécessaire. Vous pourrez relancer cet assistant à \
                     tout moment depuis le centre de contrôle, dans Réglages.",
                    "Nothing is installed before the last screen, which sums up your choices. An \
                     Internet connection is required. You can run this assistant again at any \
                     time from the control center, in Settings."
                ),
            )),
    )
}

fn entry_label<'a>(entry: &Entry) -> Element<'a, Message> {
    widget::Column::new()
        .spacing(2)
        .push(widget::text::body(entry.name))
        .push(widget::text::caption(entry.summary.get()))
        .into()
}

fn radios<'a>(
    entries: &'static [Entry],
    selected: Option<usize>,
    on_pick: fn(Option<usize>) -> Message,
    none_label: &'a str,
) -> Element<'a, Message> {
    let selected = Some(selected.unwrap_or(AUCUN));
    let mut col = widget::Column::new().spacing(10);
    for (index, entry) in entries.iter().enumerate() {
        col = col.push(widget::radio(entry_label(entry), index, selected, move |v| {
            on_pick(Some(v))
        }));
    }
    col.push(widget::radio(
        widget::text::body(none_label),
        AUCUN,
        selected,
        move |_| on_pick(None),
    ))
    .into()
}

fn checkboxes<'a>(
    items: impl Iterator<Item = (Entry, bool)>,
    on_toggle: fn(usize, bool) -> Message,
) -> Element<'a, Message> {
    let mut col = widget::Column::new().spacing(10);
    for (index, (entry, checked)) in items.enumerate() {
        col = col.push(
            widget::Row::new()
                .spacing(10)
                .align_y(iced::Alignment::Center)
                .push(widget::checkbox(checked).on_toggle(move |v| on_toggle(index, v)))
                .push(entry_label(&entry)),
        );
    }
    col.into()
}

fn profil(sel: &assistant::Selection) -> Element<'_, Message> {
    let mut profiles = widget::Row::new().spacing(8);
    for &p in Profil::proposes() {
        let button = if p == sel.profil {
            widget::button::suggested(p.label())
        } else {
            widget::button::standard(p.label()).on_press(Message::AssistantProfil(p))
        };
        profiles = profiles.push(button);
    }
    let (_, effect) = crate::profile::describe(sel.profil.id());

    card(
        widget::Column::new()
            .spacing(12)
            .push(widget::text::title4(t!(
                "À quoi servira surtout cet ordinateur ?",
                "What will this computer mainly be used for?"
            )))
            .push(widget::text::body(
                t!(
                    "Le profil règle le système pour cet usage, et propose des applications. Il \
                     se change ensuite dans Réglages.",
                    "The profile tunes the system for that use, and suggests applications. It \
                     can be changed later in Settings."
                ),
            ))
            .push(profiles)
            .push(widget::text::caption(effect))
            .push(widget::text::heading(t!("Applications suggérées", "Suggested applications")))
            .push(checkboxes(
                sel.profil
                    .suggestions()
                    .iter()
                    .map(|(entry, _)| *entry)
                    .zip(sel.suggestions.iter().copied()),
                Message::AssistantSuggestion,
            )),
    )
}

fn recap(app: &App) -> Element<'_, Message> {
    let sel = &app.selection;
    let mut list = widget::Column::new().spacing(6);
    for entry in sel.applications() {
        let origin = match entry.source {
            assistant::Source::Flatpak => "Flatpak (Flathub)",
            assistant::Source::BraveOrigin => t!(
                "Dépôt officiel de Brave",
                "Official Brave repository"
            ),
        };
        list = list.push(
            widget::Row::new()
                .spacing(12)
                .push(widget::text::body(entry.name).width(iced::Length::Fixed(160.0)))
                .push(widget::text::caption(format!("{} — {}", entry.summary, origin))),
        );
    }

    card(
        widget::Column::new()
            .spacing(12)
            .push(widget::text::title4(t!("Récapitulatif", "Summary")))
            .push(widget::text::body(tf!(
                "Profil d'usage: {}. Ces applications vont être installées:",
                "Usage profile: {}. These applications will be installed:",
                sel.profil.label()
            )))
            .push(list)
            .push(widget::text::caption(if assistant::couche_windows() {
                t!(
                    "Bottles est toujours installé: c'est lui qui fait tourner les applications \
                     Windows exigeantes. Une seule autorisation vous sera demandée pour \
                     l'ensemble. L'installation peut prendre plusieurs minutes; vous pouvez \
                     suivre le détail ci-dessous.",
                    "Bottles is always installed: it runs demanding Windows applications. A \
                     single authorisation will be requested for everything. Installation may \
                     take several minutes; you can follow the details below."
                )
            } else {
                t!(
                    "Une seule autorisation vous sera demandée pour l'ensemble. L'installation \
                     peut prendre plusieurs minutes; vous pouvez suivre le détail ci-dessous.",
                    "A single authorisation will be requested for everything. Installation may \
                     take several minutes; you can follow the details below."
                )
            })),
    )
}

/// Page finale: le bilan de l'installation. Elle dit ce qui est installe, et
/// en cas d'erreur ce qui ne l'est pas, avec de quoi reessayer.
fn fin<'a>(app: &'a App, bilan: &'a assistant::Bilan) -> Element<'a, Message> {
    let idle = !app.op_running();
    // Rien d'installe du tout (autorisation refusee, pas de reseau...): ce
    // n'est pas une installation « avec des erreurs », elle n'a pas eu lieu.
    let partiel = !bilan.ok && !bilan.installees.is_empty();

    let header = widgets::header(
        t!("Assistant de configuration", "Setup assistant"),
        if bilan.ok { t!(
            "Terminé",
            "Finished"
        ) } else { t!("Terminé, avec des erreurs", "Finished, with errors") },
        vec![],
    );

    let (icone, titre) = if bilan.ok {
        // Noms Breeze MONOCHROMES en repli: une icone en couleur est teintee
        // d'un bloc et s'affiche en forme pleine.
        (
            crate::ui::icon("emblem-ok-symbolic", &["state-ok-symbolic", "object-select-symbolic"]),
            t!("Tout est installé !", "Everything is installed!"),
        )
    } else if partiel {
        (
            crate::ui::icon(
                "dialog-warning-symbolic",
                &["state-warning-symbolic", "messagebox_warning-symbolic"],
            ),
            t!("Installation terminée, avec des erreurs", "Installation finished, with errors"),
        )
    } else {
        (
            crate::ui::icon("dialog-error-symbolic", &["state-error-symbolic"]),
            t!("L'installation n'a pas abouti", "The installation did not succeed"),
        )
    };

    let mut col = widget::Column::new().spacing(12).push(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(icone.size(32))
            .push(widget::text::title4(titre)),
    );

    if !bilan.installees.is_empty() {
        col = col.push(widget::text::heading(if bilan.ok {
            t!("Vos applications sont prêtes:", "Your applications are ready:")
        } else {
            t!("Installées:", "Installed:")
        }));
        col = col.push(liste(&bilan.installees));
    }
    if !bilan.echecs.is_empty() {
        col = col.push(widget::text::heading(if partiel {
            t!("Non installées:", "Not installed:")
        } else {
            t!("Aucune application n'a été installée:", "No application was installed:")
        }));
        col = col.push(liste(&bilan.echecs));
    }
    if bilan.profil_echoue {
        col = col.push(widget::text::body(tf!(
            "Le profil d'usage « {} » n'a pas pu être appliqué.",
            "The usage profile “{}” could not be applied.",
            app.selection.profil.label()
        )));
    }

    if bilan.ok {
        col = col.push(widget::text::caption(
            t!(
                "Elles sont dans le menu des applications. Pour en ajouter d'autres, ouvrez la \
                 page Applications. L'assistant reste disponible ici à tout moment.",
                "They are in the applications menu. To add others, open the Applications page. \
                 The assistant remains available in Settings at any time."
            ),
        ));
    } else {
        // La cause est ecrite ICI, et pas seulement dans le panneau
        // d'operation: celui-ci se ferme, la page finale reste.
        if !bilan.message.is_empty() {
            col = col
                .push(widget::text::heading(t!("Cause signalée:", "Reported cause:")))
                .push(widget::text::monotext(bilan.message.clone()));
        }
        col = col.push(widget::text::caption(
            t!(
                "« Réessayer » relance l'installation de votre sélection; vérifiez d'abord la \
                 connexion Internet. Le journal complet est dans le panneau ci-dessous (« Voir \
                 le détail »). Tant que l'installation n'a pas réussi, l'assistant se rouvrira à \
                 la prochaine session.",
                "“Try again” restarts the installation of your selection; check the Internet \
                 connection first. The full log is in the panel below (“Show details”). As long \
                 as the installation has not succeeded, the assistant will open again at the \
                 next session."
            ),
        ));
    }

    let mut nav = widget::Row::new().spacing(8).align_y(iced::Alignment::Center);
    nav = nav.push(widget::Space::new().width(iced::Length::Fill));
    if !bilan.ok {
        nav = nav.push(
            widget::button::standard(t!("Réessayer", "Try again"))
                .on_press_maybe(idle.then_some(Message::AssistantInstall)),
        );
    }
    nav = nav.push(
        widget::button::suggested(if bilan.ok { t!(
            "Terminer",
            "Finish"
        ) } else { t!("Fermer l'assistant", "Close the assistant") })
            .on_press_maybe(idle.then_some(Message::AssistantFinish)),
    );

    widget::Column::new()
        .spacing(16)
        .push(header)
        .push(widget::scrollable(card(col)).height(iced::Length::Fill))
        .push(nav)
        .into()
}

fn liste<'a>(noms: &[&'static str]) -> Element<'a, Message> {
    let mut col = widget::Column::new().spacing(4).padding([0, 0, 0, 12]);
    for nom in noms {
        col = col.push(widget::text::body(format!("• {nom}")));
    }
    col.into()
}
