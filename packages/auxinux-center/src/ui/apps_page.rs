//! Page APPLICATIONS: recherche, rayons, installation, desinstallation.
//!
//! Flatpak (Flathub) d'abord: c'est la source choisie a l'ouverture. Depuis
//! la 0.7.0 (decision d'aporler, 2026-12-15), la liste deroulante est TOUJOURS
//! offerte et bascule toute la page sur DEB, sans passer par les Reglages:
//! choisir DEB dans la liste est l'autorisation (le centre passe `--allow-deb`
//! a auxi pour cette installation seulement).

use cosmic::{iced, widget, Element};

use crate::catalog::Category;
use crate::model::AppEntry;
use crate::ui::store::Kind;
use crate::ui::{widgets, App, AppsView, Loading, Message, APPS_SOURCES};

/// Largeur visee d'une vignette: la grille prend autant de colonnes qu'il en
/// tient.
const CARD_WIDTH: f32 = 300.0;
/// Vignettes montrees d'un coup, et ajoutees par « Afficher plus ».
pub const PAGE: usize = 60;

/// Libelles de la liste deroulante, dans l'ordre de APPS_SOURCES.
fn source_labels() -> &'static [&'static str] {
    const FR: &[&str] = &["Flatpak (Flathub, recommandé)", "DEB (Debian et AuxiNux)"];
    const EN: &[&str] = &["Flatpak (Flathub, recommended)", "DEB (Debian and AuxiNux)"];
    if crate::lang::en() { EN } else { FR }
}

pub fn view(app: &App) -> Element<'_, Message> {
    if let Some(sheet) = &app.sheet {
        return super::details_page::view(app, sheet);
    }
    let tools = matches!(app.apps_view, AppsView::Kernel | AppsView::Permissions);

    // Titre et source sur une ligne, vues sur la suivante: sur une seule, les
    // textes tombaient dans une colonne d'un mot (0.7.0, 2026-12-16).
    let mut title = widget::Row::new()
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .push(widget::text::title3(t!("Applications", "Applications")).width(iced::Length::Fill));
    // Installees montre les deux sources: la liste n'y a pas de sens.
    if !tools && app.apps_view != AppsView::Installed {
        let selected = APPS_SOURCES.iter().position(|s| *s == app.apps_source());
        title = title
            .push(widget::text::body(t!("Source", "Source")))
            .push(widget::dropdown(source_labels(), selected, Message::AppsSource));
    }

    let tab = |label: &'static str, active: bool, message: Message| -> Element<Message> {
        if active {
            widget::button::suggested(label).on_press(message).into()
        } else {
            widget::button::standard(label).on_press(message).into()
        }
    };
    let mut tabs: Vec<Element<Message>> = vec![
        tab(
            t!("Découvrir", "Discover"),
            matches!(app.apps_view, AppsView::Featured | AppsView::Category(_) | AppsView::Search(_)),
            Message::ShowFeatured,
        ),
        tab(t!(
            "Installées",
            "Installed"
        ), app.apps_view == AppsView::Installed, Message::ShowInstalled),
        tab(t!(
            "Permissions",
            "Permissions"
        ), app.apps_view == AppsView::Permissions, Message::ShowPermissions),
        tab(t!("Noyau", "Kernel"), app.apps_view == AppsView::Kernel, Message::ShowKernel),
    ];
    // Les programmes Windows (Wine, Bottles) se gerent dans l'application
    // du Shell qui leur est dediee, pas dans le catalogue Flatpak/DEB.
    if app.windows_apps {
        tabs.push(tab(t!(
            "Applications Windows",
            "Windows applications"
        ), false, Message::OpenWindowsApps));
    }

    let page = widget::Column::new().spacing(12).push(title).push(widget::flex_row(tabs).spacing(8));
    match app.apps_view {
        AppsView::Kernel => return page.push(super::kernel_view::view(app)).into(),
        AppsView::Permissions => return page.push(super::permissions_view::view(app)).into(),
        _ => {}
    }

    let installed = app.apps_view == AppsView::Installed;
    let mut page = page.push(
        widget::search_input(
            if installed {
                t!("Filtrer les applications installées…", "Filter installed applications…")
            } else {
                t!("Rechercher une application…", "Search for an application…")
            },
            &app.query,
        )
        .on_input(Message::SearchInput)
        .on_submit(|_| Message::SearchSubmit)
        .on_clear(Message::SearchClear)
        .width(iced::Length::Fill),
    );

    if !installed && !matches!(app.apps_view, AppsView::Search(_)) {
        let mut chips: Vec<Element<Message>> = vec![chip(
            t!("Sélection", "Featured"),
            app.apps_view == AppsView::Featured,
            Message::ShowFeatured,
        )];
        chips.extend(Category::ALL.map(|c| {
            chip(c.label(), app.apps_view == AppsView::Category(c), Message::ShowCategory(c))
        }));
        page = page.push(widget::flex_row(chips).spacing(4));
    }
    // En DEB, dire ce que l'on quitte: ni isolation, versions de Debian stable.
    if !installed && app.apps_source() != APPS_SOURCES[0] {
        page = page.push(widget::text::caption(t!(
            "DEB : non isolé du système, versions de Debian stable.",
            "DEB: not isolated from the system, Debian stable versions."
        )));
    }
    if !installed && !app.catalog_ready {
        page = page.push(download_card(app));
    }
    page.push(body(app, installed)).into()
}

