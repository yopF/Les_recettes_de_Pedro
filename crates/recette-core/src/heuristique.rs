//! Extraction d'une recette rédigée en texte libre, sans données structurées.
//!
//! Beaucoup de blogs écrivent simplement :
//!
//! ```text
//! ## Ingrédients (4 personnes)      ← titre ou paragraphe en gras
//! **Pour la sauce**                 ← sous-groupe facultatif
//! - 40 g de beurre
//! ## Comment faire … ?              ← titre des étapes
//! ### 1️⃣ Cuisson de la viande       ← parties facultatives
//! paragraphes ou listes …
//! ## Mes conseils                   ← fin de la recette
//! ```
//!
//! On découpe la page en blocs (titres, paragraphes, éléments de liste), puis on
//! repère la section des ingrédients et celle des étapes. Le même extracteur sert
//! pour du texte brut, comme la description d'une vidéo.

use crate::texte::{cle_tri, nettoyer};
use crate::{Etape, Ingredient};

#[derive(Debug, Clone, PartialEq)]
pub enum Bloc {
    Titre(u8, String),
    Paragraphe(String),
    Element(String),
}

impl Bloc {
    fn texte(&self) -> &str {
        match self {
            Bloc::Titre(_, t) | Bloc::Paragraphe(t) | Bloc::Element(t) => t,
        }
    }
}

/// Ce que l'extracteur a trouvé.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Extrait {
    pub titre: Option<String>,
    pub portions: Option<String>,
    pub preparation: Option<String>,
    pub cuisson: Option<String>,
    pub repos: Option<String>,
    pub ingredients: Vec<Ingredient>,
    pub etapes: Vec<Etape>,
}

const IGNORES: [&str; 12] = [
    "script", "style", "noscript", "svg", "template", "iframe", "nav", "footer", "aside", "form",
    "button", "select",
];

/// Découpe du HTML en blocs de texte.
pub fn blocs_html(html: &str) -> Vec<Bloc> {
    let bas = html.to_ascii_lowercase();
    let mut blocs = Vec::new();
    let mut tampon = String::new();
    // Type du bloc en cours : None = texte hors bloc (ignoré), Some(0) = p, Some(1..=6) = h, Some(10) = li
    let mut en_cours: Option<u8> = None;
    let mut pos = 0;

    let fermer = |en_cours: &mut Option<u8>, tampon: &mut String, blocs: &mut Vec<Bloc>| {
        if let Some(k) = en_cours.take() {
            let lignes: Vec<String> = tampon
                .split('\n')
                .map(nettoyer)
                .filter(|l| !l.is_empty())
                .collect();
            if !lignes.is_empty() {
                blocs.push(match k {
                    1..=6 => Bloc::Titre(k, lignes.join(" ")),
                    10 => Bloc::Element(lignes.join(" ")),
                    _ => Bloc::Paragraphe(lignes.join("\n")),
                });
            }
        }
        tampon.clear();
    };

    while let Some(i) = bas[pos..].find('<') {
        let debut = pos + i;
        if en_cours.is_some() {
            tampon.push_str(&html[pos..debut]);
        }
        if bas[debut..].starts_with("<!--") {
            pos = bas[debut..].find("-->").map(|f| debut + f + 3).unwrap_or(bas.len());
            continue;
        }
        let Some(fin) = bas[debut..].find('>').map(|f| debut + f) else { break };
        let balise = &bas[debut + 1..fin];
        let fermante = balise.starts_with('/');
        let nom: String = balise
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        pos = fin + 1;

        if !fermante && IGNORES.contains(&nom.as_str()) && !balise.ends_with('/') {
            let fermeture = format!("</{nom}");
            pos = bas[pos..].find(&fermeture).map(|f| pos + f).unwrap_or(bas.len());
            continue;
        }
        let genre = match nom.as_str() {
            "p" | "dd" | "dt" | "blockquote" => Some(0),
            "li" => Some(10),
            "h1" => Some(1),
            "h2" => Some(2),
            "h3" => Some(3),
            "h4" => Some(4),
            "h5" => Some(5),
            "h6" => Some(6),
            _ => None,
        };
        match (genre, fermante) {
            (Some(g), false) => {
                fermer(&mut en_cours, &mut tampon, &mut blocs);
                en_cours = Some(g);
            }
            (Some(_), true) => fermer(&mut en_cours, &mut tampon, &mut blocs),
            (None, _) if nom == "br" => tampon.push('\n'),
            (None, _) if matches!(nom.as_str(), "ul" | "ol" | "div" | "section" | "article" | "table") => {
                fermer(&mut en_cours, &mut tampon, &mut blocs)
            }
            _ => {}
        }
    }
    fermer(&mut en_cours, &mut tampon, &mut blocs);
    blocs
}

