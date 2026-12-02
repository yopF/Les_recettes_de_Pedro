//! Cœur du livre « Les recettes de Pedro ».
//!
//! - [`Recette`] : le modèle d'une recette et son rendu Markdown ([`Recette::to_markdown`]) ;
//! - [`sommaire`] : génération du `SUMMARY.md` de mdBook à partir des dossiers de catégories ;
//! - [`import`] : extraction d'une recette depuis une page web (données schema.org/Recipe) ;
//! - [`texte`] : utilitaires (slug, entités HTML, durées ISO 8601).
//!
//! Ce crate n'a pas de dépendance système : il est utilisé à la fois par la CLI
//! (sur PC et dans GitHub Actions) et par l'application web compilée en WebAssembly.

pub mod heuristique;
pub mod import;
pub mod sommaire;
pub mod texte;

use serde::{Deserialize, Serialize};

/// Une recette du livre.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Recette {
    pub titre: String,
    /// Nombre de parts / personnes, tel que saisi (« 4 personnes », « 12 financiers »).
    pub portions: Option<String>,
    pub preparation: Option<String>,
    pub cuisson: Option<String>,
    pub repos: Option<String>,
    /// Nom du fichier image, relatif au fichier Markdown de la recette.
    pub image: Option<String>,
    /// Identifiant d'une vidéo YouTube à intégrer dans la page.
    #[serde(default)]
    pub video: Option<String>,
    /// Texte libre affiché sous l'en-tête : avis, astuces, adaptations…
    pub introduction: Option<String>,
    pub ingredients: Vec<Ingredient>,
    pub etapes: Vec<Etape>,
    pub source: Option<Source>,
    /// Vrai quand l'import automatique n'a pas pu lire la recette complète.
    pub import_incomplet: bool,
}

/// Une ligne d'ingrédient, ou un sous-titre de groupe (« Pâte sucrée : »).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Ingredient {
    Groupe(String),
    Ligne(String),
}

/// Une étape de préparation, éventuellement rattachée à une partie (« Appareil à flan »).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Etape {
    pub partie: Option<String>,
    pub texte: String,
}

/// D'où vient la recette.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// Lien vers la recette d'origine.
    pub url: Option<String>,
    /// Nom du site, du livre ou de la personne (« Marmiton », « Mamie Lucie »).
    pub nom: Option<String>,
    /// Auteur de la recette d'origine, quand il est connu.
    pub auteur: Option<String>,
}

impl Source {
    /// Texte de citation en Markdown, par ex. `[Marmiton](https://…) — recette de Jean`.
    pub fn citation(&self) -> Option<String> {
        let nom = self
            .nom
            .clone()
            .filter(|n| !n.trim().is_empty())
            .or_else(|| self.url.as_deref().and_then(texte::domaine));
        let lien = match (&self.url, nom) {
            (Some(url), Some(nom)) => format!("[{}]({})", echapper_crochets(&nom), url),
            (Some(url), None) => format!("<{url}>"),
            (None, Some(nom)) => nom,
            (None, None) => return None,
        };
        Some(match self.auteur.as_deref().filter(|a| !a.trim().is_empty()) {
            Some(auteur) => format!("{lien} — recette de {auteur}"),
            None => lien,
        })
    }
}

fn echapper_crochets(s: &str) -> String {
    s.replace('[', "\\[").replace(']', "\\]")
}

