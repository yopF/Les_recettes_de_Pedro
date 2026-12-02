//! Import d'une recette depuis une page web ou une vidéo.
//!
//! Trois niveaux, du plus fiable au plus approximatif :
//!
//! 1. les données structurées schema.org/Recipe (JSON-LD) que publient la plupart
//!    des sites de cuisine (Marmiton, 750g, blogs WordPress avec greffon recette…) ;
//! 2. à défaut, la lecture de la page elle-même : titres « Ingrédients »,
//!    « Préparation », listes et paragraphes (voir [`crate::heuristique`]) ;
//! 3. pour une vidéo YouTube, le titre, la chaîne et la description
//!    (voir [`recette_youtube`]).
//!
//! La photo du site n'est volontairement pas reprise : elle appartient à son
//! auteur. La source est toujours citée.

use serde_json::Value;

use crate::heuristique::{blocs_html, blocs_texte, extraire, Extrait};
use crate::texte::{duree_lisible, nettoyer};
use crate::{Etape, Ingredient, Recette, Source};

/// Construit une recette à partir du HTML d'une page.
///
/// Renvoie toujours une recette : si la page ne contient rien d'exploitable, on
/// obtient une fiche minimale (titre + source) marquée
/// [`Recette::import_incomplet`], pour ne jamais perdre un lien envoyé.
pub fn recette_depuis_html(html: &str, url: &str) -> Recette {
    let site = meta(html, "og:site_name");
    let json_ld: Vec<Value> = blocs_json_ld(html)
        .iter()
        .filter_map(|bloc| serde_json::from_str::<Value>(bloc).ok())
        .collect();
    let mut recette = json_ld
        .iter()
        .find_map(|v| trouver_recette(v).map(depuis_schema))
        .unwrap_or_default();

    // Pas de données de recette : on lit la page comme un humain.
    if recette.ingredients.is_empty() || recette.etapes.is_empty() {
        let x = extraire(&blocs_html(html));
        completer(&mut recette, x);
    }

    if recette.titre.trim().is_empty() {
        recette.titre = meta(html, "og:title")
            .or_else(|| balise_title(html))
            .unwrap_or_else(|| "Recette importée".to_string());
    }
    recette.import_incomplet = recette.ingredients.is_empty() || recette.etapes.is_empty();

    let source = recette.source.get_or_insert_with(Source::default);
    source.url = Some(url.to_string());
    if source.nom.is_none() {
        source.nom = site;
    }
    if source.auteur.is_none() {
        // Auteur de l'article (Article, BlogPosting…) quand il n'y a pas de Recipe.
        source.auteur = json_ld.iter().find_map(auteur_article);
    }
    recette
}

/// Complète une recette avec ce que l'extracteur de texte a trouvé.
fn completer(r: &mut Recette, x: Extrait) {
    if r.titre.trim().is_empty() {
        r.titre = x.titre.unwrap_or_default();
    }
    r.portions = r.portions.take().or(x.portions);
    r.preparation = r.preparation.take().or(x.preparation);
    r.cuisson = r.cuisson.take().or(x.cuisson);
    r.repos = r.repos.take().or(x.repos);
    if r.ingredients.is_empty() {
        r.ingredients = x.ingredients;
    }
    if r.etapes.is_empty() {
        r.etapes = x.etapes;
    }
}

fn auteur_article(v: &Value) -> Option<String> {
    match v {
        Value::Object(o) => {
            if let Some(a) = o.get("author").and_then(auteurs) {
                return Some(a);
            }
            o.get("@graph").and_then(auteur_article)
        }
        Value::Array(a) => a.iter().find_map(auteur_article),
        _ => None,
    }
}

