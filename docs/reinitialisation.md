# Réinitialiser AuxiNux OS

Depuis la 0.7.2. Dans le centre de contrôle, page **Restauration**, ou dans un
terminal. Aucune clé USB n'est nécessaire.

| | Garder mes données (`sudo auxi reset keep`) | Tout effacer (`sudo auxi reset erase`) |
|---|---|---|
| Comptes et mots de passe | gardés | effacés, un nouveau compte est créé |
| Fichiers personnels et réglages des applications (`/home`) | gardés | effacés |
| Applications Flatpak | gardées | effacées |
| Applications DEB, dépôts ajoutés | retirées | retirées |
| Réglages du système (`/etc`) | d'origine | d'origine |
| Langue, clavier, fuseau, Wi-Fi, Bluetooth | gardés | ceux de l'installation, Wi-Fi à refaire |
| Nom de l'ordinateur | gardé | gardé |
| Points de restauration | gardés, plus « Avant la réinitialisation » | effacés, un nouvel état d'origine est créé |
| Phrase de passe du disque chiffré | inchangée | inchangée |

## Comment ça marche

`/usr/libexec/auxinux/auxinux-reset` (paquet `auxi`) :

1. copie l'instantané « Installation initiale AuxiNuxOS » dans un sous-volume
   provisoire, à côté du système en cours ;
2. y installe les mises à jour, s'il y a Internet et 5 Go libres. En cas
   d'échec, il repart d'une copie neuve et les mises à jour seront proposées
   après le redémarrage.
   Dans tous les cas, les dossiers du système sont rendus à root (faille des
   ISO d'avant le 18 décembre 2026, que l'état d'origine peut encore porter) ;
3. y pose les comptes et les réglages gardés, ou crée le nouveau compte ;
4. génère le menu GRUB et vérifie que chaque noyau du menu existe ;
5. échange les sous-volumes par des renommages, défaits au premier échec.

Avant l'étape 5, rien de l'installation actuelle n'est modifié. Le changement
prend effet au redémarrage. L'ancien système n'est effacé qu'à la **première
ouverture de session** sur le nouveau, par le service
`auxinux-reset-finish`.

`grub-install` n'est jamais lancé : la partition EFI (ou le secteur de
démarrage) est partagée avec le système en cours, et une interruption rendrait
la machine inamorçable. Les modules de GRUB du système en cours, qui vont avec
le chargeur en place, sont recopiés dans le nouveau.

## Limites

- Il faut l'état d'origine posé par l'installation. S'il n'existe plus, ou si
  la racine n'est pas en BTRFS, il faut réinstaller avec l'ISO.
- `/home` doit être à son emplacement d'origine (sous-volume `@home`).
- « Garder mes données » retire les groupes et services installés depuis
  (Docker, serveur SSH…) et l'adhésion à un annuaire d'entreprise. Un shell
  absent du système d'origine (zsh, fish) redevient bash.
- « Tout effacer » ne réécrit pas le disque : avant de donner ou de vendre un
  ordinateur dont le disque n'est pas chiffré, un effacement sécurisé du disque
  reste préférable.
