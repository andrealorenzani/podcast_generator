// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The JSON API. Handlers only translate: the work is in [`crate::app`].

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::multipart::{Multipart, MultipartError};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::Server;
use crate::actors::ActorInput;
use crate::app::App;
use crate::cost::RentalInput;
use crate::episode::EpisodeChange;
use crate::error::{Error, Result};
use crate::imports;
use crate::recording::Subject;
use crate::settings::SettingsChange;
use crate::store::parse_id;
use crate::text::{self, Format, Language};
use crate::training::{self, TrainingInput};
use crate::voices::Consent;

pub(super) struct ApiError(Error);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::Refused(_) | Error::Cancelled => StatusCode::CONFLICT,
            Error::Cloud(_) => StatusCode::BAD_GATEWAY,
            Error::Failed(_) | Error::Io(_) | Error::Json(_) | Error::Wav(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(json!({"error": self.0.to_string()}))).into_response()
    }
}

type Answer = std::result::Result<Json<Value>, ApiError>;

/// Runs a blocking call of the application away from the server threads.
async fn blocking<T: Send + 'static>(
    server: &Server,
    work: impl FnOnce(Arc<App>) -> Result<T> + Send + 'static,
) -> std::result::Result<T, ApiError> {
    let app = server.app.clone();
    tokio::task::spawn_blocking(move || work(app))
        .await
        .map_err(|_| ApiError(crate::error::failed("internal error")))?
        .map_err(ApiError)
}

async fn call<T: serde::Serialize + Send + 'static>(
    server: &Server,
    work: impl FnOnce(Arc<App>) -> Result<T> + Send + 'static,
) -> Answer {
    let value = blocking(server, work).await?;
    serde_json::to_value(value)
        .map(Json)
        .map_err(|e| ApiError(e.into()))
}

fn id(text: &str) -> std::result::Result<Uuid, ApiError> {
    parse_id(text).map_err(ApiError)
}

/// Sends a file of the data folder; `download` makes the browser save it.
async fn file(
    server: &Server,
    download: Option<&'static str>,
    find: impl FnOnce(Arc<App>) -> Result<PathBuf> + Send + 'static,
) -> std::result::Result<Response, ApiError> {
    let bytes = blocking(server, |app| Ok(std::fs::read(find(app)?)?))
        .await
        .map_err(|e| match e.0 {
            Error::Io(_) => ApiError(Error::NotFound("the file does not exist".into())),
            other => ApiError(other),
        })?;
    let kind = match download.and_then(|n| n.rsplit_once('.')).map(|(_, e)| e) {
        Some("mp3") => "audio/mpeg",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "audio/wav",
    };
    Ok(match download {
        Some(name) => (
            [
                (header::CONTENT_TYPE, kind.to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{name}\""),
                ),
            ],
            bytes,
        )
            .into_response(),
        None => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
    })
}

type Audio = std::result::Result<Response, ApiError>;

