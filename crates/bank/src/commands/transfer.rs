use std::sync::Arc;

use common::{AppState, defer, respond};
use db::helpers::cash::Cash;
use tracing::instrument;
use twilight_model::{
    application::interaction::{
        Interaction,
        application_command::{CommandData, CommandOptionValue},
    },
    channel::message::{AllowedMentions, MessageFlags},
};
use twilight_util::builder::embed::{EmbedBuilder, EmbedFieldBuilder};

use crate::db::internal_types::{ComponentV2Logger, Payment};

#[instrument(skip_all, err)]
pub async fn run(
    state: Arc<AppState>,
    event: Interaction,
    data: CommandData,
) -> anyhow::Result<()> {
    defer(state.clone(), &event, false).await?;

    let user_id_from = event
        .author_id()
        .ok_or_else(|| anyhow::anyhow!("No author id"))?;

    let mut user_id_to = None;
    let mut amount_to_transfer = None;
    let mut reason = None;

    if data.options.is_empty() {
        anyhow::bail!("No options were provided")
    }

    for option in &data.options {
        match (&*option.name, &option.value) {
            ("user", CommandOptionValue::User(user_id)) => {
                user_id_to = Some(user_id.clone());
            }
            ("amount", CommandOptionValue::Integer(amount)) => {
                amount_to_transfer = Some(amount.clone());
            }
            ("reason", CommandOptionValue::String(reason2)) => {
                reason = Some(reason2.clone());
            }
            _ => {}
        }
    }
    let user_id_to = user_id_to.ok_or_else(|| anyhow::anyhow!("Missing user option"))?;
    let amount_to_transfer =
        amount_to_transfer.ok_or_else(|| anyhow::anyhow!("Missing amount option"))?;
    reason = reason.filter(|x| !x.is_empty());

    if user_id_from == user_id_to {
        respond(state.clone(), &event.token, "Can't give yourself money").await?;
        anyhow::bail!("Can't give yourself money")
    }
    if amount_to_transfer <= 0 {
        respond(state.clone(), &event.token, "Can't have negative amount").await?;
        anyhow::bail!("Can't have negative amount")
    }

    let payment = Payment {
        from_account: user_id_from,
        to_account: user_id_to,
        amount: Cash::from_whole(amount_to_transfer).ok_or_else(|| anyhow::anyhow!("Overflow"))?,
        reason: reason,
    };

    let result = payment.process_payment().await;

    if let Err(e) = result {
        respond(state.clone(), &event.token, &format!("{}", e.to_string())).await?;

        return Err(e);
    }

    state
        .client
        .create_message(state.configs.logging_channel)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[payment.to_component()])
        .allowed_mentions(Some(&AllowedMentions::default()))
        .await?;

    let mut embed_builder = EmbedBuilder::new()
        .color(0x2ECC71)
        .field(EmbedFieldBuilder::new("From", format!("<@{user_id_from}>")).inline())
        .field(EmbedFieldBuilder::new("To", format!("<@{user_id_to}>")).inline())
        .field(EmbedFieldBuilder::new("Amount", format!("{amount_to_transfer}")).inline());

    if let Some(reason) = &payment.reason {
        embed_builder = embed_builder.field(EmbedFieldBuilder::new("Reason", reason));
    }

    state
        .client
        .interaction(state.application_id)
        .create_followup(&event.token)
        .embeds(&[embed_builder.validate()?.build()])
        .allowed_mentions(Some(&AllowedMentions::default()))
        .await?;

    Ok(())
}
