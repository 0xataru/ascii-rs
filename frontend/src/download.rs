use crate::ConvertResponse;
use wasm_bindgen::{JsCast, UnwrapThrowExt};
use web_sys::{
    js_sys::encode_uri_component, window, CanvasRenderingContext2d, HtmlAnchorElement,
    HtmlCanvasElement, HtmlDocument, HtmlElement, HtmlTextAreaElement,
};

const BACKGROUND: &str = "#0d1211";
const TEXT: &str = "#f1ecdf";
const FONT: &str = "Menlo, Consolas, 'DejaVu Sans Mono', monospace";

const MAX_AREA: f64 = 16e6;
const MAX_SIDE: f64 = 16384.0;

pub fn size(art: &ConvertResponse, width: f64) -> (f64, f64) {
    let ratio = art.ratio();
    let width = width
        .min((MAX_AREA / ratio).sqrt())
        .min(MAX_SIDE / ratio.max(1.0));
    (width.round().max(1.0), (width * ratio).round().max(1.0))
}

pub fn save(art: &ConvertResponse, width: f64, format: &str) {
    let size = size(art, width);
    let url = match format {
        "png" => png(art, size),
        "svg" => text_url("image/svg+xml", &svg(art, size)),
        "html" => text_url("text/html", &html(art, size)),
        _ => text_url("text/plain", &art.ascii_art),
    };
    let link: HtmlAnchorElement = element("a");
    link.set_href(&url);
    link.set_download(&format!("ascii-art.{format}"));
    link.click();
}

pub fn copy_without_https(text: &str) -> bool {
    let document = window().unwrap_throw().document().unwrap_throw();
    let document: HtmlDocument = document.unchecked_into();
    let focused = document.active_element();
    let area: HtmlTextAreaElement = element("textarea");
    area.set_attribute("style", "position: fixed; top: 0")
        .unwrap_throw();
    area.set_value(text);
    let body = document.body().unwrap_throw();
    body.append_child(&area).unwrap_throw();
    area.select();
    let copied = document.exec_command("copy").unwrap_or(false);
    area.remove();
    if let Some(focused) = focused {
        let _ = focused.unchecked_into::<HtmlElement>().focus();
    }
    copied
}

fn element<T: JsCast>(tag: &str) -> T {
    let document = window().unwrap_throw().document().unwrap_throw();
    document.create_element(tag).unwrap_throw().unchecked_into()
}

fn text_url(kind: &str, text: &str) -> String {
    format!("data:{kind};charset=utf-8,{}", encode_uri_component(text))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn html(art: &ConvertResponse, (width, _): (f64, f64)) -> String {
    let columns = art.width;
    let rows: String = (art.ascii_art.lines())
        .map(|line| format!("<div>{}</div>\n", escape(line)))
        .collect();
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<title>ASCII art</title>
<style>
body {{
    margin: 24px;
    background: {BACKGROUND};
    color: {TEXT};
}}
pre {{
    display: grid;
    grid-auto-rows: 2ch;
    margin: 0;
    font: 700 calc(min({width}px, 100vw - 48px) / ({columns} * 0.602)) / 1 {FONT};
    font-size-adjust: ch-width 0.602;
    text-rendering: geometricPrecision;
}}
</style>
<pre>
{rows}</pre>
"#
    )
}

fn svg(art: &ConvertResponse, (width, height): (f64, f64)) -> String {
    let (right, bottom) = (art.width * 8, art.height * 16);
    let rows: String = (art.ascii_art.lines().enumerate())
        .map(|(row, line)| {
            let (baseline, line) = (row * 16 + 12, escape(line));
            format!(
                r#"<text y="{baseline}" textLength="{right}" xml:space="preserve">{line}</text>"#
            )
        })
        .collect();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {right} {bottom}" style="max-width: 100%; max-height: 100vh">
<rect width="{right}" height="{bottom}" fill="{BACKGROUND}"/>
<g fill="{TEXT}" font-family="{FONT}" font-size="13.3" font-weight="700">
{rows}
</g>
</svg>
"#
    )
}

fn png(art: &ConvertResponse, (width, height): (f64, f64)) -> String {
    let canvas: HtmlCanvasElement = element("canvas");
    canvas.set_width(width as u32);
    canvas.set_height(height as u32);
    let context = canvas.get_context("2d").unwrap_throw().unwrap_throw();
    let context: CanvasRenderingContext2d = context.unchecked_into();

    context.set_fill_style_str(BACKGROUND);
    context.fill_rect(0.0, 0.0, width, height);
    context.set_font(&format!("700 100px {FONT}"));
    let cell = width / f64::from(art.width);
    let font_size = 100.0 * cell / context.measure_text("0").unwrap_throw().width();
    context.set_font(&format!("700 {font_size}px {FONT}"));
    context.set_fill_style_str(TEXT);
    context.set_text_baseline("middle");
    for (row, line) in art.ascii_art.lines().enumerate() {
        let middle = (row as f64 * 2.0 + 1.0) * cell;
        context.fill_text(line, 0.0, middle).unwrap_throw();
    }
    canvas.to_data_url().unwrap_throw()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_markup_characters_readable_in_svg_and_html() {
        let art = ConvertResponse {
            ascii_art: " <&\n]]>".into(),
            width: 3,
            height: 2,
        };

        assert!(
            html(&art, (90.0, 120.0)).contains("<div> &lt;&amp;</div>\n<div>]]&gt;</div>\n</pre>")
        );
        let svg = svg(&art, (90.0, 120.0));
        assert!(svg.contains(r#"width="90" height="120" viewBox="0 0 24 32""#));
        assert!(svg.contains(r#"textLength="24" xml:space="preserve"> &lt;&amp;</text>"#));
        assert!(svg.contains(r#"<text y="28" textLength="24" xml:space="preserve">]]&gt;</text>"#));
    }

    #[test]
    fn keeps_proportions_and_stops_at_the_largest_canvas() {
        let size = |width, height, wanted| {
            let ascii_art = String::new();
            size(
                &ConvertResponse {
                    ascii_art,
                    width,
                    height,
                },
                wanted,
            )
        };

        assert_eq!(size(220, 150, 2000.0), (2000.0, 2727.0));
        assert_eq!(size(220, 150, 1080.0 * 220.0 / 300.0), (792.0, 1080.0));
        assert_eq!(size(100, 50, 9999.0), (4000.0, 4000.0));
        assert_eq!(size(20, 2000, 9999.0), (82.0, 16384.0));
        assert_eq!(size(500, 1, 9999.0), (9999.0, 40.0));
        assert_eq!(size(500, 1, 0.2), (1.0, 1.0));
    }
}
