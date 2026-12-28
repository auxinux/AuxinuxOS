//! Fiche d'une application: captures, description en francais et en anglais,
//! nouveautes, tailles, et toutes les actions possibles.

use cosmic::{iced, widget, Element};

use crate::catalog::Bi;
use crate::model::{SOURCE_DEB, SOURCE_FLATHUB};
use crate::ui::store::{Goodbye, Picture, Sheet};
use crate::ui::{widgets, App, Loading, Message};

pub fn view<'a>(app: &'a App, sheet: &'a Sheet) -> Element<'a, Message> {
    let back = widget::button::text(t!("Retour", "Back"))
        .leading_icon(widget::icon::from_name("go-previous-symbolic").size(16))
        .on_press(Message::CloseSheet);

    let mut col = widget::Column::new().spacing(16).padding([0, 12, 12, 0]).push(head(app, sheet));
    if !sheet.pictures.is_empty() {
        col = col.push(shots(sheet));
    }
    col = col.push(texts(sheet)).push(facts(sheet));

    widget::Column::new()
        .spacing(12)
        .push(back)
        .push(widget::scrollable(col).height(iced::Length::Fill))
        .into()
}

fn head<'a>(app: &'a App, sheet: &'a Sheet) -> Element<'a, Message> {
    let entry = &sheet.entry;
    let installed = entry.is_installed(&sheet.source);
    let target = sheet.target();

    let mut text = widget::Column::new()
        .spacing(4)
        .width(iced::Length::Fill)
        .push(widget::text::title3(entry.name.clone()));
    if !sheet.details.developer.is_empty() {
        let author = &sheet.details.developer;
        text = text.push(widget::text::caption(if entry.verified && sheet.source == SOURCE_FLATHUB {
            tf!("{author} · auteur vérifié par Flathub", "{author} · author verified by Flathub")
        } else {
            author.clone()
        }));
    }
    text = text.push(widget::text::body(entry.summary.clone()));

    let mut actions: Vec<Element<Message>> = vec![super::apps_page::main_action(app, entry, &sheet.source)];
    if installed && app.job_state(&target).is_none() {
        if app.has_update(&target) {
            actions.push(
                widget::button::suggested(t!("Mettre à jour", "Update"))
                    .on_press(Message::Do(crate::ui::store::Kind::Update, target.clone()))
                    .into(),
            );
        }
        actions.push(
            widget::button::destructive(t!("Désinstaller", "Uninstall"))
                .on_press(Message::AskRemove(target))
                .into(),
        );
    }
    // Deux sources: choisir ici, sans revenir a la liste.
    if entry.sources.len() > 1 {
        for source in &entry.sources {
            let label = widgets::source_label(source);
            actions.push(if *source == sheet.source {
                widget::button::standard(format!("✓ {label}")).into()
            } else {
                widget::button::text(label).on_press(Message::SheetSource(source.clone())).into()
            });
        }
    }

    card(
        widget::Row::new()
            .spacing(16)
            .push(super::apps_page::app_icon(&entry.icon, 96))
            .push(text.push(widget::Space::new().height(4)).push(widget::flex_row(actions).spacing(8))),
    )
}

