//! `recettes` : outil en ligne de commande du livre.
//!
//! ```text
//! recettes summary                       Régénère src/SUMMARY.md
//! recettes import <URL> -c <catégorie>   Importe une recette depuis un lien
//!          [--note "mon avis"]
//! recettes file                          Traite les liens déposés dans a_importer/
//!
//! Options communes :
//!   --livre <dossier>    dossier du livre mdBook (défaut : Les_recettes_de_Pedro)
//!   --file <dossier>     file d'attente des liens (défaut : a_importer)
//! ```

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use recette_core::import::{id_youtube, recette_depuis_html, recette_inaccessible, recette_youtube};
use recette_core::sommaire::{self, Categorie, Chapitre};
use recette_core::texte::slug;
use recette_core::Recette;
use serde::Deserialize;

type Resultat<T> = Result<T, Box<dyn Error>>;

/// Une demande d'import déposée dans la file (fichier JSON).
#[derive(Debug, Deserialize)]
struct Demande {
    url: String,
    categorie: String,
    #[serde(default)]
    note: Option<String>,
}

struct Options {
    livre: PathBuf,
    file: PathBuf,
    categorie: Option<String>,
    note: Option<String>,
    positionnels: Vec<String>,
}

fn options(args: &[String]) -> Resultat<Options> {
    let mut o = Options {
        livre: PathBuf::from("Les_recettes_de_Pedro"),
        file: PathBuf::from("a_importer"),
        categorie: None,
        note: None,
        positionnels: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut valeur = || it.next().cloned().ok_or_else(|| format!("valeur manquante après {a}"));
        match a.as_str() {
            "--livre" => o.livre = PathBuf::from(valeur()?),
            "--file" => o.file = PathBuf::from(valeur()?),
            "-c" | "--categorie" => o.categorie = Some(valeur()?),
            "--note" => o.note = Some(valeur()?),
            _ => o.positionnels.push(a.clone()),
        }
    }
    Ok(o)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match executer(&args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("erreur : {e}");
            1
        }
    };
    std::process::exit(code);
}

fn executer(args: &[String]) -> Resultat<()> {
    let Some((commande, reste)) = args.split_first() else {
        println!("{}", AIDE);
        return Ok(());
    };
    let o = options(reste)?;
    match commande.as_str() {
        "summary" | "sommaire" => {
            ecrire_sommaire(&o.livre)?;
            println!("Sommaire mis à jour.");
        }
        "import" => {
            let url = o.positionnels.first().ok_or("indique l'URL de la recette")?;
            let categorie = o.categorie.as_deref().ok_or("indique la catégorie avec -c <dossier>")?;
            let chemin = importer(&o.livre, url, categorie, o.note.as_deref())?;
            ecrire_sommaire(&o.livre)?;
            println!("Recette ajoutée : {}", chemin.display());
        }
        "file" | "queue" => traiter_file(&o)?,
        "aide" | "help" | "--help" | "-h" => println!("{}", AIDE),
        autre => return Err(format!("commande inconnue : {autre}\n\n{AIDE}").into()),
    }
    Ok(())
}

const AIDE: &str = "recettes summary                      Régénère src/SUMMARY.md
recettes import <URL> -c <catégorie>  Importe une recette depuis un lien [--note \"avis\"]
recettes file                         Traite les liens déposés dans a_importer/
Options : --livre <dossier> (Les_recettes_de_Pedro), --file <dossier> (a_importer)";

fn src(livre: &Path) -> PathBuf {
    livre.join("src")
}

/// Parcourt `src/` et réécrit `SUMMARY.md`.
fn ecrire_sommaire(livre: &Path) -> Resultat<()> {
    let src = src(livre);
    let titre_fichier = |chemin: &Path| -> Option<String> {
        fs::read_to_string(chemin).ok().as_deref().and_then(sommaire::titre_markdown)
    };

    let accueil = src.join("README.md");
    let accueil = accueil.exists().then(|| Chapitre {
        titre: titre_fichier(&accueil).unwrap_or_else(|| "Accueil".into()),
        chemin: "README.md".into(),
    });

    let mut categories = Vec::new();
    let mut dossiers: Vec<_> = fs::read_dir(&src)?
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .collect();
    dossiers.sort_by_key(|e| e.file_name());
    for d in dossiers {
        let dossier = d.file_name().to_string_lossy().to_string();
        if dossier.starts_with('.') {
            continue;
        }
        let mut recettes = Vec::new();
        for f in fs::read_dir(d.path())?.filter_map(Result::ok) {
            let nom = f.file_name().to_string_lossy().to_string();
            if !nom.ends_with(".md") || nom.eq_ignore_ascii_case("README.md") {
                continue;
            }
            recettes.push(Chapitre {
                titre: titre_fichier(&f.path()).unwrap_or_else(|| nom.trim_end_matches(".md").to_string()),
                chemin: format!("{dossier}/{nom}"),
            });
        }
        let readme = d.path().join("README.md");
        if !readme.exists() {
            fs::write(&readme, format!("# {}\n", majuscule(&dossier)))?;
        }
        categories.push(Categorie {
            titre: titre_fichier(&readme).unwrap_or_else(|| majuscule(&dossier)),
            dossier,
            recettes,
        });
    }

    fs::write(src.join("SUMMARY.md"), sommaire::generer(accueil.as_ref(), &categories))?;
    Ok(())
}

fn majuscule(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .user_agent(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/131.0 Safari/537.36",
        )
        .build()
}

fn telecharger(url: &str) -> Resultat<String> {
    let reponse = agent()
        .get(url)
        .set("Accept", "text/html,application/xhtml+xml")
        .set("Accept-Language", "fr-FR,fr;q=0.9,en;q=0.5")
        .call()?;
    Ok(reponse.into_string()?)
}

/// Télécharge, convertit et enregistre une recette. Renvoie le chemin du fichier créé.
fn importer(livre: &Path, url: &str, categorie: &str, note: Option<&str>) -> Resultat<PathBuf> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("lien invalide : {url}").into());
    }
    let mut recette = if let Some(id) = id_youtube(url) {
        importer_youtube(&id, url)
    } else {
        match telecharger(url) {
            Ok(html) => recette_depuis_html(&html, url),
            Err(e) => {
                eprintln!("avertissement : téléchargement impossible ({e}), fiche minimale créée");
                recette_inaccessible(url)
            }
        }
    };
    if recette.import_incomplet {
        eprintln!("avertissement : {url} : ingrédients ou étapes introuvables, fiche à compléter");
    }
    recette.introduction = note.map(str::trim).filter(|n| !n.is_empty()).map(String::from);
    // Un lien renvoyé remplace la fiche incomplète créée lors d'un essai précédent.
    if let Some(ancienne) = fiche_incomplete(livre, url) {
        println!("Remplace la fiche incomplète {}", ancienne.display());
        fs::remove_file(ancienne)?;
    }
    enregistrer(livre, &slug(categorie), &recette)
}