pub(super) fn routes() -> Router<Server> {
    Router::new()
        .route("/state", get(state))
        .route("/settings", put(settings))
        .route("/key", put(set_key).delete(delete_key))
        .route("/credit", get(credit))
        .route("/disk", get(disk))
        .route("/install", post(install))
        .route("/speed-check", post(speed_check))
        .route("/launcher", post(launcher))
        .route("/quit", post(quit))
        .route("/actors", post(add_actor))
        .route("/actors/{id}", put(update_actor).delete(remove_actor))
        .route("/actors/{id}/preview", post(preview).get(preview_audio))
        .route("/parse", post(parse))
        .route("/new-turn", post(new_turn))
        .route("/rename-text", post(rename_text))
        .route("/episodes", post(create_episode))
        .route("/episodes/{id}", get(episode).put(save_episode))
        .route("/episodes/{id}/options", get(encode_options))
        .route("/episodes/{id}/encode", post(encode))
        .route("/episodes/{id}/lines", get(lines))
        .route("/episodes/{id}/lines/{n}/audio", get(line_audio))
        .route("/episodes/{id}/lines/{n}/redo", post(redo))
        .route("/episodes/{id}/export/{kind}", get(export_episode))
        .route("/episodes/{id}/offers", post(render_offers))
        .route("/episodes/{id}/cloud-quote", post(cloud_quote))
        .route("/cloud-render", post(cloud_render))
        .route("/devices", get(devices))
        .route("/recordings", post(create_recording))
        .route("/recordings/level", get(level))
        .route("/recordings/stop", post(stop_recording))
        .route("/recordings/{id}/start", post(start_recording))
        .route("/recordings/{id}/{lang}", get(sentences))
        .route("/recordings/{id}/{lang}/{sentence}/audio", get(take_audio))
        .route("/training/start", post(start_training))
        .route("/training/{id}/check", get(check_training))
        .route("/training/{id}/offers", post(training_offers))
        .route("/training/{id}/quote", post(training_quote))
        .route("/training/{id}/candidates", get(candidates))
        .route("/training/{id}/candidates/{checkpoint}/{n}", get(sample))
        .route("/training/{id}/choose", post(choose))
        .route("/voices/import", post(import_voice))
        .route("/voices/{id}", delete(remove_voice))
        .route("/voices/{id}/export", post(export_voice))
        .route("/voices/{id}/missing", get(missing_list))
        .route(
            "/voices/{id}/imports/{lang}",
            get(imported)
                .post(upload_import)
                .layer(DefaultBodyLimit::max(IMPORT_BODY_LIMIT)),
        )
        .route("/voices/{id}/imports/{lang}/{item}", delete(discard_import))
        .route(
            "/voices/{id}/imports/{lang}/{item}/process",
            post(process_import),
        )
        .route(
            "/voices/{id}/imports/{lang}/{item}/assign",
            post(assign_import),
        )
        .route(
            "/voices/{id}/imports/{lang}/{item}/audio",
            get(import_audio),
        )
        .route("/jobs", get(jobs))
        .route("/jobs/{id}", get(job))
        .route("/jobs/{id}/cancel", post(cancel_job))
        .route("/jobs/{id}/resume", post(resume_job))
        .route("/instances", get(instances))
        .route("/instances/{id}/destroy", post(destroy_instance))
        .route("/catch-up", post(catch_up))
        .route("/costs", get(costs))
        .route("/lost", get(lost))
        .route("/lost/{job}/dismiss", post(dismiss_lost))
}

async fn state(State(s): State<Server>) -> Answer {
    call(&s, |app| app.overview()).await
}

async fn settings(State(s): State<Server>, Json(change): Json<SettingsChange>) -> Answer {
    call(&s, |app| {
        app.change_settings(change)?;
        Ok(app.settings_view())
    })
    .await
}

#[derive(Deserialize)]
struct KeyInput {
    key: String,
}

async fn set_key(State(s): State<Server>, Json(input): Json<KeyInput>) -> Answer {
    call(&s, move |app| app.keys.set(&input.key)).await
}

async fn delete_key(State(s): State<Server>) -> Answer {
    call(&s, |app| app.keys.delete()).await
}

async fn credit(State(s): State<Server>) -> Answer {
    call(&s, |app| app.credit()).await
}

async fn disk(State(s): State<Server>) -> Answer {
    call(&s, |app| {
        Ok(json!({"disk": app.disk(), "speed": app.speed()}))
    })
    .await
}

async fn install(State(s): State<Server>) -> Answer {
    call(&s, |app| app.install()).await
}

async fn speed_check(State(s): State<Server>) -> Answer {
    call(&s, |app| app.speed_check()).await
}

async fn launcher(State(s): State<Server>) -> Answer {
    call(&s, |app| app.create_launcher(&std::env::current_exe()?)).await
}

async fn quit(State(s): State<Server>) -> Answer {
    s.quit.notify_one();
    Ok(Json(Value::Null))
}

async fn add_actor(State(s): State<Server>, Json(input): Json<ActorInput>) -> Answer {
    call(&s, move |app| app.add_actor(&input)).await
}

async fn update_actor(
    State(s): State<Server>,
    Path(actor): Path<String>,
    Json(input): Json<ActorInput>,
) -> Answer {
    let actor = id(&actor)?;
    call(&s, move |app| {
        Ok(json!({"renamed_from": app.update_actor(actor, &input)?}))
    })
    .await
}

async fn remove_actor(State(s): State<Server>, Path(actor): Path<String>) -> Answer {
    let actor = id(&actor)?;
    call(&s, move |app| app.remove_actor(actor)).await
}

async fn preview(State(s): State<Server>, Path(actor): Path<String>) -> Answer {
    let actor = id(&actor)?;
    call(&s, move |app| app.preview_actor(actor)).await
}

async fn preview_audio(State(s): State<Server>, Path(actor): Path<String>) -> Audio {
    let actor = id(&actor)?;
    file(&s, None, move |app| Ok(app.preview_file(actor))).await
}

#[derive(Deserialize)]
struct TextInput {
    text: String,
    #[serde(default)]
    format: Option<Format>,
}

