//! Application de saisie du livre « Les recettes de Pedro ».
//!
//! - « Nouvelle recette » : saisie complète, avec photo → commit direct dans le livre ;
//! - « Ajouter un lien » : dépose le lien dans `a_importer/` ; GitHub Actions
//!   l'importe (données schema.org), cite la source et republie le livre ;
//! - « Réglages » : dépôt et jeton GitHub, conservés sur l'appareil.
//!
//! Installée sur Android, l'application apparaît dans le menu « Partager » :
//! partager une page de recette depuis le navigateur ouvre directement « Ajouter un lien ».

mod github;
mod photo;

use github::{Client, Contenu, Fichier, Reglages};
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use leptos::task::spawn_local;
use recette_core::sommaire::categories_depuis_sommaire;
use recette_core::texte::{domaine, slug};
use recette_core::{etapes_depuis_texte, ingredients_depuis_texte, Recette, Source};
use serde_json::json;
use web_sys::HtmlInputElement;

const CLE_REGLAGES: &str = "recettes.reglages";
const LIVRE: &str = "Les_recettes_de_Pedro";
const FILE_IMPORT: &str = "a_importer";

type Categories = RwSignal<Vec<(String, String)>>;

#[derive(Clone, Copy, PartialEq)]
enum Onglet {
    Saisie,
    Lien,
    Reglages,
}

