# AuxiNux OS Center — conception

Centre de contrôle d'AuxiNuxOS, en Rust + libcosmic, intégré à l'ISO d'AuxiNuxOS.

## Objectifs

1. Recherche/install/désinstall/mise à jour d'applications, **Flathub par
   défaut**, **AuxiNux DEB** en alternative ou en repli.
2. **Mise à jour du système d'exploitation**, avec instantané préalable.
3. **Santé du système** : un diagnostic lisible, assorti de conseils.
4. **Restauration** : revenir à un état antérieur depuis un instantané BTRFS.
5. Gestion des **sources** : activer/désactiver les dépôts AuxiNux et autres,
   ajouter des dépôts (Docker, etc.), gérer les remotes Flatpak.
6. **Configuration** : politique APT maison (`auxi`), accès aux réglages du bureau.

## Stack (0.2)

| Couche | Choix |
|--------|-------|
| UI | **libcosmic** (Iced) — voir la note ci-dessous depuis le retour à Plasma |
| Asynchrone | `tokio` + `spawn_blocking`, isolé dans `task.rs` |
| Logique | Rust : `apps`, `sources`, `system`, `health`, `recovery`, `updates` |
| Types partagés | `model.rs` — un identifiant **par source** |
| Back-ends | `flatpak`, CLI `auxi`, `apt-cache`, `snapper`, `auxinux-profile` ; privilèges via `pkexec`/polkit |
| Infos système | crate `sysinfo` + `lspci` |

### Note 0.2.0 : libcosmic sur un bureau Plasma

Le bureau est KDE Plasma depuis le 2026-09-12. Le Center reste en libcosmic pour
cette version : l'interface existe, elle fonctionne sous n'importe quel
compositeur Wayland (libcosmic est iced + winit + wgpu, pas COSMIC), et la
réécrire coûterait 1 575 lignes d'interface contre **trois lignes** à changer
pour la garder. Le prix payé est visuel : l'application ne suit pas le thème
Breeze.

Le backend étant séparé par la feature `gui`, une interface Kirigami/QML pourra
s'y brancher sans toucher à la logique — en passant par l'interface
`auxinux-center --cli` (JSON) plutôt que par CXX-Qt, qui était le point
douloureux de la 0.1.

Kirigami/CXX-Qt a été abandonné en 0.2 : une fenêtre Qt/KDE au milieu d'un
bureau en Iced ne s'intègre pas, et la pile KF6 pesait dans l'ISO pour une
seule application. Go a été évalué et écarté — les défauts de la 0.1 étaient
architecturaux, pas liés au langage.

## Séparation backend / interface

L'interface est derrière la feature Cargo `gui`, active par défaut :

```bash
cargo check --no-default-features   # logique seule, aucune dépendance graphique
cargo build --release               # application complète
```

Sans cette séparation, la moindre vérification de la logique exigerait
Wayland, libxkbcommon et une pile graphique complète — impossible en
intégration continue et sur la plupart des machines de développement.

## Catalogue des applications (0.2.20)

`catalog.rs` lit deux sources déjà sur la machine et les fusionne par
identifiant AppStream : l'AppStream de Flathub (54 Mo de XML) et le DEP-11 de
Debian (23 Mo de YAML). Le résultat est gardé dans `~/.cache/auxinux-center` et
refait seulement quand une source change. La recherche est donc locale et
immédiate, là où `flatpak search` relisait tout le XML à chaque fois.

- Défaut = Flathub ; le paquet DEB de la même application devient la **source
  alternative**. Le lien vient des métadonnées ; l'ancienne devinette sur le nom
  ne sert plus que de repli.
- App absente de Flathub mais présente en DEB → affichée, source = DEB.
- **Français** : Flathub n'a de résumé en français que pour une application sur
  cinq. Celui de Debian comble une partie du manque ; `popular.rs` fournit un
  texte écrit par AuxiNux pour les applications les plus demandées. Le reste
  s'affiche en anglais, et la fiche le dit.
- **Icônes DEB** : `data/apt/51auxinux-center-icons` demande à apt les icônes
  64x64 de Debian (environ 7 Mo).