fn non_vide(o: &Option<String>) -> Option<&str> {
    o.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

impl Recette {
    /// Nom de fichier conseillé pour cette recette (`financier.md`).
    pub fn nom_fichier(&self) -> String {
        format!("{}.md", texte::slug(&self.titre))
    }

    /// Rendu Markdown, au format du livre.
    pub fn to_markdown(&self) -> String {
        let mut md = String::new();
        md.push_str(&format!("# {}\n\n", self.titre.trim()));

        if let Some(image) = non_vide(&self.image) {
            md.push_str(&format!("![{}]({})\n\n", self.titre.trim(), image));
        }
        if let Some(id) = non_vide(&self.video) {
            md.push_str(&format!(
                "<div class=\"video\"><iframe src=\"https://www.youtube-nocookie.com/embed/{id}\" \
                 title=\"{}\" style=\"width:100%;aspect-ratio:16/9;border:0\" loading=\"lazy\" \
                 allow=\"encrypted-media; picture-in-picture\" allowfullscreen></iframe></div>\n\n",
                self.titre.trim().replace('"', "&quot;")
            ));
        }

        // Encadré : source et informations pratiques.
        let mut encadre: Vec<String> = Vec::new();
        if let Some(citation) = self.source.as_ref().and_then(Source::citation) {
            encadre.push(format!("**Source :** {citation}"));
        }
        let infos: Vec<String> = [
            ("Pour", &self.portions),
            ("Préparation", &self.preparation),
            ("Repos", &self.repos),
            ("Cuisson", &self.cuisson),
        ]
        .iter()
        .filter_map(|(libelle, val)| non_vide(val).map(|v| format!("**{libelle} :** {v}")))
        .collect();
        if !infos.is_empty() {
            encadre.push(infos.join(" · "));
        }
        if self.import_incomplet {
            encadre.push(
                if self.video.is_some() {
                    "⚠️ *La recette est expliquée dans la vidéo : ingrédients et étapes à compléter.*"
                } else {
                    "⚠️ *Import automatique incomplet : ingrédients ou étapes introuvables sur la \
                     page d'origine. À compléter depuis la source.*"
                }
                .to_string(),
            );
        }
        if !encadre.is_empty() {
            md.push_str(&format!("> {}\n\n", encadre.join("\n>\n> ")));
        }

        if let Some(intro) = non_vide(&self.introduction) {
            md.push_str(intro);
            md.push_str("\n\n");
        }

        if !self.ingredients.is_empty() {
            md.push_str("## Ingrédients\n\n");
            let mut dans_liste = false;
            for ing in &self.ingredients {
                match ing {
                    Ingredient::Groupe(g) => {
                        if dans_liste {
                            md.push('\n');
                        }
                        md.push_str(&format!("**{}**\n\n", g.trim().trim_end_matches(':').trim()));
                        dans_liste = false;
                    }
                    Ingredient::Ligne(l) => {
                        md.push_str(&format!("- {}\n", l.trim()));
                        dans_liste = true;
                    }
                }
            }
            md.push('\n');
        }

        if !self.etapes.is_empty() {
            md.push_str("## Étapes de préparation\n\n");
            let avec_parties = self.etapes.iter().any(|e| e.partie.is_some());
            let niveau = if avec_parties { "####" } else { "###" };
            let mut partie_courante: Option<&str> = None;
            let mut n = 0;
            for etape in &self.etapes {
                let partie = etape.partie.as_deref();
                if avec_parties && partie != partie_courante {
                    md.push_str(&format!("### {}\n\n", partie.unwrap_or("Préparation")));
                    partie_courante = partie;
                    n = 0;
                }
                n += 1;
                md.push_str(&format!("{niveau} Étape {n}\n\n{}\n\n", etape.texte.trim()));
            }
        }

        let mut md = md.trim_end().to_string();
        md.push('\n');
        md
    }
}

/// Analyse une saisie « une ligne par ingrédient ».
/// Une ligne qui se termine par « : » devient un sous-titre de groupe.
pub fn ingredients_depuis_texte(saisie: &str) -> Vec<Ingredient> {
    saisie
        .lines()
        .map(|l| l.trim().trim_start_matches(['-', '*', '•']).trim())
        .filter(|l| !l.is_empty())
        .map(|l| {
            if l.ends_with(':') {
                Ingredient::Groupe(l.trim_end_matches(':').trim().to_string())
            } else {
                Ingredient::Ligne(l.to_string())
            }
        })
        .collect()
}

/// Analyse une saisie « une ligne par étape ».
/// Une ligne qui commence par « # » ouvre une nouvelle partie (« # Pâte sucrée »).
pub fn etapes_depuis_texte(saisie: &str) -> Vec<Etape> {
    let mut partie = None;
    let mut etapes = Vec::new();
    for ligne in saisie.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(titre) = ligne.strip_prefix('#') {
            let titre = titre.trim_start_matches('#').trim();
            partie = (!titre.is_empty()).then(|| titre.to_string());
        } else {
            etapes.push(Etape {
                partie: partie.clone(),
                texte: ligne.to_string(),
            });
        }
    }
    etapes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendu_complet() {
        let r = Recette {
            titre: "Financier".into(),
            portions: Some("12 financiers".into()),
            cuisson: Some("15 min".into()),
            image: Some("financier.jpg".into()),
            introduction: Some("Parfait pour écouler les blancs.".into()),
            ingredients: ingredients_depuis_texte("- 100 g de poudre d'amandes\n\n4 blancs d'œufs"),
            etapes: etapes_depuis_texte("Mélanger.\nCuire."),
            source: Some(Source {
                url: Some("https://www.marmiton.org/recettes/x.aspx".into()),
                nom: None,
                auteur: Some("Jean".into()),
            }),
            ..Default::default()
        };
        let md = r.to_markdown();
        assert!(md.starts_with("# Financier\n\n![Financier](financier.jpg)\n\n"));
        assert!(md.contains(
            "> **Source :** [marmiton.org](https://www.marmiton.org/recettes/x.aspx) — recette de Jean\n>\n> **Pour :** 12 financiers · **Cuisson :** 15 min\n"
        ));
        assert!(md.contains("## Ingrédients\n\n- 100 g de poudre d'amandes\n- 4 blancs d'œufs\n"));
        assert!(md.contains("### Étape 2\n\nCuire.\n"));
        assert!(md.ends_with("Cuire.\n"));
        assert_eq!(r.nom_fichier(), "financier.md");
    }

    #[test]
    fn parties_et_groupes() {
        let r = Recette {
            titre: "Flan".into(),
            ingredients: ingredients_depuis_texte("Pâte sucrée :\n110 g beurre\nAppareil :\n4 œufs"),
            etapes: etapes_depuis_texte("# Pâte sucrée\nCrémer.\nFariner.\n# Appareil\nChauffer."),
            ..Default::default()
        };
        let md = r.to_markdown();
        assert!(md.contains("**Pâte sucrée**\n\n- 110 g beurre\n\n**Appareil**\n\n- 4 œufs\n"));
        assert!(md.contains("### Pâte sucrée\n\n#### Étape 1\n\nCrémer.\n\n#### Étape 2\n\nFariner."));
        assert!(md.contains("### Appareil\n\n#### Étape 1\n\nChauffer."));
    }
}