fn json(url: &str, params: &[(&str, &str)]) -> Resultat<serde_json::Value> {
    let mut requete = agent().get(url);
    for (k, v) in params {
        requete = requete.query(k, v);
    }
    Ok(serde_json::from_str(&requete.call()?.into_string()?)?)
}

/// Vidéo YouTube : titre et chaîne via oEmbed (public), description via l'API
/// YouTube Data si la variable `YOUTUBE_API_KEY` est définie.
fn importer_youtube(id: &str, url: &str) -> Recette {
    let page = format!("https://www.youtube.com/watch?v={id}");
    let (mut titre, mut chaine, mut description) = (None, None, None);

    if let Ok(cle) = std::env::var("YOUTUBE_API_KEY") {
        if !cle.trim().is_empty() {
            match json(
                "https://www.googleapis.com/youtube/v3/videos",
                &[("part", "snippet"), ("id", id), ("key", cle.trim())],
            ) {
                Ok(v) => {
                    let sn = &v["items"][0]["snippet"];
                    titre = sn["title"].as_str().map(String::from);
                    chaine = sn["channelTitle"].as_str().map(String::from);
                    description = sn["description"].as_str().map(String::from);
                }
                Err(e) => eprintln!("avertissement : API YouTube Data : {e}"),
            }
        }
    } else {
        eprintln!("info : YOUTUBE_API_KEY absente, description de la vidéo non lue");
    }
    if titre.is_none() || chaine.is_none() {
        match json("https://www.youtube.com/oembed", &[("url", &page), ("format", "json")]) {
            Ok(v) => {
                titre = titre.or_else(|| v["title"].as_str().map(String::from));
                chaine = chaine.or_else(|| v["author_name"].as_str().map(String::from));
            }
            Err(e) => eprintln!("avertissement : oEmbed YouTube : {e}"),
        }
    }
    recette_youtube(id, url, titre, chaine, description.as_deref())
}

/// Fiche déjà importée depuis ce lien et restée incomplète.
fn fiche_incomplete(livre: &Path, url: &str) -> Option<PathBuf> {
    let motif = format!("]({url})");
    for dossier in fs::read_dir(src(livre)).ok()?.filter_map(Result::ok) {
        let Ok(fichiers) = fs::read_dir(dossier.path()) else { continue };
        for f in fichiers.filter_map(Result::ok) {
            let p = f.path();
            if p.extension().is_some_and(|x| x == "md") {
                if let Ok(md) = fs::read_to_string(&p) {
                    if md.contains(&motif) && md.contains("⚠️") {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn enregistrer(livre: &Path, categorie: &str, recette: &Recette) -> Resultat<PathBuf> {
    let dossier = src(livre).join(categorie);
    fs::create_dir_all(&dossier)?;
    let base = slug(&recette.titre);
    let mut chemin = dossier.join(format!("{base}.md"));
    let mut n = 2;
    while chemin.exists() {
        chemin = dossier.join(format!("{base}-{n}.md"));
        n += 1;
    }
    fs::write(&chemin, recette.to_markdown())?;
    Ok(chemin)
}

/// Traite chaque demande `a_importer/*.json`, puis la supprime.
fn traiter_file(o: &Options) -> Resultat<()> {
    if !o.file.exists() {
        println!("Aucun lien en attente.");
        return Ok(());
    }
    let mut demandes: Vec<PathBuf> = fs::read_dir(&o.file)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    demandes.sort();
    if demandes.is_empty() {
        println!("Aucun lien en attente.");
        return Ok(());
    }
    for chemin in demandes {
        let lu = fs::read_to_string(&chemin)?;
        match serde_json::from_str::<Demande>(&lu) {
            Ok(d) => match importer(&o.livre, d.url.trim(), &d.categorie, d.note.as_deref()) {
                Ok(fichier) => {
                    println!("Importé : {} → {}", d.url, fichier.display());
                    fs::remove_file(&chemin)?;
                }
                Err(e) => eprintln!("Ignoré {} : {e}", chemin.display()),
            },
            Err(e) => eprintln!("Demande illisible {} : {e}", chemin.display()),
        }
    }
    ecrire_sommaire(&o.livre)?;
    Ok(())
}
