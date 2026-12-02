//! Petits utilitaires de texte.

/// Transforme un titre en nom de fichier : `Pâte à tartiner` → `pate-a-tartiner`.
pub fn slug(titre: &str) -> String {
    let mut s = String::new();
    let mut tiret = false;
    for c in titre.chars().flat_map(sans_accent) {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
            tiret = false;
        } else if !tiret && !s.is_empty() {
            s.push('-');
            tiret = true;
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() {
        "recette".to_string()
    } else {
        s
    }
}

/// Clé de tri insensible aux accents et à la casse.
pub fn cle_tri(s: &str) -> String {
    s.chars().flat_map(sans_accent).collect::<String>().to_lowercase()
}

fn sans_accent(c: char) -> Vec<char> {
    let r = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "A",
        'ç' => "c",
        'Ç' => "C",
        'è' | 'é' | 'ê' | 'ë' => "e",
        'È' | 'É' | 'Ê' | 'Ë' => "E",
        'ì' | 'í' | 'î' | 'ï' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' => "I",
        'ñ' => "n",
        'Ñ' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => "O",
        'ù' | 'ú' | 'û' | 'ü' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' => "U",
        'ý' | 'ÿ' => "y",
        'œ' => "oe",
        'Œ' => "OE",
        'æ' => "ae",
        'Æ' => "AE",
        'ß' => "ss",
        _ => return vec![c],
    };
    r.chars().collect()
}

/// Domaine lisible d'une URL : `https://www.marmiton.org/x` → `marmiton.org`.
pub fn domaine(url: &str) -> Option<String> {
    let reste = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let hote = reste.split(['/', '?', '#']).next()?;
    let hote = hote.rsplit('@').next()?.split(':').next()?;
    let hote = hote.strip_prefix("www.").unwrap_or(hote);
    (!hote.is_empty()).then(|| hote.to_lowercase())
}

/// Décode les entités HTML courantes (`&amp;`, `&#039;`, `&#x2019;`, `&eacute;`…).
pub fn decoder_entites(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut reste = s;
    while let Some(i) = reste.find('&') {
        out.push_str(&reste[..i]);
        let apres = &reste[i..];
        let fin = apres
            .char_indices()
            .take(12)
            .find(|&(_, c)| c == ';')
            .map(|(i, _)| i);
        let decode = fin.and_then(|f| entite(&apres[1..f]).map(|c| (c, f)));
        match decode {
            Some((c, f)) => {
                out.push(c);
                reste = &apres[f + 1..];
            }
            None => {
                out.push('&');
                reste = &apres[1..];
            }
        }
    }
    out.push_str(reste);
    out
}

fn entite(nom: &str) -> Option<char> {
    if let Some(num) = nom.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match nom {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "rsquo" | "lsquo" => '\'',
        "laquo" => '«',
        "raquo" => '»',
        "deg" => '°',
        "frac12" => '½',
        "frac14" => '¼',
        "frac34" => '¾',
        "eacute" => 'é',
        "egrave" => 'è',
        "ecirc" => 'ê',
        "agrave" => 'à',
        "acirc" => 'â',
        "ccedil" => 'ç',
        "ocirc" => 'ô',
        "ucirc" => 'û',
        "icirc" => 'î',
        "iuml" => 'ï',
        "oelig" => 'œ',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        _ => return None,
    })
}

/// Retire les balises HTML, décode les entités et normalise les espaces.
pub fn nettoyer(s: &str) -> String {
    let mut sans_balises = String::with_capacity(s.len());
    let mut dans_balise = false;
    for c in s.chars() {
        match c {
            '<' => dans_balise = true,
            '>' if dans_balise => {
                dans_balise = false;
                sans_balises.push(' ');
            }
            _ if !dans_balise => sans_balises.push(c),
            _ => {}
        }
    }
    decoder_entites(&sans_balises)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" ,", ",")
        .replace(" .", ".")
}

/// Convertit une durée ISO 8601 (`PT1H30M`) en texte lisible (`1 h 30 min`).
/// Une valeur qui n'est pas au format ISO est renvoyée telle quelle ;
/// une durée nulle donne `None`.
pub fn duree_lisible(iso: &str) -> Option<String> {
    let iso = iso.trim();
    if iso.is_empty() {
        return None;
    }
    let Some(corps) = iso.strip_prefix(['P', 'p']) else {
        return Some(iso.to_string());
    };
    let mut minutes: u64 = 0;
    let mut nombre = String::new();
    let mut apres_t = false;
    for c in corps.chars() {
        match c {
            '0'..='9' | '.' | ',' => nombre.push(c),
            'T' | 't' => apres_t = true,
            unite => {
                let n: f64 = nombre.replace(',', ".").parse().unwrap_or(0.0);
                nombre.clear();
                let facteur = match (unite.to_ascii_uppercase(), apres_t) {
                    ('D', _) => 1440.0,
                    ('W', false) => 10080.0,
                    ('H', true) => 60.0,
                    ('M', true) => 1.0,
                    ('S', true) => 1.0 / 60.0,
                    _ => return Some(iso.to_string()),
                };
                minutes += (n * facteur).round() as u64;
            }
        }
    }
    if minutes == 0 {
        return None;
    }
    let (j, h, m) = (minutes / 1440, (minutes % 1440) / 60, minutes % 60);
    let mut parties = Vec::new();
    if j > 0 {
        parties.push(format!("{j} j"));
    }
    if h > 0 {
        parties.push(format!("{h} h"));
    }
    if m > 0 {
        parties.push(format!("{m} min"));
    }
    Some(parties.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Pâte à tartiner"), "pate-a-tartiner");
        assert_eq!(slug("  Œufs cocotte (rapide) !"), "oeufs-cocotte-rapide");
        assert_eq!(slug("???"), "recette");
    }

    #[test]
    fn domaines() {
        assert_eq!(domaine("https://www.marmiton.org/recettes/a.aspx").as_deref(), Some("marmiton.org"));
        assert_eq!(domaine("http://cuisine.journaldesfemmes.fr:8080?x").as_deref(), Some("cuisine.journaldesfemmes.fr"));
    }

    #[test]
    fn entites_et_nettoyage() {
        assert_eq!(decoder_entites("Cr&egrave;me &amp; l&#039;œuf &#x2019; &foo; & fin"), "Crème & l'œuf ’ &foo; & fin");
        assert_eq!(nettoyer("<p>Préchauffer  le four<br/>à 180&nbsp;°C .</p>"), "Préchauffer le four à 180 °C.");
    }

    #[test]
    fn durees() {
        assert_eq!(duree_lisible("PT1H30M").as_deref(), Some("1 h 30 min"));
        assert_eq!(duree_lisible("PT90M").as_deref(), Some("1 h 30 min"));
        assert_eq!(duree_lisible("P0DT0H20M").as_deref(), Some("20 min"));
        assert_eq!(duree_lisible("P1DT2H").as_deref(), Some("1 j 2 h"));
        assert_eq!(duree_lisible("PT0S"), None);
        assert_eq!(duree_lisible("20 minutes").as_deref(), Some("20 minutes"));
    }
}
