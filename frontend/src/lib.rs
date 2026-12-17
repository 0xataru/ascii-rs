mod download;

use gloo_net::http::{Request, Response};
use serde::{de::DeserializeOwned, Deserialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{window, File, FormData, HtmlInputElement};
use yew::prelude::*;

#[derive(Deserialize)]
struct UploadResponse {
    image_id: String,
}

#[derive(Deserialize)]
struct ConvertResponse {
    ascii_art: String,
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: String,
}

enum Source {
    File(File),
    Uploaded(String),
}

async fn read<T: DeserializeOwned>(
    response: Result<Response, gloo_net::Error>,
) -> Result<T, String> {
    let response = response.map_err(|_| "No answer from the server. Try again.")?;
    if response.ok() {
        return response.json().await.map_err(|error| error.to_string());
    }
    match response.json().await {
        Ok(ErrorResponse { error }) => Err(error),
        Err(_) => Err("Something went wrong on the server. Try again.".into()),
    }
}

async fn draw(source: Source, width: u32) -> Result<(String, ConvertResponse), String> {
    let image_id = match source {
        Source::Uploaded(image_id) => image_id,
        Source::File(file) => {
            let form = FormData::new().unwrap_throw();
            form.append_with_blob_and_filename("image", &file, &file.name())
                .unwrap_throw();
            let upload = Request::post("/api/upload").body(form).unwrap_throw();
            read::<UploadResponse>(upload.send().await).await?.image_id
        }
    };
    let url = format!("/api/convert/{image_id}?width={width}");
    let art = read(Request::post(&url).send().await).await?;
    Ok((image_id, art))
}

enum Msg {
    Load(File),
    Resize(f64),
    Drawn(u32, Result<(String, ConvertResponse), String>),
    Copy,
    Copied(bool),
    Save(&'static str),
}

struct App {
    art: ConvertResponse,
    image_id: Option<String>,
    width: u32,
    status: Result<String, String>,
    busy: bool,
    photo: u32,
}

impl App {
    fn draw(&mut self, ctx: &Context<Self>, source: Source) {
        self.busy = true;
        let (photo, width) = (self.photo, self.width);
        ctx.link()
            .send_future(async move { Msg::Drawn(photo, draw(source, width).await) });
    }
}

impl Component for App {
    type Message = Msg;
    type Properties = ();

    fn create(_: &Context<Self>) -> Self {
        Self {
            art: ConvertResponse {
                ascii_art: include_str!("sample.txt").into(),
                width: 220,
                height: 130,
            },
            image_id: None,
            width: 220,
            status: Ok("Choose a photo or drop it anywhere on the page.".into()),
            busy: false,
            photo: 0,
        }
    }

    fn update(&mut self, ctx: &Context<Self>, msg: Msg) -> bool {
        match msg {
            Msg::Load(file) => {
                self.photo += 1;
                self.status = Ok("Drawing your photo...".into());
                self.draw(ctx, Source::File(file));
            }
            Msg::Resize(width) => {
                if width > 0.0 {
                    self.width = width.clamp(20.0, 500.0) as u32;
                }
                if let (false, Some(image_id)) = (self.busy, &self.image_id) {
                    self.draw(ctx, Source::Uploaded(image_id.clone()));
                }
            }
            Msg::Drawn(photo, _) if photo != self.photo => return false,
            Msg::Drawn(_, Err(message)) => {
                self.busy = false;
                self.status = Err(message);
            }
            Msg::Drawn(_, Ok((image_id, art))) => {
                self.busy = false;
                self.status = Ok(format!("{} × {} characters", art.width, art.height));
                if art.width != self.width {
                    self.draw(ctx, Source::Uploaded(image_id.clone()));
                }
                self.image_id = Some(image_id);
                self.art = art;
            }
            Msg::Copy => {
                let clipboard = window().unwrap_throw().navigator().clipboard();
                let copying = JsFuture::from(clipboard.write_text(&self.art.ascii_art));
                ctx.link()
                    .send_future(async move { Msg::Copied(copying.await.is_ok()) });
            }
            Msg::Copied(true) => self.status = Ok("Copied to the clipboard.".into()),
            Msg::Copied(false) => self.status = Err("The browser blocked copying.".into()),
            Msg::Save(format) => {
                download::save(&self.art, format);
                return false;
            }
        }
        true
    }

    fn view(&self, ctx: &Context<Self>) -> Html {
        let link = ctx.link();
        let on_drop = link.batch_callback(|e: DragEvent| {
            e.prevent_default();
            e.data_transfer()?.files()?.get(0).map(Msg::Load)
        });
        let on_choose = link.batch_callback(|e: Event| {
            let input: HtmlInputElement = e.target_unchecked_into();
            let file = input.files()?.get(0);
            input.set_value("");
            file.map(Msg::Load)
        });
        let on_slide = link.callback(|e: InputEvent| {
            let input: HtmlInputElement = e.target_unchecked_into();
            Msg::Resize(input.value_as_number())
        });
        let on_type = link.callback(|e: Event| {
            let input: HtmlInputElement = e.target_unchecked_into();
            Msg::Resize(input.value_as_number())
        });
        let (Ok(status) | Err(status)) = &self.status;
        let label = match self.image_id {
            Some(_) => "Your photo as ASCII art",
            None => "Girl with a Pearl Earring as ASCII art",
        };
        let photo = self.image_id.clone().unwrap_or_default();
        let size = format!("--cols: {}; --rows: {}", self.art.width, self.art.height);

        html! {
            <div
                class="page"
                ondragover={Callback::from(|e: DragEvent| e.prevent_default())}
                ondrop={on_drop}
            >
                <main aria-busy={self.busy.to_string()}>
                    <pre key={photo} role="img" aria-label={label} style={size}>
                        {for self.art.ascii_art.lines().map(|line| html! { <div>{line}</div> })}
                    </pre>
                </main>
                <footer>
                    <div class="about">
                        <h1>
                            {"ASCII Converter "}
                            <a href="https://github.com/0xataru" target="_blank">{"by Ataru"}</a>
                        </h1>
                        <p role="status" class={classes!(self.status.is_err().then_some("error"))}>
                            {status}
                        </p>
                    </div>
                    if self.image_id.is_some() {
                        <div class="width">
                            <label for="width">{"Width"}</label>
                            <input
                                id="width"
                                type="range"
                                min="20"
                                max="500"
                                step="10"
                                value={self.width.to_string()}
                                oninput={on_slide}
                            />
                            <input
                                type="number"
                                min="20"
                                max="500"
                                aria-label="Width in characters"
                                value={self.width.to_string()}
                                onchange={on_type}
                            />
                        </div>
                        <div class="formats" role="group" aria-label="Download">
                            <span>{"Download"}</span>
                            {for ["png", "svg", "html", "txt"].map(|format| html! {
                                <button onclick={link.callback(move |_| Msg::Save(format))}>
                                    {format.to_uppercase()}
                                </button>
                            })}
                        </div>
                        if window().unwrap_throw().is_secure_context() {
                            <button onclick={link.callback(|_| Msg::Copy)}>{"Copy"}</button>
                        }
                    }
                    <label class="choose">
                        {"Choose a photo"}
                        <input
                            type="file"
                            accept="image/jpeg,image/png,image/gif,image/webp,image/bmp"
                            onchange={on_choose}
                        />
                    </label>
                </footer>
            </div>
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    yew::Renderer::<App>::new().render();
}
