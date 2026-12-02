//! Réduction des photos dans le navigateur avant envoi
//! (une photo de téléphone fait 3 à 6 Mo ; on vise ~200 Ko).

use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{CanvasRenderingContext2d, File, HtmlCanvasElement, HtmlImageElement, Url};

fn js(e: JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

/// Redimensionne l'image (plus grand côté ≤ `max_px`) et renvoie un JPEG encodé en base64.
pub async fn reduire(fichier: &File, max_px: u32) -> Result<String, String> {
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("pas de document")?;
    let url = Url::create_object_url_with_blob(fichier).map_err(js)?;

    let img: HtmlImageElement = document
        .create_element("img")
        .map_err(js)?
        .dyn_into()
        .map_err(|_| "élément img")?;
    img.set_src(&url);
    let charge = JsFuture::from(img.decode()).await;
    let _ = Url::revoke_object_url(&url);
    charge.map_err(|_| "Image illisible (format non pris en charge par le navigateur ?)")?;

    let (l, h) = (img.natural_width().max(1), img.natural_height().max(1));
    let ratio = (max_px as f64 / l.max(h) as f64).min(1.0);
    let (lc, hc) = (
        ((l as f64) * ratio).round() as u32,
        ((h as f64) * ratio).round() as u32,
    );

    let canvas: HtmlCanvasElement = document
        .create_element("canvas")
        .map_err(js)?
        .dyn_into()
        .map_err(|_| "élément canvas")?;
    canvas.set_width(lc);
    canvas.set_height(hc);
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")
        .map_err(js)?
        .ok_or("contexte 2d indisponible")?
        .dyn_into()
        .map_err(|_| "contexte 2d")?;
    ctx.draw_image_with_html_image_element_and_dw_and_dh(&img, 0.0, 0.0, lc as f64, hc as f64)
        .map_err(js)?;

    let data_url = canvas
        .to_data_url_with_type_and_encoder_options("image/jpeg", &JsValue::from_f64(0.82))
        .map_err(js)?;
    data_url
        .split_once(',')
        .map(|(_, b64)| b64.to_string())
        .ok_or_else(|| "encodage JPEG impossible".to_string())
}