/// État d'un envoi, affiché sous le formulaire.
#[derive(Clone, PartialEq)]
enum Etat {
    Repos,
    EnCours(String),
    Reussi(String, String),
    Erreur(String),
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

fn optionnel(s: String) -> Option<String> {
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Lien reçu via le menu « Partager » d'Android (paramètres `url`, `text` ou `title`).
fn lien_partage() -> Option<String> {
    let recherche = web_sys::window()?.location().search().ok()?;
    let params = web_sys::UrlSearchParams::new_with_str(&recherche).ok()?;
    ["url", "text", "title"]
        .iter()
        .filter_map(|k| params.get(k))
        .find_map(|v| {
            v.split_whitespace()
                .find(|m| m.starts_with("http://") || m.starts_with("https://"))
                .map(String::from)
        })
}

fn charger_categories(reglages: RwSignal<Reglages>, categories: Categories) {
    let client = Client::new(&reglages.get_untracked());
    spawn_local(async move {
        if let Ok(sommaire) = client
            .lire_fichier(&format!("{LIVRE}/src/SUMMARY.md"))
            .await
        {
            categories.set(categories_depuis_sommaire(&sommaire));
        }
    });
}

#[component]
fn App() -> impl IntoView {
    let reglages = RwSignal::new(LocalStorage::get::<Reglages>(CLE_REGLAGES).unwrap_or_default());
    let categories: Categories = RwSignal::new(Vec::new());
    let partage = lien_partage();
    let onglet = RwSignal::new(if reglages.get_untracked().jeton.is_empty() {
        Onglet::Reglages
    } else if partage.is_some() {
        Onglet::Lien
    } else {
        Onglet::Saisie
    });
    charger_categories(reglages, categories);

    let bouton = move |o: Onglet, libelle: &'static str| {
        view! {
            <button class:actif=move || onglet.get() == o on:click=move |_| onglet.set(o)>
                {libelle}
            </button>
        }
    };

    view! {
        <header>
            <h1>"Les recettes de Pedro"</h1>
            <nav>
                {bouton(Onglet::Saisie, "Nouvelle recette")}
                {bouton(Onglet::Lien, "Ajouter un lien")}
                {bouton(Onglet::Reglages, "Réglages")}
            </nav>
        </header>
        <main>
            // Les trois vues restent montées : changer d'onglet ne perd pas la saisie.
            <section class:cache=move || onglet.get() != Onglet::Saisie>
                <Saisie reglages=reglages categories=categories />
            </section>
            <section class:cache=move || onglet.get() != Onglet::Lien>
                <Lien reglages=reglages categories=categories initial=partage.unwrap_or_default() />
            </section>
            <section class:cache=move || onglet.get() != Onglet::Reglages>
                <ReglagesVue reglages=reglages categories=categories />
            </section>
        </main>
        <footer>
            <a href="../">"📖 Ouvrir le livre"</a>
        </footer>
    }
}

#[component]
fn Champ(
    libelle: &'static str,
    valeur: RwSignal<String>,
    #[prop(optional)] indication: &'static str,
    #[prop(optional)] type_: &'static str,
) -> impl IntoView {
    let type_ = if type_.is_empty() { "text" } else { type_ };
    view! {
        <label>
            <span>{libelle}</span>
            <input
                type=type_
                placeholder=indication
                prop:value=move || valeur.get()
                on:input=move |ev| valeur.set(event_target_value(&ev))
            />
        </label>
    }
}

#[component]
fn Zone(
    libelle: &'static str,
    valeur: RwSignal<String>,
    #[prop(optional)] aide: &'static str,
    #[prop(optional)] indication: &'static str,
) -> impl IntoView {
    view! {
        <label>
            <span>{libelle}</span>
            <textarea
                rows="6"
                placeholder=indication
                prop:value=move || valeur.get()
                on:input=move |ev| valeur.set(event_target_value(&ev))
            ></textarea>
            <small>{aide}</small>
        </label>
    }
}

#[component]
fn ChoixCategorie(categories: Categories, valeur: RwSignal<String>) -> impl IntoView {
    view! {
        <label>
            <span>"Catégorie"</span>
            <select on:change=move |ev| valeur.set(event_target_value(&ev))>
                <option value="" selected=move || valeur.get().is_empty()>"— choisir —"</option>
                {move || {
                    categories
                        .get()
                        .into_iter()
                        .map(|(titre, dossier)| {
                            let d = dossier.clone();
                            view! {
                                <option value=dossier selected=move || valeur.get() == d>
                                    {titre}
                                </option>
                            }
                        })
                        .collect_view()
                }}
            </select>
        </label>
    }
}

#[component]
fn Message(etat: RwSignal<Etat>) -> impl IntoView {
    move || match etat.get() {
        Etat::Repos => None,
        Etat::EnCours(m) => Some(view! { <p class="message en-cours">{m}</p> }.into_any()),
        Etat::Erreur(m) => Some(view! { <p class="message erreur">{m}</p> }.into_any()),
        Etat::Reussi(m, url) => Some(
            view! {
                <p class="message reussi">
                    {m} " " <a href=url target="_blank" rel="noopener">"voir le commit"</a>
                </p>
            }
            .into_any(),
        ),
    }
}

/// Choisit un nom de fichier libre : `financier`, sinon `financier-2`, etc.
fn nom_libre(base: &str, existants: &[String]) -> String {
    let pris = |nom: &str| {
        existants
            .iter()
            .any(|e| e == &format!("{nom}.md") || e == &format!("{nom}.jpg"))
    };
    if !pris(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|n| !pris(n))
        .unwrap_or_default()
}

/// Écrit la recette (et sa photo) dans le dossier de sa catégorie, en un seul commit.
/// Renvoie le titre publié et l'URL du commit.
async fn envoyer_recette(
    client: &Client,
    categorie: &str,
    mut recette: Recette,
    photo_b64: Option<String>,
) -> Result<(String, String), String> {
    let dossier = format!("{LIVRE}/src/{categorie}");
    let existants = client.lister(&dossier).await?;
    let base = nom_libre(&slug(&recette.titre), &existants);
    let mut fichiers = Vec::new();
    if let Some(b64) = photo_b64 {
        let nom = format!("{base}.jpg");
        recette.image = Some(nom.clone());
        fichiers.push(Fichier {
            chemin: format!("{dossier}/{nom}"),
            contenu: Contenu::Base64(b64),
        });
    } else {
        recette.image = None;
    }
    fichiers.push(Fichier {
        chemin: format!("{dossier}/{base}.md"),
        contenu: Contenu::Texte(recette.to_markdown()),
    });
    let url = client
        .commit(&format!("Recette : {}", recette.titre), &fichiers)
        .await?;
    Ok((recette.titre, url))
}

#[component]
fn Saisie(reglages: RwSignal<Reglages>, categories: Categories) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let categorie = RwSignal::new(String::new());
    let portions = RwSignal::new(String::new());
    let preparation = RwSignal::new(String::new());
    let repos = RwSignal::new(String::new());
    let cuisson = RwSignal::new(String::new());
    let introduction = RwSignal::new(String::new());
    let ingredients = RwSignal::new(String::new());
    let etapes = RwSignal::new(String::new());
    let source_nom = RwSignal::new(String::new());
    let source_url = RwSignal::new(String::new());
    let photo = RwSignal::new(None::<String>);
    let etat = RwSignal::new(Etat::Repos);

    let construire = move || {
        let source = Source {
            url: optionnel(source_url.get()),
            nom: optionnel(source_nom.get()),
            auteur: None,
        };
        Recette {
            titre: titre.get().trim().to_string(),
            portions: optionnel(portions.get()),
            preparation: optionnel(preparation.get()),
            repos: optionnel(repos.get()),
            cuisson: optionnel(cuisson.get()),
            image: photo.get().map(|_| format!("{}.jpg", slug(&titre.get()))),
            video: None,
            introduction: optionnel(introduction.get()),
            ingredients: ingredients_depuis_texte(&ingredients.get()),
            etapes: etapes_depuis_texte(&etapes.get()),
            source: (source.url.is_some() || source.nom.is_some()).then_some(source),
            import_incomplet: false,
        }
    };