async fn parse(State(s): State<Server>, Json(input): Json<TextInput>) -> Answer {
    call(&s, move |app| {
        let parsed = app.parse(&input.text, input.format);
        let seconds = parsed.estimated_seconds();
        let mut value = serde_json::to_value(&parsed)?;
        value["estimated_seconds"] = json!(seconds);
        value["overlaps"] = json!(parsed.count(text::Link::Overlap));
        value["interruptions"] = json!(parsed.count(text::Link::Interrupt));
        Ok(value)
    })
    .await
}

#[derive(Deserialize)]
struct NewTurn {
    text: String,
    format: Format,
    actor: String,
}

async fn new_turn(State(s): State<Server>, Json(input): Json<NewTurn>) -> Answer {
    call(&s, move |app| {
        let config = app.config.get();
        let actor = config
            .actors
            .by_name(&input.actor)
            .ok_or_else(|| Error::NotFound("no such actor".into()))?;
        let (text, cursor) = text::insert_turn(&input.text, input.format, &actor.name);
        Ok(json!({"text": text, "cursor": cursor}))
    })
    .await
}

#[derive(Deserialize)]
struct Rename {
    text: String,
    format: Format,
    old: String,
    new: String,
}

async fn rename_text(State(s): State<Server>, Json(input): Json<Rename>) -> Answer {
    call(&s, move |_| {
        crate::actors::validate_name(&input.new)?;
        crate::actors::validate_name(&input.old)?;
        let (text, count) = text::rename_in_text(&input.text, input.format, &input.old, &input.new);
        Ok(json!({"text": text, "count": count}))
    })
    .await
}

#[derive(Deserialize)]
struct NewEpisode {
    #[serde(default)]
    title: String,
    #[serde(default)]
    language: Language,
}

async fn create_episode(State(s): State<Server>, Json(input): Json<NewEpisode>) -> Answer {
    call(&s, move |app| {
        app.create_episode(&input.title, input.language)
    })
    .await
}

async fn episode(State(s): State<Server>, Path(episode): Path<String>) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.episode_text(episode)).await
}

async fn save_episode(
    State(s): State<Server>,
    Path(episode): Path<String>,
    Json(change): Json<EpisodeChange>,
) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.save_episode(episode, &change)).await
}

async fn encode_options(State(s): State<Server>, Path(episode): Path<String>) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.encode_options(episode)).await
}

async fn encode(State(s): State<Server>, Path(episode): Path<String>) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.encode_local(episode)).await
}

async fn lines(State(s): State<Server>, Path(episode): Path<String>) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.lines(episode)).await
}

async fn line_audio(State(s): State<Server>, Path((episode, n)): Path<(String, usize)>) -> Audio {
    let episode = id(&episode)?;
    file(&s, None, move |app| app.line_audio(episode, n)).await
}

async fn redo(State(s): State<Server>, Path((episode, n)): Path<(String, usize)>) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.redo_line(episode, n)).await
}

async fn export_episode(
    State(s): State<Server>,
    Path((episode, kind)): Path<(String, String)>,
) -> Audio {
    let episode = id(&episode)?;
    let name = match kind.as_str() {
        "mp3" => "episode.mp3",
        "notes" => "notes.txt",
        _ => "episode.wav",
    };
    file(&s, Some(name), move |app| app.export_file(episode, &kind)).await
}

async fn render_offers(
    State(s): State<Server>,
    Path(episode): Path<String>,
    Json(input): Json<RentalInput>,
) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.render_offers(episode, &input)).await
}

async fn cloud_quote(
    State(s): State<Server>,
    Path(episode): Path<String>,
    Json(input): Json<RentalInput>,
) -> Answer {
    let episode = id(&episode)?;
    call(&s, move |app| app.cloud_quote(episode, &input)).await
}

#[derive(Deserialize)]
struct Confirmation {
    quote_id: Uuid,
    #[serde(default)]
    accept_upload_notice: bool,
}

async fn cloud_render(State(s): State<Server>, Json(c): Json<Confirmation>) -> Answer {
    call(&s, move |app| {
        app.cloud_encode(c.quote_id, c.accept_upload_notice)
    })
    .await
}

async fn devices(State(s): State<Server>) -> Answer {
    call(&s, |app| app.devices()).await
}

#[derive(Deserialize)]
struct NewRecording {
    name: String,
    owner: bool,
    #[serde(default)]
    consent: Option<Consent>,
}

async fn create_recording(State(s): State<Server>, Json(input): Json<NewRecording>) -> Answer {
    call(&s, move |app| {
        app.create_recording(&input.name, input.owner, input.consent)
    })
    .await
}

#[derive(Deserialize)]
struct StartRecording {
    language: Language,
    sentence: String,
    device: String,
    channel: u16,
}

