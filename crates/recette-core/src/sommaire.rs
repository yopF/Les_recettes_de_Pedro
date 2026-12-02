//! Génération du `SUMMARY.md` de mdBook.
//!
//! Organisation attendue du dossier `src/` du livre :
//!
//! ```text
//! src/
//!   README.md            ← page d'accueil (facultative)
//!   sucre/
//!     README.md          ← « # Recettes sucrées » : titre de la catégorie
//!     financier.md
//!   sale/
//!     README.md
//!     pain-jeremy.md
//! ```
//!
//! Chaque sous-dossier est une catégorie, chaque fichier `.md` une recette.
//! Les titres viennent de la première ligne `# …` de chaque fichier.

use crate::texte::cle_tri;

#[derive(Debug, Clone, PartialEq)]
pub struct Chapitre {
    pub titre: String,
    /// Chemin relatif au dossier `src/`, avec des `/`.
    pub chemin: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Categorie {
    /// Nom du dossier (`sucre`).
    pub dossier: String,
    /// Titre affiché (`Recettes sucrées`).
    pub titre: String,
    pub recettes: Vec<Chapitre>,
}

/// Titre d'un fichier Markdown : sa première ligne `# …`.
pub fn titre_markdown(md: &str) -> Option<String> {
    md.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("# "))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn lien(c: &Chapitre) -> String {
    let titre = c.titre.replace('[', "\\[").replace(']', "\\]");
    format!("[{}]({})", titre, c.chemin.replace(' ', "%20"))
}

/// Produit le contenu de `SUMMARY.md`. Catégories et recettes sont triées par titre.
pub fn generer(accueil: Option<&Chapitre>, categories: &[Categorie]) -> String {
    let mut cats: Vec<&Categorie> = categories.iter().collect();
    cats.sort_by_key(|c| cle_tri(&c.titre));

    let mut md = String::from("# Summary\n\n");
    if let Some(a) = accueil {
        md.push_str(&lien(a));
        md.push_str("\n\n");
    }
    for cat in cats {
        let chapitre = Chapitre {
            titre: cat.titre.clone(),
            chemin: format!("{}/README.md", cat.dossier),
        };
        md.push_str(&format!("- {}\n", lien(&chapitre)));
        let mut recettes: Vec<&Chapitre> = cat.recettes.iter().collect();
        recettes.sort_by_key(|r| cle_tri(&r.titre));
        for r in recettes {
            md.push_str(&format!("  - {}\n", lien(r)));
        }
    }
    md
}

/// Relit les catégories (titre, dossier) dans un `SUMMARY.md` généré.
/// Sert à l'application pour proposer la liste des catégories.
pub fn categories_depuis_sommaire(summary: &str) -> Vec<(String, String)> {
    summary
        .lines()
        .filter_map(|l| l.strip_prefix("- ["))
        .filter_map(|l| {
            let (titre, reste) = l.split_once("](")?;
            let dossier = reste.strip_suffix("/README.md)")?;
            Some((titre.replace("\\[", "[").replace("\\]", "]"), dossier.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(t: &str, c: &str) -> Chapitre {
        Chapitre { titre: t.into(), chemin: c.into() }
    }

    #[test]
    fn generation_et_relecture() {
        let cats = vec![
            Categorie {
                dossier: "sucre".into(),
                titre: "Recettes sucrées".into(),
                recettes: vec![ch("Financier", "sucre/financier.md"), ch("Cannelés", "sucre/canneles.md")],
            },
            Categorie {
                dossier: "sale".into(),
                titre: "Recettes salées".into(),
                recettes: vec![ch("Pain à Jéremy", "sale/pain_jeremy.md")],
            },
        ];
        let md = generer(Some(&ch("Les recettes de Pedro", "README.md")), &cats);
        assert!(md.contains("[Les recettes de Pedro](README.md)\n\n- [Recettes salées](sale/README.md)\n  - [Pain à Jéremy](sale/pain_jeremy.md)\n- [Recettes sucrées](sucre/README.md)\n  - [Cannelés](sucre/canneles.md)\n  - [Financier](sucre/financier.md)\n"));
        assert_eq!(
            categories_depuis_sommaire(&md),
            vec![
                ("Recettes salées".to_string(), "sale".to_string()),
                ("Recettes sucrées".to_string(), "sucre".to_string())
            ]
        );
    }

    #[test]
    fn titres() {
        assert_eq!(titre_markdown("\n# Financier\n![x](y)").as_deref(), Some("Financier"));
        assert_eq!(titre_markdown("pas de titre"), None);
    }
}
