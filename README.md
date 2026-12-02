# Les recettes de Pedro

Livre de recettes en Markdown, publié avec [mdBook](https://rust-lang.github.io/mdBook/) sur GitHub Pages, alimenté depuis le téléphone ou le PC. Tout est écrit en Rust.

- **Le livre :** https://yopf.github.io/Les_recettes_de_Pedro/
- **L'application de saisie :** https://yopf.github.io/Les_recettes_de_Pedro/app/

## Ajouter une recette

### Depuis le téléphone (ou n'importe quel navigateur)

Ouvre l'application, puis choisis un onglet :

- **Nouvelle recette** : titre, catégorie, temps, photo, ingrédients (un par ligne), étapes (une par ligne). La recette et sa photo (réduite automatiquement) partent dans un seul commit.
- **Ajouter un lien** : colle le lien d'une recette (Marmiton, 750g, un blog…) et ajoute éventuellement ton avis. GitHub Actions la convertit au format du livre et **cite la source** (site, auteur, lien). Les photos des sites ne sont pas reprises.

Sur Android, installe l'application avec « Ajouter à l'écran d'accueil ». Elle apparaît alors dans le menu **Partager** : depuis une page de recette, Partager → Recettes ouvre directement l'onglet « Ajouter un lien ».

Le livre est à jour 2 à 3 minutes après l'envoi.

Raccourcis de saisie :
- ingrédients : une ligne qui finit par `:` crée un groupe (`Pâte sucrée :`) ;
- étapes : une ligne qui commence par `#` ouvre une partie (`# Appareil à flan`).

### Depuis le PC

Écris ou modifie directement les fichiers Markdown dans `Les_recettes_de_Pedro/src/<catégorie>/`, puis pousse. Le sommaire se régénère tout seul.

En local :

```sh
cargo run -p recettes-cli -- import https://www.marmiton.org/recettes/… -c sucre --note "Mon avis"
cargo run -p recettes-cli -- summary      # régénère SUMMARY.md
mdbook serve Les_recettes_de_Pedro         # aperçu sur http://localhost:3000
```

Pour ajouter une catégorie, crée un dossier dans `src/` avec un `README.md` contenant son titre (`# Desserts glacés`).

## Mise en place (une seule fois)

1. **GitHub Pages** : *Settings → Pages → Build and deployment → Source : GitHub Actions*.
2. **Jeton pour l'application** : *Settings (de ton compte) → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token*
   - *Repository access* : uniquement `Les_recettes_de_Pedro` ;
   - *Permissions → Contents* : **Read and write** ;
   - colle le jeton dans l'onglet **Réglages** de l'application. Il reste sur l'appareil.

Pour qu'un ami puisse ajouter des recettes, invite-le comme collaborateur du dépôt : il crée son propre jeton de la même façon.

## Organisation du dépôt

```text
Les_recettes_de_Pedro/      le livre mdBook
  src/README.md             page d'accueil
  src/sucre/, src/sale/     une catégorie = un dossier (README.md = titre)
  src/SUMMARY.md            généré automatiquement, ne pas modifier
a_importer/                 liens en attente d'import (vidé par la CI)
crates/recette-core/        modèle de recette, rendu Markdown, sommaire, import schema.org
crates/recettes-cli/        commande `recettes` (summary, import, file)
app/                        application web Leptos (WebAssembly), installable (PWA)
.github/workflows/
  livre.yml                 sur main : import des liens, sommaire, publication Pages
  verification.yml          sur les autres branches : tests et constructions
```

## Comment marche l'import de liens

La plupart des sites de cuisine décrivent leurs recettes pour Google avec des données structurées [schema.org/Recipe](https://schema.org/Recipe). `recette-core` lit ces données (titre, portions, temps, ingrédients, étapes, auteur). Si une page n'en contient pas ou ne peut pas être téléchargée, une fiche minimale est quand même créée : titre, source et la mention « import incomplet ». Le lien n'est donc jamais perdu.