fn chip(label: &'static str, active: bool, message: Message) -> Element<'static, Message> {
    widget::button::custom(widget::text::body(label))
        .padding([4, 12])
        .selected(active)
        .class(if active { cosmic::theme::Button::Suggested } else { cosmic::theme::Button::Text })
        .on_press(message)
        .into()
}

/// Premiere utilisation: le catalogue de Flathub n'est pas dans l'image, et
/// ouvrir le centre ne doit pas le telecharger de lui-meme (vie privee).
fn download_card(app: &App) -> Element<'_, Message> {
    widget::container(
        widget::Row::new()
            .spacing(12)
            .align_y(iced::Alignment::Center)
            .push(
                widget::Column::new()
                    .spacing(2)
                    .width(iced::Length::Fill)
                    .push(widget::text::heading(t!(
                        "Le catalogue de Flathub n'est pas encore sur cet ordinateur",
                        "The Flathub catalogue is not on this computer yet"
                    )))
                    .push(widget::text::caption(t!(
                        "Il apporte les icônes, les descriptions et les captures de milliers \
                         d'applications (environ 50 Mo).",
                        "It brings the icons, descriptions and screenshots of thousands of \
                         applications (about 50 MB)."
                    ))),
            )
            .push(
                widget::button::suggested(t!("Télécharger", "Download"))
                    .on_press_maybe((!matches!(app.apps, Loading::Busy)).then_some(Message::DownloadCatalog)),
            ),
    )
    .class(super::apparence::carte())
    .padding(12)
    .width(iced::Length::Fill)
    .into()
}

fn body(app: &App, installed: bool) -> Element<'_, Message> {
    let list = match &app.apps {
        Loading::Busy | Loading::Idle => {
            return widgets::loading(
                match app.apps_view {
                    AppsView::Search(_) => t!("Recherche en cours…", "Searching…"),
                    AppsView::Installed => t!(
                        "Lecture des applications installées…",
                        "Reading installed applications…"
                    ),
                    _ => t!("Chargement des applications…", "Loading applications…"),
                },
                widgets::stage_or_start(&app.apps_stage),
            )
        }
        Loading::Ready(list) => list,
    };
    let filter = crate::catalog::fold(app.query.trim());
    let shown: Vec<&AppEntry> = list
        .iter()
        .filter(|e| {
            if installed {
                filter.is_empty()
                    || crate::catalog::fold(&e.name).contains(&filter)
                    || crate::catalog::fold(&e.summary).contains(&filter)
                    || e.id.to_lowercase().contains(&filter)
            } else {
                e.has_source(app.apps_source())
            }
        })
        .collect();
    if shown.is_empty() {
        return if list.is_empty() || installed {
            widgets::empty(
                t!("Aucune application trouvée", "No application found"),
                t!(
                    "Essayez un autre terme, ou parcourez les rayons.",
                    "Try another word, or browse the categories."
                ),
            )
        } else {
            widgets::empty(
                t!(
                    "Aucune application trouvée dans cette source",
                    "No application found in this source"
                ),
                t!("Essayez l'autre source de la liste.", "Try the other source in the list."),
            )
        };
    }

    widget::responsive(move |size| {
        // La barre de defilement mange quelques pixels a droite.
        let columns = (((size.width - 12.0) / CARD_WIDTH) as usize).clamp(1, 4);
        let mut col = widget::Column::new().spacing(10).padding([0, 12, 12, 0]);
        let visible = &shown[..shown.len().min(app.apps_shown)];
        for line in visible.chunks(columns) {
            let mut row = widget::Row::new().spacing(10);
            for entry in line {
                row = row.push(card(app, entry));
            }
            for _ in line.len()..columns {
                row = row.push(widget::Space::new().width(iced::Length::FillPortion(1)));
            }
            col = col.push(row);
        }
        if shown.len() > visible.len() {
            let left = shown.len() - visible.len();
            col = col.push(
                widget::container(
                    widget::button::standard(tf!("Afficher plus ({left})", "Show more ({left})"))
                        .on_press(Message::ShowMore),
                )
                .center_x(iced::Length::Fill),
            );
        }
        widget::scrollable(col).height(iced::Length::Fill).into()
    })
    .into()
}

