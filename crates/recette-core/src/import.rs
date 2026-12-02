//! Import d'une recette depuis une page web.
//!
//! La grande majorité des sites de cuisine (Marmiton, 750g, Journal des Femmes,
//! Cuisine AZ, blogs WordPress…) décrivent leurs recettes avec les données
//! structurées schema.org/Recipe en JSON-LD, pour Google. On lit ces données :
//! aucune heuristique fragile sur la mise en page, et aucun service externe.
//!
//! La photo du site n'est volontairement pas reprise : elle appartient à son
//! auteur. La source est toujours citée.

use serde_json::Value;

use crate::texte::{duree_lisible, nettoyer};
use crate::{Etape, Ingredient, Recette, Source};

/// Construit une recette à partir du HTML d'une page.
///
/// Renvoie toujours une recette : si la page ne contient pas de données
/// exploitables, on obtient une fiche minimale (titre + source) marquée
/// [`Recette::import_incomplet`], pour ne jamais perdre un lien envoyé.
pub fn recette_depuis_html(html: &str, url: &str) -> Recette {
    let site = meta(html, "og:site_name");
    let mut recette = blocs_json_ld(html)
        .iter()
        .filter_map(|bloc| serde_json::from_str::<Value>(bloc).ok())
        .find_map(|v| trouver_recette(&v).map(depuis_schema))
        .unwrap_or_default();

    if recette.titre.trim().is_empty() {
        recette.titre = meta(html, "og:title")
            .or_else(|| balise_title(html))
            .unwrap_or_else(|| "Recette importée".to_string());
    }
    if recette.ingredients.is_empty() && recette.etapes.is_empty() {
        recette.import_incomplet = true;
    }
    let source = recette.source.get_or_insert_with(Source::default);
    source.url = Some(url.to_string());
    if source.nom.is_none() {
        source.nom = site;
    }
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
    fn page_sans_donnees() {
        let page = r#"<html><head><meta name="og:title" content="Gâteau &amp; co"></head></html>"#;
        let r = recette_depuis_html(page, "https://x.fr/g");
        assert_eq!(r.titre, "Gâteau & co");
        assert!(r.import_incomplet);
        assert!(r.to_markdown().contains("Import automatique incomplet"));
    }
}