/// Découpe du texte brut (description de vidéo…) en blocs.
pub fn blocs_texte(texte: &str) -> Vec<Bloc> {
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let puce = l
                .strip_prefix(['-', '•', '*', '–', '▪', '·', '✔', '✅'])
                .map(str::trim);
            match puce {
                Some(p) => Bloc::Element(p.to_string()),
                None if est_marqueur(l) || (l.ends_with(':') && l.chars().count() <= 60) => {
                    Bloc::Titre(2, l.trim_end_matches(':').trim().to_string())
                }
                None => Bloc::Paragraphe(l.to_string()),
            }
        })
        .collect()
}

fn contient(t: &str, mots: &[&str]) -> bool {
    let c = cle_tri(t);
    mots.iter().any(|m| c.contains(m))
}

const MOTS_INGREDIENTS: [&str; 1] = ["ingredient"];
const MOTS_ETAPES: [&str; 10] = [
    "preparation", "etape", "instruction", "comment faire", "comment preparer", "realisation",
    "methode", "deroulement", "la recette", "procede",
];
const MOTS_FIN: [&str; 19] = [
    "conseil", "astuce", "faq", "histoire", "commentaire", "autres recettes", "a lire aussi",
    "vous aimerez", "partagez", "newsletter", "recettes similaires", "a propos", "notes", "bon appetit",
    "abonne", "suivez", "instagram", "facebook", "http",
];

fn court(t: &str) -> bool {
    t.chars().count() <= 90
}

fn est_marqueur(t: &str) -> bool {
    court(t) && (contient(t, &MOTS_INGREDIENTS) || contient(t, &MOTS_ETAPES))
}

/// Un bloc qui peut servir de titre de section : vrai titre, ou paragraphe court.
fn niveau_titre(b: &Bloc) -> Option<u8> {
    match b {
        Bloc::Titre(n, _) => Some(*n),
        Bloc::Paragraphe(t) if court(t) && !t.contains('\n') => Some(7),
        _ => None,
    }
}

/// Retire la numérotation en tête : `1.`, `2)`, `3 -`, `1️⃣`, `Étape 4 :`.
fn sans_numero(t: &str) -> String {
    let mut s = t.trim();
    let c = cle_tri(s);
    if c.starts_with("etape") {
        s = s.char_indices().nth(5).map(|(i, _)| &s[i..]).unwrap_or("");
    }
    let s = s.trim_start_matches(|c: char| {
        c.is_ascii_digit() || c.is_whitespace() || ".):-–—°#".contains(c) || !(c.is_alphanumeric() || c.is_ascii_punctuation() || c == '«' || c == '“')
    });
    s.trim().to_string()
}

/// Valeur après `libellé :` dans une ligne courte, par ex. `Temps de cuisson : 1 h 30`.
fn valeur_apres(ligne: &str, mots: &[&str]) -> Option<String> {
    if !court(ligne) || !contient(ligne, mots) {
        return None;
    }
    let (_, v) = ligne.split_once(':')?;
    let v = v.trim().trim_end_matches('.').trim();
    (!v.is_empty()).then(|| v.to_string())
}

