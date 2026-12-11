use std::sync::Arc;

use common::{AppState, defer, respond};
use tracing::instrument;
use twilight_model::application::interaction::{
    Interaction,
    application_command::{CommandData, CommandOptionValue},
};

use crate::db::connection::get_bank_account;

#[instrument(skip_all, err)]
pub async fn run(
    state: Arc<AppState>,
    event: Interaction,
    data: CommandData,
) -> anyhow::Result<()> {
    defer(
        state.clone(),
        &event,
        event.authorizing_integration_owners.guild.is_none(),
    )
    .await?;

    let author_id = event
        .author_id()
        .ok_or_else(|| anyhow::anyhow!("No author id"))?;

    let mut user_id = None;

    for option in &data.options {
        match (&*option.name, &option.value) {
            ("user", CommandOptionValue::User(user_id2)) => {
                user_id = Some(user_id2.clone());
            }
            _ => {}
        }
    }
    let user_id = match user_id {
        Some(user_id2) => user_id2,
        None => author_id,
    };

    let bank_account = match get_bank_account(user_id).await? {
        Some(bank) => bank,
        None => {
            respond(
                state.clone(),
                &event.token,
                "You or the user you picked has no bank account registered",
            )
            .await?;

            return Ok(());
        }
    };

    respond(
        state.clone(),
        &event.token,
        &format!("Balance of the user is {:#} magells", bank_account.amount),
    )
    .await?;

    Ok(())
}