/// Identifiant d'une vidéo YouTube (`watch?v=`, `youtu.be/`, `shorts/`, `embed/`, `live/`).
pub fn id_youtube(url: &str) -> Option<String> {
    let hote = crate::texte::domaine(url)?;
    let reste = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let chemin = reste.split_once('/').map(|(_, c)| c).unwrap_or("");
    let id = if hote == "youtu.be" {
        chemin.split(['?', '#', '/']).next()
    } else if hote.ends_with("youtube.com") || hote.ends_with("youtube-nocookie.com") {
        if let Some(q) = chemin.split_once('?').map(|(_, q)| q) {
            q.split('&').find_map(|p| p.strip_prefix("v="))
        } else {
            None
        }
        .or_else(|| {
            ["shorts/", "embed/", "live/", "v/"]
                .iter()
                .find_map(|p| chemin.strip_prefix(p))
                .and_then(|c| c.split(['?', '#', '/']).next())
        })
    } else {
        None
    }?;
    let id = id.split('#').next()?;
    (id.len() >= 6 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .then(|| id.to_string())
}

/// Recette à partir d'une vidéo YouTube : titre et chaîne (oEmbed), description
/// (API YouTube Data, si disponible). La vidéo est intégrée à la page du livre.
pub fn recette_youtube(
    id: &str,
    url: &str,
    titre: Option<String>,
    chaine: Option<String>,
    description: Option<&str>,
) -> Recette {
    let x = description.map(|d| extraire(&blocs_texte(d))).unwrap_or_default();
    let mut recette = Recette {
        titre: titre.unwrap_or_else(|| "Recette en vidéo".to_string()),
        video: Some(id.to_string()),
        source: Some(Source {
            url: Some(url.to_string()),
            nom: Some("YouTube".to_string()),
            auteur: chaine,
        }),
        ..Default::default()
    };
    completer(&mut recette, Extrait { titre: None, ..x });
    recette.import_incomplet = recette.ingredients.is_empty() || recette.etapes.is_empty();
    recette
}

/// Construit une fiche minimale quand la page n'a pas pu être téléchargée.
pub fn recette_inaccessible(url: &str) -> Recette {
    Recette {
        titre: "Recette importée".to_string(),
        source: Some(Source {
            url: Some(url.to_string()),
            ..Default::default()
        }),
        import_incomplet: true,
        ..Default::default()
    }
}

/// Contenu brut des balises `<script type="application/ld+json">`.
fn blocs_json_ld(html: &str) -> Vec<String> {
    let bas = html.to_ascii_lowercase(); // mêmes positions d'octets que `html`
    let mut blocs = Vec::new();
    let mut pos = 0;
    while let Some(i) = bas[pos..].find("<script") {
        let debut_balise = pos + i;
        let Some(fin_balise) = bas[debut_balise..].find('>').map(|f| debut_balise + f) else {
            break;
        };
        let Some(fin) = bas[fin_balise..].find("</script").map(|f| fin_balise + f) else {
            break;
        };
        if bas[debut_balise..fin_balise].contains("application/ld+json") {
            let contenu = html[fin_balise + 1..fin]
                .trim()
                .trim_start_matches("<!--")
                .trim_end_matches("-->")
                .trim_start_matches("//<![CDATA[")
                .trim_end_matches("//]]>")
                .trim();
            blocs.push(contenu.to_string());
        }
        pos = fin;
    }
    blocs
}

fn est_recette(v: &Value) -> bool {
    let est = |t: &Value| t.as_str().is_some_and(|s| s.ends_with("Recipe"));
    match v.get("@type") {
        Some(Value::Array(types)) => types.iter().any(est),
        Some(t) => est(t),
        None => false,
    }
}

/// Cherche récursivement un objet `Recipe` (y compris dans `@graph`, `mainEntity`, tableaux).
fn trouver_recette(v: &Value) -> Option<&Value> {
    match v {
        Value::Object(o) => {
            if est_recette(v) {
                return Some(v);
            }
            o.values().find_map(trouver_recette)
        }
        Value::Array(a) => a.iter().find_map(trouver_recette),
        _ => None,
    }
}

/// Valeur textuelle d'un champ schema.org (chaîne, nombre, objet `name`/`text`, tableau).
fn texte(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => nettoyer(s),
        Value::Number(n) => n.to_string(),
        Value::Object(o) => return ["name", "text", "@value"].iter().find_map(|k| o.get(*k).and_then(texte)),
        Value::Array(a) => return a.iter().find_map(texte),
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}

fn champ(r: &Value, nom: &str) -> Option<String> {
    r.get(nom).and_then(texte)
}

fn portions(v: &Value) -> Option<String> {
    let candidats: Vec<String> = match v {
        Value::Array(a) => a.iter().filter_map(texte).collect(),
        autre => texte(autre).into_iter().collect(),
    };
    let choix = candidats
        .iter()
        .find(|s| s.chars().any(char::is_alphabetic))
        .or(candidats.first())?
        .clone();
    Some(if choix.chars().all(|c| c.is_ascii_digit()) {
        format!("{choix} personnes")
    } else {
        choix
    })
}

fn auteurs(v: &Value) -> Option<String> {
    let noms: Vec<String> = match v {
        Value::Array(a) => a.iter().filter_map(texte).collect(),
        autre => texte(autre).into_iter().collect(),
    };
    (!noms.is_empty()).then(|| noms.join(", "))
}

fn pousser(etapes: &mut Vec<Etape>, partie: Option<&str>, texte: String) {
    if !texte.is_empty() {
        etapes.push(Etape {
            partie: partie.map(str::to_string),
            texte,
        })
    }
}

fn ajouter_instructions(v: &Value, partie: Option<&str>, etapes: &mut Vec<Etape>) {
    match v {
        Value::String(s) => {
            let morceaux: Vec<&str> = if s.contains("<li") {
                s.split("<li").collect()
            } else {
                s.split(['\n', '\r']).collect()
            };
            for m in morceaux {
                // `split("<li")` laisse le reste de la balise : ` class="x">texte`
                let m = if s.contains("<li") {
                    m.split_once('>').map(|(_, t)| t).unwrap_or("")
                } else {
                    m
                };
                pousser(etapes, partie, nettoyer(m));
            }
        }
        Value::Array(a) => {
            for item in a {
                ajouter_instructions(item, partie, etapes);
            }
        }
        Value::Object(o) => {
            let type_ = o.get("@type").and_then(Value::as_str).unwrap_or("");
            if let Some(elements) = o.get("itemListElement") {
                let nom = if type_.ends_with("HowToSection") {
                    o.get("name")
                        .and_then(texte)
                        .map(|n| n.trim_end_matches(':').trim().to_string())
                } else {
                    None
                };
                ajouter_instructions(elements, nom.as_deref().or(partie), etapes);
            } else if let Some(t) = o.get("text").and_then(texte).or_else(|| o.get("name").and_then(texte)) {
                pousser(etapes, partie, t);
            }
        }
        _ => {}
    }
}

/// Corrige les parenthèses produites par certains greffons WordPress :
/// `milk (, full fat)` → `milk (full fat)`, `((Note 2))` → `(Note 2)`.
fn nettoyer_ingredient(l: &str) -> String {
    let mut s = l.replace("(, ", "(").replace("( ", "(");
    if s.contains("((") {
        s = s.replace("((", "(").replace("))", ")");
    }
    s
}

fn depuis_schema(r: &Value) -> Recette {
    let ingredients = r
        .get("recipeIngredient")
        .or_else(|| r.get("ingredients"))
        .map(|v| match v {
            Value::Array(a) => a.iter().filter_map(texte).collect(),
            autre => texte(autre).into_iter().collect::<Vec<_>>(),
        })
        .unwrap_or_default()
        .into_iter()
        .map(|l| Ingredient::Ligne(nettoyer_ingredient(&l)))
        .collect();

    let mut etapes = Vec::new();
    if let Some(i) = r.get("recipeInstructions") {
        ajouter_instructions(i, None, &mut etapes);
    }
    // Une seule partie nommée n'apporte rien : on la retire.
    let mut parties: Vec<&Option<String>> = etapes.iter().map(|e| &e.partie).collect();
    parties.dedup();
    if parties.len() <= 1 {
        for e in &mut etapes {
            e.partie = None;
        }
    }

    let nom_site = r
        .get("publisher")
        .and_then(|p| p.get("name"))
        .and_then(texte);

    Recette {
        titre: champ(r, "name").unwrap_or_default(),
        portions: r.get("recipeYield").and_then(portions),
        preparation: champ(r, "prepTime").and_then(|d| duree_lisible(&d)),
        cuisson: champ(r, "cookTime").and_then(|d| duree_lisible(&d)),
        repos: None,
        image: None,
        video: None,
        introduction: None,
        ingredients,
        etapes,
        source: Some(Source {
            url: None,
            nom: nom_site,
            auteur: r.get("author").and_then(auteurs),
        }),
        import_incomplet: false,
    }
}

/// Valeur `content` d'une balise `<meta property|name="…">`.
fn meta(html: &str, nom: &str) -> Option<String> {
    let bas = html.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(i) = bas[pos..].find("<meta") {
        let debut = pos + i;
        let fin = bas[debut..].find('>').map(|f| debut + f)?;
        let balise = &html[debut..fin];
        let cle = attribut(balise, "property").or_else(|| attribut(balise, "name"));
        if cle.is_some_and(|c| c.eq_ignore_ascii_case(nom)) {
            if let Some(v) = attribut(balise, "content").map(|c| nettoyer(&c)).filter(|c| !c.is_empty()) {
                return Some(v);
            }
        }
        pos = fin;
    }
    None
}

fn attribut(balise: &str, nom: &str) -> Option<String> {
    let bas = balise.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(i) = bas[pos..].find(nom) {
        let debut = pos + i;
        pos = debut + nom.len();
        let precede_ok = debut == 0 || bas.as_bytes()[debut - 1].is_ascii_whitespace();
        let reste = balise[pos..].trim_start();
        let Some(reste) = reste.strip_prefix('=') else { continue };
        if !precede_ok {
            continue;
        }
        let reste = reste.trim_start();
        let guillemet = reste.chars().next()?;
        if guillemet == '"' || guillemet == '\'' {
            let v = &reste[1..];
            return v.find(guillemet).map(|f| v[..f].to_string());
        }
        return Some(reste.split_whitespace().next().unwrap_or("").trim_end_matches('/').to_string());
    }
    None
}

fn balise_title(html: &str) -> Option<String> {
    let bas = html.to_ascii_lowercase();
    let debut = bas.find("<title")?;
    let debut = debut + bas[debut..].find('>')? + 1;
    let fin = debut + bas[debut..].find("</title")?;
    let t = nettoyer(&html[debut..fin]);
    (!t.is_empty()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head>
<title>Financiers - Ma Cuisine</title>
<meta property="og:site_name" content="Ma Cuisine">
<script type="application/ld+json">{"@context":"https://schema.org","@graph":[
 {"@type":"WebSite","name":"Ma Cuisine"},
 {"@type":["Recipe"],"name":"Financiers aux amandes","author":{"@type":"Person","name":"Julie"},
  "recipeYield":["12","12 financiers"],"prepTime":"PT15M","cookTime":"PT15M",
  "recipeIngredient":["100 g de poudre d&#039;amandes","4 blancs d'œufs","1 l lait (, entier) ((Note 1))"],
  "recipeInstructions":[
    {"@type":"HowToSection","name":"Pâte","itemListElement":[
       {"@type":"HowToStep","text":"<p>Mélanger les poudres.</p>"},
       {"@type":"HowToStep","text":"Ajouter les blancs."}]},
    {"@type":"HowToSection","name":"Cuisson :","itemListElement":[
       {"@type":"HowToStep","text":"Cuire 15 min à 180 °C."}]}
  ]}
]}</script></head><body></body></html>"#;

    #[test]
    fn import_json_ld() {
        let r = recette_depuis_html(PAGE, "https://exemple.fr/financiers");
        assert_eq!(r.titre, "Financiers aux amandes");
        assert_eq!(r.portions.as_deref(), Some("12 financiers"));
        assert_eq!(r.preparation.as_deref(), Some("15 min"));
        assert_eq!(r.ingredients[0], Ingredient::Ligne("100 g de poudre d'amandes".into()));
        assert_eq!(r.ingredients[2], Ingredient::Ligne("1 l lait (entier) (Note 1)".into()));
        assert_eq!(r.etapes.len(), 3);
        assert_eq!(r.etapes[0].partie.as_deref(), Some("Pâte"));
        assert_eq!(r.etapes[0].texte, "Mélanger les poudres.");
        assert_eq!(r.etapes[2].partie.as_deref(), Some("Cuisson"));
        assert!(!r.import_incomplet);
        let md = r.to_markdown();
        assert!(md.contains("**Source :** [Ma Cuisine](https://exemple.fr/financiers) — recette de Julie"), "{md}");
    }

    #[test]
    fn instructions_en_texte() {
        let page = r#"<script type='application/ld+json'>{"@type":"Recipe","name":"Pain","recipeInstructions":"Mélanger.\nCuire."}</script>"#;
        let r = recette_depuis_html(page, "https://www.blog.fr/pain");
        assert_eq!(r.etapes.iter().map(|e| e.texte.as_str()).collect::<Vec<_>>(), ["Mélanger.", "Cuire."]);
        assert!(r.to_markdown().contains("**Source :** [blog.fr](https://www.blog.fr/pain)"));
    }

    #[test]
    fn page_texte_libre() {
        let page = r#"<html><head><meta property="og:site_name" content="Villages">
<script type="application/ld+json">{"@graph":[{"@type":"Article","author":{"name":"Chantille"}}]}</script></head>
<body><h1>Blanquette</h1><h2>Ingrédients (4 personnes)</h2><ul><li>800 g de veau</li></ul>
<h2>Préparation</h2><p>Cuire la viande doucement 1 h 30.</p></body></html>"#;
        let r = recette_depuis_html(page, "https://villages.fr/blanquette");
        assert_eq!(r.titre, "Blanquette");
        assert_eq!(r.portions.as_deref(), Some("4 personnes"));
        assert_eq!(r.ingredients, vec![Ingredient::Ligne("800 g de veau".into())]);
        assert_eq!(r.etapes.len(), 1);
        assert!(!r.import_incomplet);
        assert!(r.to_markdown().contains("**Source :** [Villages](https://villages.fr/blanquette) — recette de Chantille"));
    }

    #[test]
    fn identifiants_youtube() {
        for u in [
            "https://www.youtube.com/watch?v=4qof41d2qxE",
            "https://m.youtube.com/watch?feature=share&v=4qof41d2qxE&t=10",
            "https://youtu.be/4qof41d2qxE?si=abc",
            "https://www.youtube.com/shorts/4qof41d2qxE",
        ] {
            assert_eq!(id_youtube(u).as_deref(), Some("4qof41d2qxE"), "{u}");
        }
        assert_eq!(id_youtube("https://www.marmiton.org/recettes/x.aspx"), None);
    }

    #[test]
    fn video_sans_description() {
        let r = recette_youtube("4qof41d2qxE", "https://youtu.be/4qof41d2qxE", Some("Le flan".into()), Some("Norbert Tarayre".into()), None);
        let md = r.to_markdown();
        assert!(r.import_incomplet);
        assert!(md.contains("youtube-nocookie.com/embed/4qof41d2qxE"));
        assert!(md.contains("**Source :** [YouTube](https://youtu.be/4qof41d2qxE) — recette de Norbert Tarayre"));
        assert!(md.contains("La recette est expliquée dans la vidéo"));
    }

    #[test]
    fn page_sans_donnees() {
        let page = r#"<html><head><meta name="og:title" content="Gâteau &amp; co"></head></html>"#;
        let r = recette_depuis_html(page, "https://x.fr/g");
        assert_eq!(r.titre, "Gâteau & co");
        assert!(r.import_incomplet);
        assert!(r.to_markdown().contains("Import automatique incomplet"));
    }
}