fn portions_dans(t: &str) -> Option<String> {
    let c = cle_tri(t);
    for (mot, rendu) in [("personne", "personnes"), ("portion", "portions"), ("parts", "parts")] {
        let Some(i) = c.find(mot) else { continue };
        let avant = &c[..i];
        let Some(n) = avant
            .split(|ch: char| !ch.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .last()
        else {
            continue;
        };
        let fin = avant.rfind(n).map(|f| f + n.len()).unwrap_or(0);
        if avant[fin..].trim().is_empty() {
            return Some(format!("{n} {rendu}"));
        }
    }
    None
}

/// Repère ingrédients et étapes dans une suite de blocs.
pub fn extraire(blocs: &[Bloc]) -> Extrait {
    let mut x = Extrait {
        titre: blocs.iter().find_map(|b| match b {
            Bloc::Titre(1, t) => Some(t.clone()),
            _ => None,
        }),
        ..Default::default()
    };

    // Section des ingrédients.
    let Some(i_ing) = blocs
        .iter()
        .position(|b| niveau_titre(b).is_some() && contient(b.texte(), &MOTS_INGREDIENTS))
    else {
        return x;
    };

    // Informations pratiques : lignes « Libellé : valeur » avant la recette.
    for b in &blocs[..=i_ing] {
        for l in b.texte().lines() {
            x.preparation = x.preparation.take().or_else(|| valeur_apres(l, &["preparation"]));
            x.cuisson = x.cuisson.take().or_else(|| valeur_apres(l, &["cuisson"]));
            x.repos = x.repos.take().or_else(|| valeur_apres(l, &["repos"]));
            x.portions = x
                .portions
                .take()
                .or_else(|| valeur_apres(l, &["pour", "portion", "personne"]));
        }
    }
    if x.portions.is_none() {
        x.portions = portions_dans(blocs[i_ing].texte());
    }

    let niveau_ing = niveau_titre(&blocs[i_ing]).unwrap_or(7);
    let mut i = i_ing + 1;
    while i < blocs.len() {
        let b = &blocs[i];
        if let Some(n) = niveau_titre(b) {
            let suivi_de_liste = matches!(blocs.get(i + 1), Some(Bloc::Element(_)));
            if est_marqueur(b.texte()) && !contient(b.texte(), &MOTS_INGREDIENTS) {
                break; // début des étapes
            }
            if n <= niveau_ing && n < 7 {
                break;
            }
            if suivi_de_liste {
                x.ingredients.push(Ingredient::Groupe(b.texte().trim_end_matches(':').trim().to_string()));
            } else if !x.ingredients.is_empty() && n < 7 {
                break;
            }
        } else if let Bloc::Element(t) = b {
            x.ingredients.push(Ingredient::Ligne(t.clone()));
        }
        i += 1;
    }

    // Section des étapes : premier titre « étapes » après les ingrédients, sinon le titre suivant.
    let i_etapes = (i..blocs.len())
        .find(|&k| niveau_titre(&blocs[k]).is_some() && contient(blocs[k].texte(), &MOTS_ETAPES))
        .or_else(|| (i..blocs.len()).find(|&k| matches!(blocs[k], Bloc::Titre(..))));
    let Some(i_etapes) = i_etapes else { return x };
    let niveau_etapes = niveau_titre(&blocs[i_etapes]).unwrap_or(7);

    let mut partie: Option<String> = None;
    for b in &blocs[i_etapes + 1..] {
        let t = b.texte();
        if contient(t, &MOTS_FIN) && niveau_titre(b).is_some() {
            break;
        }
        match b {
            Bloc::Titre(n, _) if *n <= niveau_etapes => break,
            Bloc::Titre(..) => {
                let p = sans_numero(t);
                partie = (!p.is_empty() && !cle_tri(t).trim().starts_with("etape")).then_some(p);
            }
            Bloc::Paragraphe(_) | Bloc::Element(_) => {
                for ligne in t.lines() {
                    let texte = sans_numero(ligne);
                    if texte.chars().count() >= 12 {
                        x.etapes.push(Etape { partie: partie.clone(), texte });
                    }
                }
            }
        }
    }

    x
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOG: &str = r#"<html><body><nav><p>Menu</p></nav>
<h1 class="t">Blanquette de veau traditionnelle</h1>
<p><strong>Temps de préparation :</strong> 40 minutes<br><strong>Temps de cuisson :</strong> 1 h 30 à 2 h<br><strong>Pour :</strong> 4 personnes</p>
<h2><strong>Ingrédients pour une blanquette réussie (4 personnes)</strong></h2>
<p><strong>Pour la viande</strong></p>
<ul><li>800g de <strong>sauté de veau</strong></li>
<li>2 gousses d &lsquo;ail</li></ul>
<p><strong>Pour la sauce</strong></p>
<ul><li>40g de beurre</li></ul>
<figure><img src="x.jpg"></figure>
<h2>Comment faire une blanquette maison parfaite ?</h2>
<h3>1️⃣ <strong>Cuisson douce de la viande</strong></h3>
<ul><li>Mettre la viande dans une cocotte et couvrir d'eau froide.</li><li>Porter à frémissement et écumer.</li></ul>
<h3>2️⃣ Cuisson des champignons</h3>
<p>Faire revenir les champignons dans le beurre 10 minutes.</p>
<h2>Mes conseils pour réussir</h2>
<p>Ne jamais faire bouillir la sauce, c'est important.</p>
<script>var x = "<h2>Ingrédients</h2>";</script>
</body></html>"#;

    #[test]
    fn blog_wordpress() {
        let x = extraire(&blocs_html(BLOG));
        assert_eq!(x.titre.as_deref(), Some("Blanquette de veau traditionnelle"));
        assert_eq!(x.preparation.as_deref(), Some("40 minutes"));
        assert_eq!(x.cuisson.as_deref(), Some("1 h 30 à 2 h"));
        assert_eq!(x.portions.as_deref(), Some("4 personnes"));
        assert_eq!(
            x.ingredients,
            vec![
                Ingredient::Groupe("Pour la viande".into()),
                Ingredient::Ligne("800g de sauté de veau".into()),
                Ingredient::Ligne("2 gousses d 'ail".into()),
                Ingredient::Groupe("Pour la sauce".into()),
                Ingredient::Ligne("40g de beurre".into()),
            ]
        );
        assert_eq!(x.etapes.len(), 3);
        assert_eq!(x.etapes[0].partie.as_deref(), Some("Cuisson douce de la viande"));
        assert_eq!(x.etapes[1].texte, "Porter à frémissement et écumer.");
        assert_eq!(x.etapes[2].partie.as_deref(), Some("Cuisson des champignons"));
    }

    #[test]
    fn liste_numerotee_et_paragraphe_gras() {
        let html = "<p><b>Ingrédients :</b></p><ul><li>3 œufs</li><li>50 cl de lait</li></ul>\
                    <p><b>Préparation :</b></p><ol><li>Battre les œufs avec le sucre.</li>\
                    <li>Verser le lait chaud et mélanger.</li></ol><p>Bon appétit !</p>";
        let x = extraire(&blocs_html(html));
        assert_eq!(x.ingredients.len(), 2);
        assert_eq!(x.etapes.len(), 2);
        assert_eq!(x.etapes[0].partie, None);
    }

    #[test]
    fn description_video() {
        let desc = "Le flan de mon enfance !\n\nIngrédients :\n- 1 l de lait\n- 4 œufs\n- 90 g de maïzena\n\n\
                    Préparation :\n1. Faire chauffer le lait avec la vanille.\n2. Mélanger œufs, sucre et maïzena.\n\
                    3. Cuire 40 min à 170 °C.\n\nAbonnez-vous à la chaîne !";
        let x = extraire(&blocs_texte(desc));
        assert_eq!(x.ingredients.len(), 3);
        assert_eq!(x.etapes.len(), 3, "{:?}", x.etapes);
        assert_eq!(x.etapes[0].texte, "Faire chauffer le lait avec la vanille.");
    }

    #[test]
    fn portions() {
        assert_eq!(portions_dans("Ingrédients (4 personnes)").as_deref(), Some("4 personnes"));
        assert_eq!(portions_dans("Pour 12 parts").as_deref(), Some("12 parts"));
        assert_eq!(portions_dans("Ingrédients pour la pâte"), None);
    }

    #[test]
    fn numeros() {
        assert_eq!(sans_numero("1️⃣ Le secret"), "Le secret");
        assert_eq!(sans_numero("Étape 2 : Cuire"), "Cuire");
        assert_eq!(sans_numero("3) Servir"), "Servir");
        assert_eq!(sans_numero("« Bien » mélanger"), "« Bien » mélanger");
    }
}
