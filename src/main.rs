pub mod commands;
pub mod helpers;

mod message;

use std::{sync::Arc, time::Duration};

use bank::db::{connection::establish_database, salary::establish_salaries};
use common::{AppState, Configs};
use tokio::{signal, sync::watch, time::sleep};
use tracing::instrument;
use tracing_subscriber::EnvFilter;
use twilight_gateway::{
    CloseFrame, Event, EventTypeFlags, Intents, Shard, ShardId, StreamExt as _,
};
use twilight_http::Client;
use twilight_model::{
    application::interaction::InteractionData, gateway::payload::{incoming::InteractionCreate, outgoing::UpdateVoiceState}, id::Id,
};

use crate::{
    commands::get_commands,
    helpers::sync_configs::{get_receiver, set_watch},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("Pretzel_Lover=debug,info")),
        )
        .init();

    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .unwrap();

    let configs: Configs = {
        let content = std::fs::read("configs.json")?;
        serde_json::from_slice(&content)?
    };
    let intents = Intents::MESSAGE_CONTENT | Intents::GUILD_MESSAGES | Intents::GUILD_VOICE_STATES;

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let client = Arc::new(Client::new(configs.token.clone()));
    let shard = Shard::new(ShardId::ONE, configs.token.clone(), intents);

    let application_id = {
        let response = client.current_user_application().await?;

        response.model().await?.id
    };
    client
        .interaction(application_id)
        .set_global_commands(&get_commands(&configs)?)
        .await?;

    let state = Arc::new(AppState {
        client: Arc::clone(&client),
        configs: Arc::new(configs),
        application_id: application_id,
    });

    commands::pretzel::say::run_once();
    commands::pretzel::edit::run_once();

    establish_database(&state.configs.database_url).await?;
    tokio::spawn(establish_salaries(Arc::clone(&state)));
    set_watch(Arc::clone(&state))?;

    let sender = shard.sender();

    let state_rx = get_receiver().ok_or_else(|| anyhow::anyhow!("State watch wasn't initiated"))?;

    let task = tokio::spawn(dispatcher(shard, shutdown_rx.clone(), state_rx));

    tokio::spawn(async move { 
        let join = UpdateVoiceState::new(Id::new(1559771694145601566), Some(Id::new(1575976423578013756)), false, true);
        if let Err(err) = sender.command(&join) {
            eprintln!("Failed to join voice: {err:?}");
            return;
        }

        // 2. Hang out for 5 seconds
        sleep(Duration::from_secs(5)).await;

        // 3. Disconnect by passing `None` for channel_id
        let leave = UpdateVoiceState::new(Id::new(1559771694145601566), None, false, false);
        if let Err(err) = sender.command(&leave) {
            eprintln!("Failed to leave voice: {err:?}");
        }
    });

    signal::ctrl_c().await?;
    _ = shutdown_tx.send(true);
    task.await?;

    Ok(())
}

#[instrument(fields(shard = %shard.id()), skip_all)]
async fn dispatcher(
    mut shard: Shard,
    mut shutdown: watch::Receiver<bool>,
    state_rx: watch::Receiver<Arc<AppState>>,
) {
    loop {
        let state = state_rx.borrow().clone();

        tokio::select! {
            _ = shutdown.changed() => shard.close(CloseFrame::NORMAL),
            Some(item) = shard.next_event(EventTypeFlags::INTERACTION_CREATE | EventTypeFlags::MESSAGE_CREATE) => {
                let event = match item {
                    Ok(event) => event,
                    Err(source) => {
                        tracing::warn!(?source, "error receiving an event");
                        continue;
                    }
                };

                match event {
                    Event::GatewayClose(_) if *shutdown.borrow() => break,
                    Event::InteractionCreate(e) => {
                        let InteractionCreate(mut interaction) = *e;

                        match interaction.data.take() {
                            Some(InteractionData::ApplicationCommand(data)) => {
                                tokio::spawn(commands::cmd_handler(state, interaction, *data));
                            },
                            Some(InteractionData::ModalSubmit(data)) => {
                                tokio::spawn(commands::modal_handler(state, interaction, *data));
                            },
                            Some(InteractionData::MessageComponent(data)) => {
                                tokio::spawn(commands::message_component_handler(state, interaction, *data));
                            },
                            Some(invalid) => {
                                tracing::warn!(?invalid, "Unrecognized API");
                                continue;
                            },
                            None => {
                                tracing::warn!("Unrecognized None API");
                                continue;
                            }
                        }
                    },
                    Event::MessageCreate(e) => {
                        tokio::spawn(message::msg_handler(state.clone(), e.clone()));
                    }
                    _ => {}
                }
            }
        }
    }
}