    let vider = move || {
        for s in [
            titre, portions, preparation, repos, cuisson, introduction, ingredients, etapes,
            source_nom, source_url,
        ] {
            s.set(String::new());
        }
        photo.set(None);
    };

    let choisir_photo = move |ev: leptos::ev::Event| {
        let input: HtmlInputElement = event_target(&ev);
        if let Some(fichier) = input.files().and_then(|l| l.get(0)) {
            etat.set(Etat::EnCours("Préparation de la photo…".into()));
            spawn_local(async move {
                match photo::reduire(&fichier, 1400).await {
                    Ok(b64) => {
                        photo.set(Some(b64));
                        etat.set(Etat::Repos);
                    }
                    Err(e) => etat.set(Etat::Erreur(e)),
                }
            });
        }
    };

    let publier = move |_| {
        let recette = construire();
        let cat = categorie.get_untracked();
        if recette.titre.is_empty() {
            etat.set(Etat::Erreur("Le titre est obligatoire.".into()));
            return;
        }
        if cat.is_empty() {
            etat.set(Etat::Erreur("Choisis une catégorie.".into()));
            return;
        }
        if recette.ingredients.is_empty() || recette.etapes.is_empty() {
            etat.set(Etat::Erreur("Il faut au moins un ingrédient et une étape.".into()));
            return;
        }
        let client = Client::new(&reglages.get_untracked());
        let photo_b64 = photo.get_untracked();
        etat.set(Etat::EnCours("Envoi vers le dépôt…".into()));
        spawn_local(async move {
            match envoyer_recette(&client, &cat, recette, photo_b64).await {
                Ok((titre_publie, url)) => {
                    etat.set(Etat::Reussi(
                        format!("« {titre_publie} » est publiée. Le livre sera à jour d'ici 2 à 3 minutes."),
                        url,
                    ));
                    vider();
                }
                Err(e) => etat.set(Etat::Erreur(e)),
            }
        });
    };

    view! {
        <form on:submit=|ev| ev.prevent_default()>
            <Champ libelle="Titre" valeur=titre indication="Financiers" />
            <ChoixCategorie categories=categories valeur=categorie />
            <div class="ligne">
                <Champ libelle="Pour" valeur=portions indication="4 personnes" />
                <Champ libelle="Préparation" valeur=preparation indication="20 min" />
            </div>
            <div class="ligne">
                <Champ libelle="Repos" valeur=repos indication="1 nuit" />
                <Champ libelle="Cuisson" valeur=cuisson indication="15 min" />
            </div>
            <label>
                <span>"Photo"</span>
                <input type="file" accept="image/*" on:change=choisir_photo />
            </label>
            {move || {
                photo
                    .get()
                    .map(|b64| {
                        view! {
                            <div class="apercu-photo">
                                <img src=format!("data:image/jpeg;base64,{b64}") alt="Photo de la recette" />
                                <button type="button" on:click=move |_| photo.set(None)>"Retirer"</button>
                            </div>
                        }
                    })
            }}
            <Zone
                libelle="Ingrédients"
                valeur=ingredients
                aide="Un ingrédient par ligne. Une ligne finissant par « : » crée un groupe (« Pâte sucrée : »)."
                indication="100 g de poudre d'amandes\n4 blancs d'œufs"
            />
            <Zone
                libelle="Étapes"
                valeur=etapes
                aide="Une étape par ligne. Une ligne commençant par « # » ouvre une partie (« # Appareil à flan »)."
                indication="Préchauffer le four à 180 °C.\nMélanger les poudres."
            />
            <Zone
                libelle="Mot d'introduction, astuces"
                valeur=introduction
                indication="Parfait pour écouler les blancs d'œufs…"
            />
            <div class="ligne">
                <Champ libelle="Source (nom)" valeur=source_nom indication="Mamie, livre, chef…" />
                <Champ libelle="Source (lien)" valeur=source_url indication="https://…" type_="url" />
            </div>
            <details>
                <summary>"Aperçu du Markdown"</summary>
                <pre>{move || construire().to_markdown()}</pre>
            </details>
            <button
                class="principal"
                type="button"
                disabled=move || matches!(etat.get(), Etat::EnCours(_))
                on:click=publier
            >
                "Publier dans le livre"
            </button>
            <Message etat=etat />
        </form>
    }
}