fn shots(sheet: &Sheet) -> Element<'_, Message> {
    const HEIGHT: f32 = 360.0;
    let centered = |e: Element<'static, Message>| {
        widget::container(e).center_x(iced::Length::Fill).center_y(iced::Length::Fixed(HEIGHT))
    };
    let picture = match &sheet.pictures[sheet.shot] {
        Picture::Ready(path) => centered(
            widget::image(widget::image::Handle::from_path(path))
                .content_fit(iced::ContentFit::Contain)
                .width(iced::Length::Fill)
                .height(iced::Length::Fixed(HEIGHT))
                .into(),
        ),
        Picture::Waiting => centered(widget::text::caption(t!("Chargement de la capture…", "Loading screenshot…")).into()),
        Picture::Failed => centered(
            widget::text::caption(t!(
                "Capture indisponible (hors ligne, ou retirée par ses auteurs).",
                "Screenshot unavailable (offline, or withdrawn by its authors)."
            ))
            .into(),
        ),
    };

    let count = sheet.pictures.len();
    let mut col = widget::Column::new().spacing(8).push(picture);
    let caption = sheet.details.shots[sheet.shot].caption.get(sheet.english);
    let mut row = widget::Row::new()
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .push(widget::text::caption(caption.to_string()).width(iced::Length::Fill));
    if count > 1 {
        row = row
            .push(
                widget::button::icon(widget::icon::from_name("go-previous-symbolic"))
                    .on_press(Message::Shot((sheet.shot + count - 1) % count)),
            )
            .push(widget::text::caption(format!("{} / {count}", sheet.shot + 1)))
            .push(
                widget::button::icon(widget::icon::from_name("go-next-symbolic"))
                    .on_press(Message::Shot((sheet.shot + 1) % count)),
            );
    }
    col = col.push(row);
    card(col)
}

/// Description et nouveautes, avec le choix de la langue quand les deux
/// existent, et l'aveu quand il n'y en a qu'une.
fn texts(sheet: &Sheet) -> Element<'_, Message> {
    let d = &sheet.details;
    let mut title = widget::Row::new()
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .push(widget::text::heading(t!("Description", "Description")).width(iced::Length::Fill));
    if d.description.has_both() || d.notes.has_both() {
        for (label, english) in [("Français", false), ("English", true)] {
            title = title.push(
                widget::button::custom(widget::text::caption(label))
                    .padding([2, 10])
                    .class(if english == sheet.english {
                        cosmic::theme::Button::Suggested
                    } else {
                        cosmic::theme::Button::Text
                    })
                    .on_press(Message::SheetEnglish(english)),
            );
        }
    }
    let mut col = widget::Column::new().spacing(8).push(title);

    let missing = |text: &Bi| -> Option<&'static str> {
        if text.is_empty() || !text.get(sheet.english).is_empty() && text.has_both() {
            None
        } else if text.fr.is_empty() && !sheet.english {
            Some(t!(
                "Les auteurs ne fournissent ce texte qu'en anglais.",
                "The authors only provide this text in English."
            ))
        } else if text.en.is_empty() && sheet.english {
            Some(t!("Texte offert en français seulement.", "This text is only available in French."))
        } else {
            None
        }
    };
    if d.description.is_empty() {
        col = col.push(widget::text::body(if sheet.complete {
            t!("Aucune description fournie.", "No description provided.")
        } else {
            t!("Lecture de la description…", "Reading the description…")
        }));
    } else {
        if let Some(note) = missing(&d.description) {
            col = col.push(widget::text::caption(note));
        }
        col = col.push(widget::text::body(d.description.get(sheet.english).to_string()));
    }
    if !d.notes.is_empty() {
        let version = &d.version;
        col = col
            .push(widget::text::heading(if version.is_empty() {
                t!("Nouveautés", "What's new").to_string()
            } else {
                tf!("Nouveautés de la version {version}", "What's new in version {version}")
            }))
            .push(widget::text::body(d.notes.get(sheet.english).to_string()));
    }
    card(col)
}

