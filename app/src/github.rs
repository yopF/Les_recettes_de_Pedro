//! Accès au dépôt via l'API REST de GitHub, depuis le navigateur.
//!
//! Les écritures passent par l'API « Git Data » : une recette et sa photo
//! partent dans un seul commit, comme un `git commit && git push`.

use gloo_net::http::{Request, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Réglages de connexion, conservés dans le stockage local du navigateur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reglages {
    pub proprietaire: String,
    pub depot: String,
    pub branche: String,
    pub jeton: String,
}

impl Default for Reglages {
    fn default() -> Self {
        Self {
            proprietaire: "yopF".into(),
            depot: "Les_recettes_de_Pedro".into(),
            branche: "main".into(),
            jeton: String::new(),
        }
    }
}

pub enum Contenu {
    Texte(String),
    /// Contenu binaire déjà encodé en base64 (photo).
    Base64(String),
}

pub struct Fichier {
    /// Chemin dans le dépôt, par ex. `Les_recettes_de_Pedro/src/sucre/financier.md`.
    pub chemin: String,
    pub contenu: Contenu,
}

pub struct Client {
    base: String,
    jeton: String,
    branche: String,
}

enum Methode {
    Post,
    Patch,
}

/// Paramètre anti-cache : le navigateur garde sinon les réponses GET 60 s.
fn anti_cache() -> String {
    format!("_={}", js_sys::Date::now() as u64)
}

impl Client {
    pub fn new(r: &Reglages) -> Self {
        Self {
            base: format!(
                "https://api.github.com/repos/{}/{}",
                r.proprietaire.trim(),
                r.depot.trim()
            ),
            jeton: r.jeton.trim().to_string(),
            branche: r.branche.trim().to_string(),
        }
    }

    fn entetes(&self, rb: RequestBuilder, accept: &str) -> RequestBuilder {
        let rb = rb
            .header("Accept", accept)
            .header("X-GitHub-Api-Version", "2022-11-28");
        if self.jeton.is_empty() {
            rb
        } else {
            rb.header("Authorization", &format!("Bearer {}", self.jeton))
        }
    }

    fn url(&self, chemin: &str) -> String {
        let sep = if chemin.contains('?') { '&' } else { '?' };
        format!("{}{}{}{}", self.base, chemin, sep, anti_cache())
    }

    async fn reponse(r: gloo_net::http::Response) -> Result<String, String> {
        let statut = r.status();
        let corps = r.text().await.map_err(|e| e.to_string())?;
        if (200..300).contains(&statut) {
            return Ok(corps);
        }
        let detail = serde_json::from_str::<Value>(&corps)
            .ok()
            .and_then(|v| v["message"].as_str().map(String::from))
            .unwrap_or(corps);
        Err(match statut {
            401 => "Jeton refusé par GitHub : vérifie-le dans les réglages.".to_string(),
            404 => format!("Introuvable (dépôt, branche ou droits du jeton) : {detail}"),
            403 => format!("Accès refusé : le jeton doit avoir « Contents : Read and write » ({detail})"),
            _ => format!("Erreur GitHub {statut} : {detail}"),
        })
    }

    async fn get(&self, chemin: &str, accept: &str) -> Result<String, String> {
        let r = self
            .entetes(Request::get(&self.url(chemin)), accept)
            .send()
            .await
            .map_err(|e| format!("Réseau : {e}"))?;
        Self::reponse(r).await
    }

    async fn get_json(&self, chemin: &str) -> Result<Value, String> {
        let t = self.get(chemin, "application/vnd.github+json").await?;
        serde_json::from_str(&t).map_err(|e| e.to_string())
    }

    async fn envoyer(&self, methode: Methode, chemin: &str, corps: &Value) -> Result<Value, String> {
        let url = format!("{}{}", self.base, chemin);
        let rb = match methode {
            Methode::Post => Request::post(&url),
            Methode::Patch => Request::patch(&url),
        };
        let r = self
            .entetes(rb, "application/vnd.github+json")
            .json(corps)
            .map_err(|e| e.to_string())?
            .send()
            .await
            .map_err(|e| format!("Réseau : {e}"))?;
        let t = Self::reponse(r).await?;
        serde_json::from_str(&t).map_err(|e| e.to_string())
    }

    /// Vérifie l'accès en écriture ; renvoie le nom complet du dépôt.
    pub async fn verifier(&self) -> Result<String, String> {
        let v = self.get_json("").await?;
        if !v["permissions"]["push"].as_bool().unwrap_or(false) {
            return Err("Le jeton peut lire le dépôt mais pas y écrire.".into());
        }
        Ok(v["full_name"].as_str().unwrap_or_default().to_string())
    }

    /// Contenu texte d'un fichier du dépôt.
    pub async fn lire_fichier(&self, chemin: &str) -> Result<String, String> {
        self.get(
            &format!("/contents/{chemin}?ref={}", self.branche),
            "application/vnd.github.raw+json",
        )
        .await
    }

    /// Noms des fichiers d'un dossier (vide s'il n'existe pas encore).
    pub async fn lister(&self, dossier: &str) -> Result<Vec<String>, String> {
        match self
            .get_json(&format!("/contents/{dossier}?ref={}", self.branche))
            .await
        {
            Ok(Value::Array(a)) => Ok(a
                .iter()
                .filter_map(|e| e["name"].as_str().map(String::from))
                .collect()),
            Ok(_) => Ok(Vec::new()),
            Err(e) if e.starts_with("Introuvable") => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Crée un commit contenant `fichiers` sur la branche, et renvoie son URL.
    pub async fn commit(&self, message: &str, fichiers: &[Fichier]) -> Result<String, String> {
        let mut derniere_erreur = String::new();
        // Si quelqu'un a poussé entre-temps, on recommence à partir du nouveau commit.
        for _ in 0..3 {
            let reference = self
                .get_json(&format!("/git/ref/heads/{}", self.branche))
                .await?;
            let parent = reference["object"]["sha"]
                .as_str()
                .ok_or("Branche introuvable")?
                .to_string();
            let commit = self.get_json(&format!("/git/commits/{parent}")).await?;
            let base_tree = commit["tree"]["sha"].clone();

            let mut arbre = Vec::new();
            for f in fichiers {
                let corps = match &f.contenu {
                    Contenu::Texte(t) => json!({ "content": t, "encoding": "utf-8" }),
                    Contenu::Base64(b) => json!({ "content": b, "encoding": "base64" }),
                };
                let blob = self.envoyer(Methode::Post, "/git/blobs", &corps).await?;
                arbre.push(json!({
                    "path": f.chemin, "mode": "100644", "type": "blob", "sha": blob["sha"]
                }));
            }
            let tree = self
                .envoyer(Methode::Post, "/git/trees", &json!({ "base_tree": base_tree, "tree": arbre }))
                .await?;
            let nouveau = self
                .envoyer(
                    Methode::Post,
                    "/git/commits",
                    &json!({ "message": message, "tree": tree["sha"], "parents": [parent] }),
                )
                .await?;
            match self
                .envoyer(
                    Methode::Patch,
                    &format!("/git/refs/heads/{}", self.branche),
                    &json!({ "sha": nouveau["sha"], "force": false }),
                )
                .await
            {
                Ok(_) => return Ok(nouveau["html_url"].as_str().unwrap_or_default().to_string()),
                Err(e) => derniere_erreur = e,
            }
        }
        Err(derniere_erreur)
    }
}