/// Icone des applications sans icone connue. Dans le programme, et non prise
/// dans le theme: « application-x-executable » n'existe qu'en petite taille
/// dans Breeze, et libcosmic affichait alors son carre « ! », comme une erreur
/// (vu dans la VM le 2026-12-28).
const GENERIC_ICON: &[u8] = include_bytes!("../../data/icons/application-generique.svg");

/// Icone d'une application, ou une icone generique.
pub fn app_icon(path: &str, size: u16) -> Element<'static, Message> {
    if path.is_empty() {
        widget::icon::from_svg_bytes(GENERIC_ICON).icon().size(size).into()
    } else {
        widget::icon::from_path(path.into()).icon().size(size).into()
    }
}

/// Bouton principal d'une application, selon son etat: installer, ouvrir, ou
/// l'operation deja demandee. Un seul bouton: « Installer » et « Désinstaller »
/// cote a cote laissaient deviner ce qui etait deja present.
pub fn main_action(app: &App, entry: &AppEntry, source: &str) -> Element<'static, Message> {
    let target = entry.target(source);
    if let Some(state) = app.job_state(&target) {
        return widget::button::standard(state).into();
    }
    if entry.is_installed(source) {
        widget::button::standard(t!("Ouvrir", "Open")).on_press(Message::OpenApp(target)).into()
    } else {
        widget::button::suggested(t!("Installer", "Install"))
            .on_press(Message::Do(Kind::Install, target))
            .into()
    }
}

/// Resume coupe a la longueur de deux lignes de vignette.
fn two_lines(summary: &str) -> String {
    const MAX: usize = 64;
    match summary.char_indices().nth(MAX) {
        Some((cut, _)) => format!("{}…", summary[..cut].trim_end()),
        None => summary.to_string(),
    }
}

fn card<'a>(app: &'a App, entry: &'a AppEntry) -> Element<'a, Message> {
    use iced::core::text::{Ellipsize, EllipsizeHeightLimit};
    let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
    let source = app.source_for(entry);

    let mut origin = widgets::source_label(&source).to_string();
    if entry.is_installed(&source) && app.apps_view != AppsView::Installed {
        origin = tf!("{origin} · installée", "{origin} · installed");
    } else if !entry.size.is_empty() {
        origin = format!("{origin} · {}", entry.size);
    } else if entry.verified && source == APPS_SOURCES[0] {
        origin = tf!("{origin} · auteur vérifié", "{origin} · verified author");
    }

    let text = widget::Column::new()
        .spacing(2)
        .width(iced::Length::Fill)
        .push(widget::text::heading(entry.name.clone()).ellipsize(one_line))
        .push(
            // Deux lignes au plus. Coupe ici et non par `ellipsize`, qui decale
            // la deuxieme ligne d'une espace.
            widget::container(widget::text::caption(two_lines(&entry.summary)))
                .height(iced::Length::Fixed(34.0))
                .clip(true),
        );
    let mut actions = widget::Row::new()
        .spacing(4)
        .align_y(iced::Alignment::Center)
        .push(widget::text::caption(origin).ellipsize(one_line).width(iced::Length::Fill));
    // Dans « Installees », desinstaller sans passer par la fiche.
    let target = entry.target(&source);
    if app.apps_view == AppsView::Installed && app.job_state(&target).is_none() {
        actions = actions.push(widget::tooltip(
            widget::button::icon(crate::ui::icon("edit-delete-symbolic", &["user-trash-symbolic", "edit-delete"]))
                .on_press(Message::AskRemove(target)),
            widget::text::caption(t!("Désinstaller", "Uninstall")),
            widget::tooltip::Position::Top,
        ));
    }
    let content = widget::Column::new()
        .spacing(8)
        .push(
            widget::Row::new()
                .spacing(12)
                .push(app_icon(&entry.icon, 48))
                .push(text),
        )
        .push(actions.push(main_action(app, entry, &source)));

    widget::button::custom(content)
        .class(super::apparence::carte_cliquable())
        .padding(12)
        .width(iced::Length::FillPortion(1))
        .on_press(Message::OpenSheet(Box::new(entry.clone()), source))
        .into()
}
