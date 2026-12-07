use std::sync::Arc;

use common::{AppState, defer, respond};
use db::helpers::cash::Cash;
use tracing::instrument;
use twilight_model::{application::interaction::{Interaction, application_command::{CommandData, CommandOptionValue}}, channel::message::{MessageFlags, component::{ButtonStyle, Container, SeparatorSpacingSize}}, id::{Id, marker::UserMarker}};
use twilight_util::builder::message::{ActionRowBuilder, ButtonBuilder, ContainerBuilder, SeparatorBuilder, TextDisplayBuilder};

use crate::db::connection::get_bank_account;

#[instrument(skip_all, err)]
pub async fn run(
    state: Arc<AppState>,
    event: Interaction,
    data: CommandData,
) -> anyhow::Result<()> {
    defer(state.clone(), &event, event.authorizing_integration_owners.guild.is_none()).await?;

    let user_id = event
        .author_id()
        .ok_or_else(|| anyhow::anyhow!("No author id"))?;

    let bank_account = match get_bank_account(user_id).await? {
        Some(bank) => bank,
        None => {
            respond(
                state.clone(),
                &event.token,
                "You have no bank account registered",
            )
            .await?;

            return Ok(());
        }
    };

    if bank_account.frozen {
        respond(
            state.clone(),
            &event.token,
            "You are not allowed to run this command",
        )
        .await?;
        return Ok(());
    }

    if data.options.is_empty() {
        anyhow::bail!("No options")
    }
    
    let mut amount: Option<i64> = None;
    let mut planet_id: Option<String> = None;
    let mut coordinates: Option<String> = None;

    for option in &data.options {
        match (&*option.name, &option.value) {
            ("amount", CommandOptionValue::Integer(amount2)) => {
                amount = Some(amount2.clone());
            }
            ("planet_id", CommandOptionValue::String(planet_id2)) => {
                planet_id = Some(planet_id2.clone());
            }
            ("coordinates", CommandOptionValue::String(coordinates2)) => {
                coordinates = Some(coordinates2.clone());
            }
            _ => {}
        }
    }

    let amount = amount.ok_or_else(|| anyhow::anyhow!("Missing amount option"))?;
    let planet_id = planet_id.ok_or_else(|| anyhow::anyhow!("Missing planet id option"))?;
    let coordinates = coordinates.ok_or_else(|| anyhow::anyhow!("Missing coordinates option"))?;

    if amount <= 0 {
        respond(state.clone(), &event.token, "Can't have negative amount").await?;
        anyhow::bail!("Can't have negative amount")
    }

    state
        .client
        .create_message(state.configs.orders_channel)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[
            TextDisplayBuilder::new("<@&1574742806226796645>")
                .build()
                .into(),
            withdrawal_container(&planet_id, &coordinates, user_id, None, Cash::from_whole(amount).unwrap_or(Cash::from_raw(0)), false).into(),
        ])
        .await?;

    respond(state.clone(), &event.token, "Order has been placed!").await?;

    Ok(())
}



fn withdrawal_container(
    planet_id: &str,
    coordinates: &str,
    customer: Id<UserMarker>,
    banker: Option<Id<UserMarker>>,
    amount: Cash,
    buttons_disabled: bool,
) -> Container {
    let mut builder = ContainerBuilder::new()
        .accent_color(Some(2191335))
        .spoiler(false)
        .component(
            TextDisplayBuilder::new(format!(
                "## Buy order\nBy: <@{}>\nUranium to deliver: {}\nTo: {}\nCoordinates: {}",
                customer, amount.checked_mul_int(3).unwrap_or(Cash::from_raw(0)), planet_id, coordinates
            ))
            .build(),
        )
        .component(
            SeparatorBuilder::new()
                .divider(true)
                .spacing(SeparatorSpacingSize::Large)
                .build(),
        )
        .component(
            ActionRowBuilder::new()
                .component(
                    ButtonBuilder::new(ButtonStyle::Success)
                        .label("Finish")
                        .disabled(buttons_disabled)
                        .custom_id("pay")
                        .build(),
                )
                .component(
                    ButtonBuilder::new(ButtonStyle::Danger)
                        .label("Refund")
                        .disabled(buttons_disabled)
                        .custom_id("refund")
                        .build(),
                )
                .build(),
        );

    if let Some(banker_id) = banker
        && buttons_disabled
    {
        builder = builder
            .component(TextDisplayBuilder::new(format!("-# Claimed by <@{}>", banker_id)).build());
    }

    builder.build()
}