#[component]
fn Lien(reglages: RwSignal<Reglages>, categories: Categories, initial: String) -> impl IntoView {
    let url = RwSignal::new(initial);
    let categorie = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let etat = RwSignal::new(Etat::Repos);

    let envoyer = move |_| {
        let lien = url.get_untracked().trim().to_string();
        let cat = categorie.get_untracked();
        if !(lien.starts_with("http://") || lien.starts_with("https://")) {
            etat.set(Etat::Erreur("Colle un lien complet (https://…).".into()));
            return;
        }
        if cat.is_empty() {
            etat.set(Etat::Erreur("Choisis une catégorie.".into()));
            return;
        }
        let demande = json!({ "url": lien, "categorie": cat, "note": optionnel(note.get_untracked()) });
        let site = domaine(&lien).unwrap_or_default();
        let fichier = Fichier {
            chemin: format!("{FILE_IMPORT}/{}-{}.json", js_sys::Date::now() as u64, slug(&site)),
            contenu: Contenu::Texte(serde_json::to_string_pretty(&demande).unwrap_or_default() + "\n"),
        };
        let client = Client::new(&reglages.get_untracked());
        etat.set(Etat::EnCours("Envoi du lien…".into()));
        spawn_local(async move {
            match client.commit(&format!("Lien à importer : {lien}"), &[fichier]).await {
                Ok(commit) => {
                    etat.set(Etat::Reussi(
                        format!("Lien envoyé ({site}). La recette apparaîtra dans le livre d'ici 2 à 3 minutes, avec sa source."),
                        commit,
                    ));
                    url.set(String::new());
                    note.set(String::new());
                }
                Err(e) => etat.set(Etat::Erreur(e)),
            }
        });
    };

    view! {
        <form on:submit=|ev| ev.prevent_default()>
            <p class="aide">
                "Colle le lien d'une recette (Marmiton, 750g, un blog…). Elle sera convertie au format du livre, "
                "avec la source citée. Les photos du site ne sont pas reprises."
            </p>
            <Champ libelle="Lien de la recette" valeur=url indication="https://www.marmiton.org/recettes/…" type_="url" />
            <ChoixCategorie categories=categories valeur=categorie />
            <Zone libelle="Mon avis (facultatif)" valeur=note indication="Testée le 12/12, j'ai mis moins de sucre." />
            <button
                class="principal"
                type="button"
                disabled=move || matches!(etat.get(), Etat::EnCours(_))
                on:click=envoyer
            >
                "Ajouter au livre"
            </button>
            <Message etat=etat />
        </form>
    }
}

#[component]
fn ReglagesVue(reglages: RwSignal<Reglages>, categories: Categories) -> impl IntoView {
    let actuels = reglages.get_untracked();
    let proprietaire = RwSignal::new(actuels.proprietaire);
    let depot = RwSignal::new(actuels.depot);
    let branche = RwSignal::new(actuels.branche);
    let jeton = RwSignal::new(actuels.jeton);
    let etat = RwSignal::new(Etat::Repos);

    let enregistrer = move |_| {
        let r = Reglages {
            proprietaire: proprietaire.get_untracked().trim().into(),
            depot: depot.get_untracked().trim().into(),
            branche: branche.get_untracked().trim().into(),
            jeton: jeton.get_untracked().trim().into(),
        };
        if let Err(e) = LocalStorage::set(CLE_REGLAGES, &r) {
            etat.set(Etat::Erreur(format!("Enregistrement impossible : {e}")));
            return;
        }
        reglages.set(r.clone());
        charger_categories(reglages, categories);
        etat.set(Etat::EnCours("Vérification de l'accès…".into()));
        spawn_local(async move {
            match Client::new(&r).verifier().await {
                Ok(nom) => etat.set(Etat::Reussi(
                    format!("Connecté à {nom}, accès en écriture OK."),
                    format!("https://github.com/{nom}"),
                )),
                Err(e) => etat.set(Etat::Erreur(e)),
            }
        });
    };

    view! {
        <form on:submit=|ev| ev.prevent_default()>
            <p class="aide">
                "L'application écrit dans ton dépôt GitHub avec un jeton d'accès personnel "
                "(« fine-grained token » limité à ce dépôt, permission « Contents : Read and write »). "
                "Il reste enregistré sur cet appareil uniquement."
            </p>
            <Champ libelle="Propriétaire" valeur=proprietaire />
            <Champ libelle="Dépôt" valeur=depot />
            <Champ libelle="Branche" valeur=branche />
            <Champ libelle="Jeton GitHub" valeur=jeton type_="password" indication="github_pat_…" />
            <button class="principal" type="button" on:click=enregistrer>
                "Enregistrer et vérifier"
            </button>
            <Message etat=etat />
        </form>
    }
}