async fn start_recording(
    State(s): State<Server>,
    Path(set): Path<String>,
    Json(input): Json<StartRecording>,
) -> Answer {
    let set = id(&set)?;
    call(&s, move |app| {
        let subject = Subject {
            set,
            language: input.language,
            sentence: input.sentence,
        };
        app.start_recording(&input.device, input.channel, subject)
    })
    .await
}

async fn level(State(s): State<Server>) -> Answer {
    call(&s, |app| Ok(app.recorder.level())).await
}

async fn stop_recording(State(s): State<Server>) -> Answer {
    call(&s, |app| app.stop_recording()).await
}

/// Room for the largest recording and the wrapping of the form.
const IMPORT_BODY_LIMIT: usize = imports::MAX_UPLOAD_BYTES as usize + 64 * 1024;

async fn missing_list(State(s): State<Server>, Path(voice): Path<String>) -> Audio {
    let voice = id(&voice)?;
    let text = blocking(&s, move |app| app.missing_list(voice)).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"to-record.txt\"",
            ),
        ],
        text,
    )
        .into_response())
}

async fn imported(State(s): State<Server>, Path((set, lang)): Path<(String, String)>) -> Answer {
    let (set, lang) = (id(&set)?, language(&lang)?);
    call(&s, move |app| app.imported(set, lang)).await
}

fn broken_upload(error: MultipartError) -> ApiError {
    ApiError(crate::error::invalid(
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            "the file is larger than 512 MB: split it into smaller files".to_string()
        } else {
            format!("the upload failed: {}", error.body_text())
        },
    ))
}

/// Receives one audio file, a piece at a time, and starts processing it.
async fn upload_import(
    State(s): State<Server>,
    Path((set, lang)): Path<(String, String)>,
    mut form: Multipart,
) -> Answer {
    let (set, lang) = (id(&set)?, language(&lang)?);
    let mut field = form
        .next_field()
        .await
        .map_err(broken_upload)?
        .ok_or_else(|| ApiError(crate::error::invalid("choose an audio file")))?;
    let name = field.file_name().unwrap_or("recording").to_string();
    let mut upload = blocking(&s, move |app| app.begin_import(set, lang)).await?;
    while let Some(chunk) = field.chunk().await.map_err(broken_upload)? {
        upload = blocking(&s, move |_| {
            upload.write(&chunk)?;
            Ok(upload)
        })
        .await?;
    }
    call(&s, move |app| {
        let item = upload.finish(&name)?;
        app.process_import(item.id)
    })
    .await
}

type ImportPath = Path<(String, String, String)>;

fn import_ids(
    (set, lang, item): (String, String, String),
) -> std::result::Result<(Uuid, Language, Uuid), ApiError> {
    Ok((id(&set)?, language(&lang)?, id(&item)?))
}

async fn process_import(State(s): State<Server>, Path(path): ImportPath) -> Answer {
    let (_, _, item) = import_ids(path)?;
    call(&s, move |app| app.process_import(item)).await
}

#[derive(Deserialize)]
struct Assignment {
    sentence: String,
}

async fn assign_import(
    State(s): State<Server>,
    Path(path): ImportPath,
    Json(body): Json<Assignment>,
) -> Answer {
    let (set, lang, item) = import_ids(path)?;
    call(&s, move |app| {
        app.assign_import(set, lang, item, &body.sentence)
    })
    .await
}

async fn discard_import(State(s): State<Server>, Path(path): ImportPath) -> Answer {
    let (set, lang, item) = import_ids(path)?;
    call(&s, move |app| app.discard_import(set, lang, item)).await
}

async fn import_audio(State(s): State<Server>, Path(path): ImportPath) -> Audio {
    let (set, lang, item) = import_ids(path)?;
    file(&s, None, move |app| app.import_audio(set, lang, item)).await
}

async fn lost(State(s): State<Server>) -> Answer {
    call(&s, |app| app.lost_results()).await
}

async fn dismiss_lost(State(s): State<Server>, Path(job): Path<String>) -> Answer {
    let job = id(&job)?;
    call(&s, move |app| app.dismiss_lost(job)).await
}

fn language(code: &str) -> std::result::Result<Language, ApiError> {
    match code {
        "it" => Ok(Language::It),
        "en" => Ok(Language::En),
        _ => Err(ApiError(Error::NotFound("only 'it' and 'en' exist".into()))),
    }
}

async fn sentences(State(s): State<Server>, Path((set, lang)): Path<(String, String)>) -> Answer {
    let (set, lang) = (id(&set)?, language(&lang)?);
    call(&s, move |app| app.sentences(set, lang)).await
}

