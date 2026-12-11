use std::{collections::HashMap, sync::Arc};

use serde::Deserialize;
use twilight_http::{Client, Response, response::marker::EmptyBody};
use twilight_model::{
    application::interaction::Interaction,
    channel::message::MessageFlags,
    http::interaction::InteractionResponseData,
    id::{
        Id,
        marker::{ApplicationMarker, ChannelMarker, UserMarker},
    },
};

#[derive(Deserialize, Clone, Debug)]
pub struct Configs {
    pub token: String,
    pub users_blacklist: Vec<Id<UserMarker>>,
    pub logging_channel: Id<ChannelMarker>,
    pub orders_channel: Id<ChannelMarker>,
    pub database_url: String,
    pub stickers: Vec<(String, String)>,
    pub banks: Vec<(String, String)>,
    pub message_replies: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub client: Arc<Client>,
    pub configs: Arc<Configs>,
    pub application_id: Id<ApplicationMarker>,
}

pub async fn defer(
    state: Arc<AppState>,
    event: &Interaction,
    ephemeral: bool,
) -> Result<Response<EmptyBody>, twilight_http::Error> {
    let ephemeral = ephemeral.then(|| MessageFlags::EPHEMERAL);

    state
        .client
        .interaction(state.application_id)
        .create_response(
            event.id,
            &event.token,
            &twilight_model::http::interaction::InteractionResponse {
                kind: twilight_model::http::interaction::InteractionResponseType::DeferredChannelMessageWithSource,
                data: Some(InteractionResponseData {flags: ephemeral, ..Default::default()}),
            },
        )
        .await
}

pub async fn respond(state: Arc<AppState>, token: &str, content: &str) -> anyhow::Result<()> {
    state
        .client
        .interaction(state.application_id)
        .create_followup(&token)
        .content(content)
        .await?;

    Ok(())
}
