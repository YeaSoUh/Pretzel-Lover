use std::sync::Arc;

use common::{AppState, defer, respond};
use tracing::instrument;
use twilight_model::{
    application::interaction::{
        Interaction,
        application_command::{CommandData, CommandOptionValue},
    },
    channel::message::{AllowedMentions, MessageFlags},
};
use twilight_util::builder::message::{ContainerBuilder, TextDisplayBuilder};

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

    let container_builder = ContainerBuilder::new()
        .accent_color(Some(0x7404D6))
        .component(
            TextDisplayBuilder::new(format!(
                "## <@{}>'s balance\n## {:#} <:magell:1587552317228585010>",
                user_id, bank_account.amount
            ))
            .build(),
        );

    state
        .client
        .interaction(state.application_id)
        .create_followup(&event.token)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[container_builder.build().into()])
        .allowed_mentions(Some(&AllowedMentions::default()))
        .await?;

    Ok(())
}
