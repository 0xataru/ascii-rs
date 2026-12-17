use crate::ConvertResponse;
use wasm_bindgen::{JsCast, UnwrapThrowExt};
use web_sys::{
    js_sys::encode_uri_component, window, CanvasRenderingContext2d, HtmlAnchorElement,
    HtmlCanvasElement,
};

const BACKGROUND: &str = "#0d1211";
const TEXT: &str = "#f1ecdf";
const FONT: &str = "Menlo, Consolas, 'DejaVu Sans Mono', monospace";

const PNG_AREA: f64 = 16e6;
const PNG_MAX_SIDE: f64 = 16384.0;

pub fn save(art: &ConvertResponse, format: &str) {
    let url = match format {
        "png" => png(art),
        "svg" => text_url("image/svg+xml", &svg(art)),
        "html" => text_url("text/html", &html(art)),
        _ => text_url("text/plain", &art.ascii_art),
    };
    let link: HtmlAnchorElement = element("a");
    link.set_href(&url);
    link.set_download(&format!("ascii-art.{format}"));
    link.click();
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

fn html(art: &ConvertResponse) -> String {
    let text = escape(&art.ascii_art);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<title>ASCII art</title>
<body style="margin: 24px; background: {BACKGROUND}; color: {TEXT}">
<pre style="font: 700 10px/2ch {FONT}">{text}</pre>
"#
    )
}

fn svg(art: &ConvertResponse) -> String {
    let (width, height) = (art.width * 8, art.height * 16);
    let rows: String = (art.ascii_art.lines().enumerate())
        .map(|(row, line)| {
            let (baseline, line) = (row * 16 + 12, escape(line));
            format!(
                r#"<text y="{baseline}" textLength="{width}" xml:space="preserve">{line}</text>"#
            )
        })
        .collect();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}">
<rect width="{width}" height="{height}" fill="{BACKGROUND}"/>
<g fill="{TEXT}" font-family="{FONT}" font-size="13.3" font-weight="700">
{rows}
</g>
</svg>
"#
    )
}

fn png(art: &ConvertResponse) -> String {
    let (width, height) = (f64::from(art.width), f64::from(art.height) * 2.0);
    let cell = (PNG_AREA / (width * height))
        .sqrt()
        .min(PNG_MAX_SIDE / width.max(height))
        .floor();

    let canvas: HtmlCanvasElement = element("canvas");
    canvas.set_width((width * cell) as u32);
    canvas.set_height((height * cell) as u32);
    let context = canvas.get_context("2d").unwrap_throw().unwrap_throw();
    let context: CanvasRenderingContext2d = context.unchecked_into();

    context.set_fill_style_str(BACKGROUND);
    context.fill_rect(0.0, 0.0, width * cell, height * cell);
    context.set_font(&format!("700 100px {FONT}"));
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

        assert!(html(&art).contains("> &lt;&amp;\n]]&gt;</pre>"));
        assert!(svg(&art).contains(r#"viewBox="0 0 24 32""#));
        assert!(svg(&art).contains(r#"textLength="24" xml:space="preserve"> &lt;&amp;</text>"#));
        assert!(svg(&art)
            .contains(r#"<text y="28" textLength="24" xml:space="preserve">]]&gt;</text>"#));
    }
}
