//! IPC commands for AI providers and models. No command ever returns a key.

use leadflow_core::{
    CancellationToken,
    ai::{
        ChatEvent, ChatRequest, Message, RemoteModel, StopReason, Usage, client,
        providers::{self, Model, ModelInput, Provider, ProviderInput, UsageSummary},
    },
};
use serde::Serialize;
use tauri::ipc::Channel;

use crate::commands::{App, Ipc, USER};

#[tauri::command]
pub async fn providers_list(app: App<'_>) -> Ipc<Vec<Provider>> {
    Ok(providers::list(&app.pool).await?)
}

#[tauri::command]
pub async fn provider_save(app: App<'_>, id: Option<String>, input: ProviderInput) -> Ipc<String> {
    Ok(providers::save(&app.pool, &app.secrets, &USER, id.as_deref(), input).await?)
}

#[tauri::command]
pub async fn provider_delete(app: App<'_>, id: String) -> Ipc<()> {
    Ok(providers::delete(&app.pool, &app.secrets, &USER, &id).await?)
}

/// Checks the connection and returns the models on offer.
#[tauri::command]
pub async fn provider_test(app: App<'_>, id: String) -> Ipc<Vec<RemoteModel>> {
    Ok(providers::test(&app.pool, &app.secrets, &id).await?)
}

#[tauri::command]
pub async fn models_list(app: App<'_>) -> Ipc<Vec<Model>> {
    Ok(providers::models(&app.pool).await?)
}

#[tauri::command]
pub async fn model_save(app: App<'_>, id: Option<String>, input: ModelInput) -> Ipc<String> {
    Ok(providers::save_model(&app.pool, &USER, id.as_deref(), &input).await?)
}

#[tauri::command]
pub async fn model_delete(app: App<'_>, id: String) -> Ipc<()> {
    Ok(providers::delete_model(&app.pool, &USER, &id).await?)
}

#[tauri::command]
pub async fn model_set_default(app: App<'_>, id: String) -> Ipc<()> {
    Ok(providers::set_default_model(&app.pool, &USER, &id).await?)
}

#[derive(Serialize)]
pub struct Answer {
    model_name: String,
    stop: StopReason,
    usage: Usage,
}

/// Sends one prompt so the user can check that a model works.
#[tauri::command]
pub async fn model_try(
    app: App<'_>,
    request_id: String,
    model_id: String,
    prompt: String,
    on_event: Channel<ChatEvent>,
) -> Ipc<Answer> {
    let cancel = CancellationToken::new();
    let running = || app.running.lock().unwrap_or_else(|e| e.into_inner());
    running().insert(request_id.clone(), cancel.clone());
    let request = ChatRequest { messages: vec![Message::user(prompt)], ..Default::default() };
    let reply = client::chat(&app.pool, &app.secrets, &model_id, "test", &request, &cancel, &mut |event| {
        if on_event.send(event).is_err() {
            // The window is gone, so nobody is reading.
            cancel.cancel();
        }
    })
    .await;
    running().remove(&request_id);
    let reply = reply?;
    Ok(Answer { model_name: reply.model.name, stop: reply.response.stop, usage: reply.response.usage })
}

#[tauri::command]
pub fn ai_cancel(app: App<'_>, request_id: String) {
    if let Some(cancel) = app.running.lock().unwrap_or_else(|e| e.into_inner()).get(&request_id) {
        cancel.cancel();
    }
}

#[tauri::command]
pub async fn ai_usage(app: App<'_>, days: i64) -> Ipc<Vec<UsageSummary>> {
    Ok(providers::usage(&app.pool, days).await?)
}
