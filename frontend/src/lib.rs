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

impl ConvertResponse {
    fn characters(&self) -> String {
        format!("{} × {} characters", self.width, self.height)
    }

    fn ratio(&self) -> f64 {
        f64::from(self.height) * 2.0 / f64::from(self.width)
    }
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

async fn draw(source: Source, characters: u32) -> Result<(String, ConvertResponse), String> {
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
    let url = format!("/api/convert/{image_id}?width={characters}");
    let art = read(Request::post(&url).send().await).await?;
    Ok((image_id, art))
}

enum Msg {
    Load(File),
    Characters(u32),
    Width(f64),
    Drawn(u32, Result<(String, ConvertResponse), String>),
    Copy,
    Copied(bool),
    Save(&'static str),
}

struct App {
    art: ConvertResponse,
    image_id: Option<String>,
    characters: u32,
    width: f64,
    status: Result<String, String>,
    busy: bool,
    photo: u32,
}

impl App {
    fn draw(&mut self, ctx: &Context<Self>, source: Source) {
        self.busy = true;
        let (photo, characters) = (self.photo, self.characters);
        ctx.link()
            .send_future(async move { Msg::Drawn(photo, draw(source, characters).await) });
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
            characters: 220,
            width: 2000.0,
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
            Msg::Characters(characters) => {
                self.characters = characters;
                if let (false, Some(image_id)) = (self.busy, &self.image_id) {
                    self.draw(ctx, Source::Uploaded(image_id.clone()));
                }
            }
            Msg::Width(width) => {
                if width > 0.0 {
                    self.width = width;
                    let (most, height) = download::size(&self.art, width);
                    self.status = Ok(if most < width.round() {
                        format!("The maximum is {most} × {height} px.")
                    } else {
                        self.art.characters()
                    });
                }
            }
            Msg::Drawn(photo, _) if photo != self.photo => return false,
            Msg::Drawn(_, Err(message)) => {
                self.busy = false;
                self.status = Err(message);
            }
            Msg::Drawn(_, Ok((image_id, art))) => {
                self.busy = false;
                self.status = Ok(art.characters());
                if art.width != self.characters {
                    self.draw(ctx, Source::Uploaded(image_id.clone()));
                }
                self.image_id = Some(image_id);
                self.art = art;
            }
            Msg::Copy => {
                let (window, link) = (window().unwrap_throw(), ctx.link());
                let text = &self.art.ascii_art;
                if window.is_secure_context() {
                    let copying = JsFuture::from(window.navigator().clipboard().write_text(text));
                    link.send_future(async move { Msg::Copied(copying.await.is_ok()) });
                } else {
                    link.send_message(Msg::Copied(download::copy_without_https(text)));
                }
            }
            Msg::Copied(true) => self.status = Ok("Copied to the clipboard.".into()),
            Msg::Copied(false) => self.status = Err("The browser blocked copying.".into()),
            Msg::Save(format) => {
                download::save(&self.art, self.width, format);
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
            Msg::Characters(input.value_as_number() as u32)
        });
        let (Ok(status) | Err(status)) = &self.status;
        let label = match self.image_id {
            Some(_) => "Your photo as ASCII art",
            None => "Girl with a Pearl Earring as ASCII art",
        };
        let photo = self.image_id.clone().unwrap_or_default();
        let (width, height) = download::size(&self.art, self.width);
        let (columns, rows) = (self.art.width, self.art.height);
        let style = format!("--cols: {columns}; --rows: {rows}; --width: {width}px");
        let sides = [("Width", width, 1.0), ("Height", height, self.art.ratio())];

        html! {
            <div
                class="page"
                ondragover={Callback::from(|e: DragEvent| e.prevent_default())}
                ondrop={on_drop}
            >
                <main aria-busy={self.busy.to_string()}>
                    <pre key={photo} role="img" aria-label={label} {style}>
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
                        <div class="characters">
                            <label for="characters">{"Characters"}</label>
                            <input
                                id="characters"
                                type="range"
                                min="20"
                                max="500"
                                step="10"
                                value={self.characters.to_string()}
                                oninput={on_slide}
                            />
                        </div>
                        <div class="size" role="group" aria-label="Size in pixels">
                            {for sides.map(|(name, value, ratio)| html! {
                                <label>
                                    {name}
                                    <input
                                        type="number"
                                        min="1"
                                        value={value.to_string()}
                                        onchange={link.callback(move |e: Event| {
                                            let input: HtmlInputElement = e.target_unchecked_into();
                                            Msg::Width(input.value_as_number() / ratio)
                                        })}
                                    />
                                </label>
                            })}
                            {"px"}
                        </div>
                        <div class="formats" role="group" aria-label="Download">
                            <span>{"Download"}</span>
                            {for ["png", "svg", "html", "txt"].map(|format| html! {
                                <button onclick={link.callback(move |_| Msg::Save(format))}>
                                    {format.to_uppercase()}
                                </button>
                            })}
                        </div>
                        <button onclick={link.callback(|_| Msg::Copy)}>{"Copy"}</button>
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