fn facts(sheet: &Sheet) -> Element<'_, Message> {
    let d = &sheet.details;
    let waiting = if sheet.complete { t!("inconnue", "unknown") } else { "…" };
    let or_waiting = |s: &str| if s.is_empty() { waiting.to_string() } else { s.to_string() };
    let categories: Vec<&str> = d.categories.iter().map(|c| c.label()).collect();
    let rows = [
        (t!("Version", "Version"), or_waiting(&d.version)),
        (t!("Publiée le", "Released"), d.released.clone()),
        (t!("Téléchargement", "Download"), or_waiting(&d.download_size)),
        (t!("Taille installée", "Installed size"), or_waiting(&d.installed_size)),
        (t!("Licence", "Licence"), d.license.clone()),
        (t!("Rayon", "Category"), categories.join(", ")),
        (t!("Source", "Source"), widgets::source_label(&sheet.source).to_string()),
        (
            if sheet.source == SOURCE_DEB { t!("Paquet", "Package") } else { t!("Identifiant", "Identifier") },
            sheet.target().id,
        ),
    ];
    let mut col = widget::Column::new()
        .spacing(6)
        .push(widget::text::heading(t!("Informations", "Information")));
    for (label, value) in rows {
        if !value.is_empty() {
            col = col.push(
                widget::Row::new()
                    .spacing(12)
                    .push(widget::text::caption(label).width(iced::Length::Fixed(150.0)))
                    .push(widget::text::body(value).width(iced::Length::Fill)),
            );
        }
    }
    if d.homepage.starts_with("https://") || d.homepage.starts_with("http://") {
        col = col.push(
            widget::button::link(t!("Site de l'application", "Application website"))
                .on_press(Message::OpenUrl(d.homepage.clone())),
        );
    }
    card(col)
}

/// Fenetre de confirmation d'une desinstallation.
pub fn goodbye(ask: &Goodbye) -> Element<'_, Message> {
    let name = &ask.target.name;
    let mut dialog = widget::dialog()
        .title(tf!("Désinstaller {name} ?", "Uninstall {name}?"))
        .primary_action(
            widget::button::destructive(t!("Désinstaller", "Uninstall"))
                .on_press_maybe(ask.allowed().then_some(Message::ConfirmRemove)),
        )
        .secondary_action(widget::button::standard(t!("Annuler", "Cancel")).on_press(Message::CancelRemove));

    if ask.target.source != SOURCE_DEB {
        return dialog
            .control(
                widget::checkbox(ask.delete_data)
                    .label(t!("Effacer aussi ses réglages et ses données", "Also erase its settings and data"))
                    .on_toggle(Message::RemoveData),
            )
            .body(if ask.delete_data {
                t!(
                    "Ses réglages, comptes et fichiers internes seront perdus. Vos documents, eux, restent.",
                    "Its settings, accounts and internal files will be lost. Your documents stay."
                )
            } else {
                t!(
                    "Ses réglages sont gardés: réinstallée, elle se retrouvera comme avant.",
                    "Its settings are kept: if you reinstall it, you will find it as it was."
                )
            })
            .into();
    }
    dialog = match &ask.preview {
        Loading::Ready(Ok(r)) if !r.blocked.is_empty() => {
            let list = r.blocked.join(", ");
            dialog.body(tf!(
                "Impossible d'ici: cela retirerait des éléments d'AuxiNux OS ({list}).",
                "Not possible here: this would remove parts of AuxiNux OS ({list})."
            ))
        }
        Loading::Ready(Ok(r)) if !r.also.is_empty() => {
            let count = r.also.len();
            let mut list = r.also.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
            if count > 12 {
                list.push('…');
            }
            dialog.body(tf!(
                "{count} autre(s) paquet(s) en dépendent et partiront aussi: {list}. Un point de \
                 restauration est créé avant.",
                "{count} other package(s) depend on it and will go too: {list}. A restore point is \
                 created first."
            ))
        }
        Loading::Ready(Ok(_)) => dialog.body(t!(
            "Rien d'autre ne sera retiré. Un point de restauration est créé avant.",
            "Nothing else will be removed. A restore point is created first."
        )),
        Loading::Ready(Err(e)) => dialog.body(tf!(
            "apt ne peut pas la désinstaller: {e}",
            "apt cannot uninstall it: {e}"
        )),
        _ => dialog.body(t!("Vérification de ce qui serait retiré…", "Checking what would be removed…")),
    };
    dialog.into()
}

fn card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    widget::container(content)
        .class(super::apparence::carte())
        .padding(16)
        .width(iced::Length::Fill)
        .into()
}