- **Captures** (`shots.rs`) : téléchargées à l'ouverture d'une fiche seulement.
  Voir [la position vie privée](privacy-stance.md).

## Langue

Le centre est en français ou en anglais, selon la langue du Shell, sinon celle
du système. Il n'a pas de réglage à lui : ce serait un doublon. Les deux textes
sont côte à côte dans le code (`t!("Fermer", "Close")`, `tf!` avec variables,
`lang::text` dans une table constante) : une traduction oubliée ne compile pas.

## Pas de doublon avec les Paramètres du Shell

Dans une session AuxiNux Shell, le centre ne montre pas ce que les Paramètres
du Shell offrent déjà : page « Fonctionnalités AuxiNux » (lecteurs virtuels,
activation), cartes « Réglages du bureau » et « À propos », carte « Matériel et
session ». Sous un autre bureau (Plasma…), tout est là. Règle :
`apparence::parametres_du_shell()`.

## Ouvrir le centre au bon endroit

- `auxinux-center --rechercher TERME`
- `auxinux-center --application ID` (identifiant Flatpak ou paquet)
- `auxinux-center --page maj|installees|sante|restauration|sources|reglages`

## Identifiant par source

La fusion conserve désormais un **identifiant par source** (`AppEntry.deb_name`).
En 0.1, une fiche Flathub basculée sur DEB transmettait l'app-id Flatpak
(`org.videolan.VLC`) à apt-get au lieu du nom de paquet (`vlc`) : l'installation
échouait, ou visait un paquet homonyme. L'interface affiche maintenant
l'identifiant réellement visé sous chaque fiche.

## Sections

| Section | Rôle |
|---|---|
| Applications | rayons, recherche, fiche détaillée (captures, FR/EN), installation, ouverture, désinstallation, bascule Flathub/DEB |
| Mises à jour | applications une à une (nouveautés, tailles) et système en un bloc, via `auxi upgrade` (donc avec instantané) |
| Santé | disque, mémoire, services en échec, mises à jour, restauration, démarrage |
| Restauration | instantanés BTRFS : lister, créer, revenir en arrière, en supprimer plusieurs ; [réinitialiser le système](reinitialisation.md) |
| Sources | dépôts APT, dépôts connus, remotes Flatpak |
| Réglages | politique APT, **profil d'usage** (bureautique / multimédia / jeu) et accès aux réglages du bureau |

La section Santé donne un **conseil en français courant** pour chaque anomalie.
Afficher « swap : 94 % » sans dire quoi faire ne sert qu'à ceux qui savaient
déjà.

## Asynchrone

Toutes les opérations passent par `task::background()`, qui exécute le travail
bloquant sur un fil séparé et renvoie le résultat sous forme de message. En 0.1,
chaque installation figeait la fenêtre — parfois plusieurs minutes, sans qu'on
puisse distinguer une attente d'un plantage.

Tout le contact avec l'API de tâche de libcosmic est concentré dans cette seule
fonction : si l'API bouge d'une version à l'autre, une fonction est à corriger,
pas six pages.

## Sécurité

- Aucune écriture directe sous `/etc` par l'app : tout passe par `pkexec`
  (agent polkit). Les presets génèrent un script root unique (1 invite).
- Clés GPG installées sous `/etc/apt/keyrings/*.asc` avec `Signed-By` (deb822),
  jamais `apt-key`.
- Validation des noms de fichiers (pas de `/` ni `..`).

## Intégration ISO

- `packages/auxinux-center/` : code + données.
- `image-builder/scripts/install-auxinux-center.sh` : build + install rootfs.
- Câblé dans `image-builder/build-image.sh` après la config Flatpak.
- L'app **persiste** sur le système installé (pas un artefact live).

## Feuille de route

Livré en 0.2 : libcosmic, opérations asynchrones, identifiant par source,
sections Mises à jour / Santé / Restauration.

Livré ensuite : sortie en direct et barre de progression, puis en 0.2.20
catalogue AppStream unifié, file d'opérations et interface bilingue.

Pistes : pilotes, sauvegardes.
