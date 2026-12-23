//! IPC commands. Each one parses input, calls the core and maps the error.

use std::{collections::HashMap, path::PathBuf};

use leadflow_core::{
    Actor, Error,
    crm::{
        self, BulkChange, Entity, ListQuery, Page,
        activities::{self, Activity, ActivityInput, Attachment},
        companies, contacts, csv_io, deals, leads,
        lookups::{self, CustomField, Named, Segment},
        overview::{self, Hit, Overview},
    },
    db,
    settings::{self, Settings},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::{AppState, StartupError};

#[derive(Serialize)]
pub struct IpcError {
    code: &'static str,
    message: String,
}

impl From<Error> for IpcError {
    fn from(error: Error) -> Self {
        // The user gets a readable message; the cause goes to the log only.
        if matches!(error, Error::Database(_) | Error::Migration(_) | Error::Io(_)) {
            tracing::error!(?error, "command failed");
        }
        Self { code: error.code(), message: error.to_string() }
    }
}

pub type Ipc<T> = Result<T, IpcError>;
pub type App<'a> = State<'a, AppState>;
pub const USER: Actor = Actor::User;

fn parse<T: DeserializeOwned>(input: Value) -> Ipc<T> {
    serde_json::from_value(input).map_err(|e| Error::invalid(format!("Invalid input: {e}")).into())
}

fn json<T: Serialize>(value: T) -> Ipc<Value> {
    serde_json::to_value(value).map_err(|e| Error::invalid(e.to_string()).into())
}

fn path(file: FilePath) -> Ipc<PathBuf> {
    file.into_path().map_err(|e| Error::invalid(e.to_string()).into())
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    startup_error: Option<String>,
}

#[tauri::command]
pub fn app_info(startup: State<'_, StartupError>) -> AppInfo {
    AppInfo { version: env!("CARGO_PKG_VERSION"), startup_error: startup.0.clone() }
}

#[tauri::command]
pub async fn settings_get(app: App<'_>) -> Ipc<Settings> {
    Ok(settings::get(&app.pool).await?)
}

#[tauri::command]
pub async fn settings_update(app: App<'_>, input: Settings) -> Ipc<Settings> {
    Ok(settings::update(&app.pool, &USER, input).await?)
}

#[tauri::command]
pub async fn records_list(app: App<'_>, entity: Entity, query: ListQuery) -> Ipc<Value> {
    let pool = &app.pool;
    match entity {
        Entity::Company => json(crm::list::<companies::Company>(pool, &query).await?),
        Entity::Contact => json(crm::list::<contacts::Contact>(pool, &query).await?),
        Entity::Lead => json(crm::list::<leads::Lead>(pool, &query).await?),
        Entity::Deal => json::<Page<deals::Deal>>(crm::list(pool, &query).await?),
    }
}

#[tauri::command]
pub async fn record_get(app: App<'_>, entity: Entity, id: String) -> Ipc<Value> {
    let pool = &app.pool;
    match entity {
        Entity::Company => json(crm::get::<companies::Company>(pool, &id).await?),
        Entity::Contact => json(crm::get::<contacts::Contact>(pool, &id).await?),
        Entity::Lead => json(crm::get::<leads::Lead>(pool, &id).await?),
        Entity::Deal => json(crm::get::<deals::Deal>(pool, &id).await?),
    }
}

/// Creates the record, or replaces it when `id` is given. Returns its id.
#[tauri::command]
pub async fn record_save(app: App<'_>, entity: Entity, id: Option<String>, input: Value) -> Ipc<String> {
    let mut tx = db::write_tx(&app.pool).await?;
    let id = id.as_deref();
    let id = match entity {
        Entity::Company => companies::save(&mut tx, &USER, id, &parse(input)?).await?,
        Entity::Contact => contacts::save(&mut tx, &USER, id, &parse(input)?).await?,
        Entity::Lead => leads::save(&mut tx, &USER, id, &parse(input)?).await?,
        Entity::Deal => deals::save(&mut tx, &USER, id, &parse(input)?).await?,
    };
    tx.commit().await.map_err(Error::from)?;
    Ok(id)
}

#[tauri::command]
pub async fn record_custom_values(app: App<'_>, id: String) -> Ipc<HashMap<String, String>> {
    Ok(lookups::custom_values(&app.pool, &id).await?)
}

#[tauri::command]
pub async fn records_bulk(app: App<'_>, entity: Entity, ids: Vec<String>, change: BulkChange) -> Ipc<u64> {
    let (changed, files) = crm::bulk(&app.pool, &USER, entity, &ids, &change).await?;
    activities::remove_files(&app.data_dir.join("attachments"), &files).await;
    Ok(changed)
}

#[tauri::command]
pub async fn stages_list(app: App<'_>) -> Ipc<Vec<deals::Stage>> {
    Ok(deals::stages(&app.pool).await?)
}

#[tauri::command]
pub async fn stages_save(app: App<'_>, stages: Vec<deals::StageInput>) -> Ipc<Vec<deals::Stage>> {
    Ok(deals::save_stages(&app.pool, &USER, &stages).await?)
}

#[tauri::command]
pub async fn stage_totals(app: App<'_>) -> Ipc<Vec<deals::StageTotal>> {
    Ok(deals::stage_totals(&app.pool).await?)
}

#[derive(Serialize)]
pub struct Lookups {
    sources: Vec<Named>,
    tags: Vec<Named>,
    custom_fields: Vec<CustomField>,
}

#[tauri::command]
pub async fn lookups_get(app: App<'_>) -> Ipc<Lookups> {
    Ok(Lookups {
        sources: lookups::sources(&app.pool).await?,
        tags: lookups::tags(&app.pool).await?,
        custom_fields: lookups::custom_fields(&app.pool).await?,
    })
}

#[tauri::command]
pub async fn custom_field_create(app: App<'_>, entity: Entity, name: String, kind: String) -> Ipc<()> {
    Ok(lookups::create_custom_field(&app.pool, &USER, entity, &name, &kind).await?)
}

#[tauri::command]
pub async fn custom_field_delete(app: App<'_>, id: String) -> Ipc<()> {
    Ok(lookups::delete_custom_field(&app.pool, &USER, &id).await?)
}

#[tauri::command]
pub async fn segments_list(app: App<'_>, entity: Entity) -> Ipc<Vec<Segment>> {
    Ok(lookups::segments(&app.pool, entity).await?)
}

#[tauri::command]
pub async fn segment_save(app: App<'_>, entity: Entity, name: String, filter: String) -> Ipc<()> {
    Ok(lookups::save_segment(&app.pool, entity, &name, &filter).await?)
}

#[tauri::command]
pub async fn segment_delete(app: App<'_>, id: String) -> Ipc<()> {
    Ok(lookups::delete_segment(&app.pool, &id).await?)
}

#[tauri::command]
pub async fn activity_timeline(app: App<'_>, entity: Entity, id: String) -> Ipc<Vec<Activity>> {
    Ok(activities::timeline(&app.pool, entity, &id, 200).await?)
}

#[tauri::command]
pub async fn activity_recent(app: App<'_>) -> Ipc<Vec<Activity>> {
    Ok(activities::recent(&app.pool, 100).await?)
}

#[tauri::command]
pub async fn tasks_open(app: App<'_>) -> Ipc<Vec<Activity>> {
    Ok(activities::open_tasks(&app.pool, 200).await?)
}

#[tauri::command]
pub async fn activity_add(app: App<'_>, input: ActivityInput) -> Ipc<()> {
    Ok(activities::add(&app.pool, &USER, &input).await?)
}

#[tauri::command]
pub async fn activity_delete(app: App<'_>, id: String) -> Ipc<()> {
    Ok(activities::delete(&app.pool, &USER, &id).await?)
}

#[tauri::command]
pub async fn task_set_done(app: App<'_>, id: String, done: bool) -> Ipc<()> {
    Ok(activities::set_task_done(&app.pool, &id, done).await?)
}

#[tauri::command]
pub async fn attachments_list(app: App<'_>, entity: Entity, id: String) -> Ipc<Vec<Attachment>> {
    Ok(activities::attachments(&app.pool, entity, &id).await?)
}

/// Returns false when the user cancels the file dialog, as do the commands below.
#[tauri::command]
pub async fn attachment_add(handle: AppHandle, app: App<'_>, entity: Entity, id: String) -> Ipc<bool> {
    let Some(file) = handle.dialog().file().blocking_pick_file() else { return Ok(false) };
    activities::attach(&app.pool, &USER, &app.data_dir.join("attachments"), entity, &id, &path(file)?).await?;
    Ok(true)
}

#[tauri::command]
pub async fn attachment_save_as(handle: AppHandle, app: App<'_>, id: String) -> Ipc<bool> {
    let name = activities::attachment_name(&app.pool, &id).await?;
    let Some(file) = handle.dialog().file().set_file_name(name).blocking_save_file() else { return Ok(false) };
    // `id` matched a row above, so it is a generated name and not a path.
    std::fs::copy(app.data_dir.join("attachments").join(&id), path(file)?).map_err(Error::from)?;
    Ok(true)
}

#[tauri::command]
pub async fn attachment_delete(app: App<'_>, id: String) -> Ipc<()> {
    Ok(activities::delete_attachment(&app.pool, &USER, &app.data_dir.join("attachments"), &id).await?)
}

#[tauri::command]
pub async fn csv_pick(handle: AppHandle, app: App<'_>, entity: Entity) -> Ipc<Option<csv_io::Preview>> {
    let picked = handle.dialog().file().add_filter("CSV", &["csv", "tsv", "txt"]).blocking_pick_file();
    let Some(file) = picked else { return Ok(None) };
    let file = path(file)?;
    let preview = csv_io::preview(entity, &file)?;
    *app.import_file.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
    Ok(Some(preview))
}

#[tauri::command]
pub async fn csv_import(
    app: App<'_>,
    entity: Entity,
    mapping: Vec<Option<String>>,
    create_leads: bool,
) -> Ipc<csv_io::Report> {
    let file = app.import_file.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let file = file.ok_or_else(|| Error::invalid("Choose a CSV file first."))?;
    Ok(csv_io::import(&app.pool, &USER, entity, &file, &mapping, create_leads).await?)
}

/// Returns the number of exported records, or nothing when cancelled.
#[tauri::command]
pub async fn csv_export(handle: AppHandle, app: App<'_>, entity: Entity, query: ListQuery) -> Ipc<Option<usize>> {
    let name = format!("{}.csv", entity.table());
    let picked = handle.dialog().file().add_filter("CSV", &["csv"]).set_file_name(name).blocking_save_file();
    let Some(file) = picked else { return Ok(None) };
    let (pool, file) = (&app.pool, path(file)?);
    Ok(Some(match entity {
        Entity::Company => csv_io::export::<companies::Company>(pool, &USER, &query, &file).await?,
        Entity::Contact => csv_io::export::<contacts::Contact>(pool, &USER, &query, &file).await?,
        Entity::Lead => csv_io::export::<leads::Lead>(pool, &USER, &query, &file).await?,
        Entity::Deal => csv_io::export::<deals::Deal>(pool, &USER, &query, &file).await?,
    }))
}

#[tauri::command]
pub async fn overview_get(app: App<'_>) -> Ipc<Overview> {
    Ok(overview::overview(&app.pool).await?)
}

#[tauri::command]
pub async fn search(app: App<'_>, term: String) -> Ipc<Vec<Hit>> {
    Ok(overview::search(&app.pool, &term).await?)
}