async fn take_audio(
    State(s): State<Server>,
    Path((set, lang, sentence)): Path<(String, String, String)>,
) -> Audio {
    let (set, lang) = (id(&set)?, language(&lang)?);
    file(&s, None, move |app| app.take_audio(set, lang, &sentence)).await
}

#[derive(Deserialize)]
struct Languages {
    /// Comma-separated codes, e.g. `it,en`; both when absent.
    languages: Option<String>,
}

async fn check_training(
    State(s): State<Server>,
    Path(voice): Path<String>,
    Query(query): Query<Languages>,
) -> Answer {
    let voice = id(&voice)?;
    let chosen = query
        .languages
        .map(|list| {
            list.split(',')
                .map(language)
                .collect::<std::result::Result<Vec<_>, _>>()
        })
        .transpose()?;
    call(&s, move |app| {
        let languages = training::chosen_languages(chosen.as_deref())?;
        training::check(&app.data, voice, &languages)
    })
    .await
}

async fn training_offers(
    State(s): State<Server>,
    Path(voice): Path<String>,
    Json(input): Json<TrainingInput>,
) -> Answer {
    let voice = id(&voice)?;
    call(&s, move |app| app.training_offers(voice, &input)).await
}

async fn training_quote(
    State(s): State<Server>,
    Path(voice): Path<String>,
    Json(input): Json<TrainingInput>,
) -> Answer {
    let voice = id(&voice)?;
    call(&s, move |app| app.training_quote(voice, &input)).await
}

async fn start_training(State(s): State<Server>, Json(c): Json<Confirmation>) -> Answer {
    call(&s, move |app| {
        app.start_training(c.quote_id, c.accept_upload_notice)
    })
    .await
}

async fn candidates(State(s): State<Server>, Path(voice): Path<String>) -> Answer {
    let voice = id(&voice)?;
    call(&s, move |app| training::load_candidates(&app.data, voice)).await
}

async fn sample(
    State(s): State<Server>,
    Path((voice, checkpoint, n)): Path<(String, String, usize)>,
) -> Audio {
    let voice = id(&voice)?;
    file(&s, None, move |app| {
        training::sample_path(&app.data, voice, &checkpoint, n)
    })
    .await
}

#[derive(Deserialize)]
struct Choice {
    checkpoint: String,
    #[serde(default)]
    actor_id: Option<Uuid>,
}

async fn choose(
    State(s): State<Server>,
    Path(voice): Path<String>,
    Json(choice): Json<Choice>,
) -> Answer {
    let voice = id(&voice)?;
    call(&s, move |app| {
        app.choose_voice(voice, &choice.checkpoint, choice.actor_id)
    })
    .await
}

#[derive(Deserialize)]
struct Import {
    file: String,
    #[serde(default)]
    consent: Option<Consent>,
}

async fn import_voice(State(s): State<Server>, Json(input): Json<Import>) -> Answer {
    call(&s, move |app| app.import_voice(&input.file, input.consent)).await
}

async fn remove_voice(State(s): State<Server>, Path(voice): Path<String>) -> Answer {
    let voice = id(&voice)?;
    call(&s, move |app| app.remove_voice(voice)).await
}

#[derive(Deserialize)]
struct Folder {
    folder: String,
}

async fn export_voice(
    State(s): State<Server>,
    Path(voice): Path<String>,
    Json(input): Json<Folder>,
) -> Answer {
    let voice = id(&voice)?;
    call(&s, move |app| app.export_voice(voice, &input.folder)).await
}

async fn jobs(State(s): State<Server>) -> Answer {
    call(&s, |app| Ok(app.jobs.list())).await
}

async fn job(State(s): State<Server>, Path(job): Path<String>) -> Answer {
    let job = id(&job)?;
    call(&s, move |app| app.jobs.get(job)).await
}

async fn cancel_job(State(s): State<Server>, Path(job): Path<String>) -> Answer {
    let job = id(&job)?;
    call(&s, move |app| app.cancel_job(job)).await
}

async fn resume_job(State(s): State<Server>, Path(job): Path<String>) -> Answer {
    let job = id(&job)?;
    call(&s, move |app| app.resume_job(job)).await
}

async fn instances(State(s): State<Server>) -> Answer {
    call(&s, |app| app.instances()).await
}

async fn destroy_instance(State(s): State<Server>, Path(instance): Path<u64>) -> Answer {
    call(&s, move |app| app.destroy_instance(instance)).await
}

async fn catch_up(State(s): State<Server>) -> Answer {
    call(&s, |app| app.catch_up()).await
}

async fn costs(State(s): State<Server>) -> Answer {
    call(&s, |app| app.costs()).await
}
