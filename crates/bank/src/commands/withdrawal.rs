use std::sync::Arc;

use common::{AppState, defer, respond};
use db::helpers::cash::Cash;
use tracing::instrument;
use twilight_model::{
    application::interaction::{
        Interaction,
        application_command::{CommandData, CommandOptionValue},
        message_component::MessageComponentInteractionData,
    },
    channel::message::{
        AllowedMentions, Component, MessageFlags,
        component::{ButtonStyle, Container, SeparatorSpacingSize},
    },
    id::{Id, marker::UserMarker},
};
use twilight_util::builder::message::{
    ActionRowBuilder, ButtonBuilder, ContainerBuilder, SeparatorBuilder, TextDisplayBuilder,
};

use crate::db::{
    connection::{edit_bank_account_instruction, get_bank_account},
    internal_types::{BankAccount, DbTransaction},
};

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

    let cash = Cash::from_whole(amount).ok_or_else(|| anyhow::anyhow!("overflow"))?;
    let cash_magells = cash
        .checked_div_int(3)
        .ok_or_else(|| anyhow::anyhow!("overflow"))?;

    let bank_account = get_bank_account(user_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("No bank account"))?;
    let new_bank_account = BankAccount {
        account_id: bank_account.account_id,
        amount: bank_account.amount - (cash_magells),
        frozen: bank_account.frozen,
    };

    DbTransaction::new(vec![
        edit_bank_account_instruction(&new_bank_account).await?,
    ])
    .run()
    .await?;

    let message = state
        .client
        .create_message(state.configs.orders_channel)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[
            TextDisplayBuilder::new("<@&1574742806226796645>")
                .build()
                .into(),
            withdrawal_container(&planet_id, &coordinates, user_id, None, cash, false, false)
                .into(),
        ])
        .await?
        .model()
        .await?;

    respond(
        state.clone(),
        &event.token,
        &format!(
            "Buy order placed. Charged {}<:magell:1587552317228585010> for {:#} uranium.",
            amount,
            cash.checked_mul_int(3).unwrap_or(Cash::from_raw(0))
        ),
    )
    .await?;

    state
        .client
        .create_pin(message.channel_id, message.id)
        .await?;

    let container = ContainerBuilder::new()
        .accent_color(Some(0x216FE7))
        .spoiler(false)
        .component(TextDisplayBuilder::new("# NEW BUY ORDER").build())
        .component(SeparatorBuilder::new().build())
        .component(
            TextDisplayBuilder::new(format!(
                "<@{}> placed a buy order: {} uranium for {:#}<:magell:1587552317228585010>",
                user_id, cash, cash_magells
            ))
            .build(),
        )
        .build();

    state
        .client
        .create_message(state.configs.logging_channel)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[container.into()])
        .allowed_mentions(Some(&AllowedMentions::default()))
        .await?;

    Ok(())
}

#[instrument(err, skip_all)]
pub async fn pay_button(
    state: Arc<AppState>,
    event: Interaction,
    _data: MessageComponentInteractionData,
) -> anyhow::Result<()> {
    defer(state.clone(), &event, true).await?;

    let author_id = event
        .author_id()
        .ok_or_else(|| anyhow::anyhow!("No author id"))?;

    let message = event
        .message
        .ok_or_else(|| anyhow::anyhow!("No message related to the button component"))?;

    let container = if let Component::Container(container) = message
        .components
        .get(1)
        .ok_or_else(|| anyhow::anyhow!("No components"))?
    {
        container
    } else {
        anyhow::bail!("Not a container component")
    };

    let (customer, amount, planet_id, coordinates) = if let Component::TextDisplay(text) = container
        .components
        .get(0)
        .ok_or_else(|| anyhow::anyhow!("No component in the container"))?
    {
        (
            text.content
                .split_once("By: <@")
                .and_then(|(_, rest)| rest.split_once('>'))
                .and_then(|(id, _)| id.parse::<u64>().ok())
                .and_then(Id::<UserMarker>::new_checked)
                .ok_or_else(|| anyhow::anyhow!("missing user"))?,
            text.content
                .split_once("Uranium to deliver: ")
                .and_then(|(_, rest)| rest.split_once('\n'))
                .map(|(row, _)| row)
                .ok_or_else(|| anyhow::anyhow!("missing amount"))?
                .parse::<i32>()?,
            text.content
                .split_once("To: ")
                .and_then(|(_, rest)| rest.split_once('\n'))
                .map(|(row, _)| row)
                .ok_or_else(|| anyhow::anyhow!("missing amount"))?,
            text.content
                .split_once("Coordinates: ")
                .map(|(_, rest)| rest.lines().next().unwrap_or(rest).trim())
                .ok_or_else(|| anyhow::anyhow!("missing amount"))?,
        )
    } else {
        anyhow::bail!("no text display component in the container")
    };

    state
        .client
        .update_message(state.configs.orders_channel, message.id)
        .components(Some(&[withdrawal_container(
            planet_id,
            coordinates,
            customer,
            Some(author_id),
            Cash::from_whole(amount as i64).unwrap_or(Cash::ZERO),
            true,
            false,
        )
        .into()]))
        .await?;

    state
        .client
        .interaction(state.application_id)
        .update_response(&event.token)
        .content(Some("Everything went successfully!"))
        .await?;

    state
        .client
        .delete_pin(message.channel_id, message.id)
        .await?;

    let container = ContainerBuilder::new()
        .accent_color(Some(0x23E764))
        .spoiler(false)
        .component(TextDisplayBuilder::new("# BUY ORDER COMPLETED").build())
        .component(SeparatorBuilder::new().build())
        .component(
            TextDisplayBuilder::new(format!(
                "<@{}> paid <@{}>: {} uranium",
                author_id, customer, amount
            ))
            .build(),
        )
        .build();

    state
        .client
        .create_message(state.configs.logging_channel)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[container.into()])
        .allowed_mentions(Some(&AllowedMentions::default()))
        .await?;

    Ok(())
}

#[instrument(err, skip_all)]
pub async fn refund_button(
    state: Arc<AppState>,
    event: Interaction,
    _data: MessageComponentInteractionData,
) -> anyhow::Result<()> {
    defer(state.clone(), &event, true).await?;

    let author_id = event
        .author_id()
        .ok_or_else(|| anyhow::anyhow!("No author id"))?;

    let message = event
        .message
        .ok_or_else(|| anyhow::anyhow!("No message related to the button component"))?;

    let container = if let Component::Container(container) = message
        .components
        .get(1)
        .ok_or_else(|| anyhow::anyhow!("No components"))?
    {
        container
    } else {
        anyhow::bail!("Not a container component")
    };

    let (customer, amount, planet_id, coordinates) = if let Component::TextDisplay(text) = container
        .components
        .get(0)
        .ok_or_else(|| anyhow::anyhow!("No component in the container"))?
    {
        (
            text.content
                .split_once("By: <@")
                .and_then(|(_, rest)| rest.split_once('>'))
                .and_then(|(id, _)| id.parse::<u64>().ok())
                .and_then(Id::<UserMarker>::new_checked)
                .ok_or_else(|| anyhow::anyhow!("missing user"))?,
            text.content
                .split_once("Uranium to deliver: ")
                .and_then(|(_, rest)| rest.split_once('\n'))
                .map(|(row, _)| row)
                .ok_or_else(|| anyhow::anyhow!("missing amount"))?
                .parse::<i32>()?,
            text.content
                .split_once("To: ")
                .and_then(|(_, rest)| rest.split_once('\n'))
                .map(|(row, _)| row)
                .ok_or_else(|| anyhow::anyhow!("missing delivery location"))?,
            text.content
                .split_once("Coordinates: ")
                .map(|(_, rest)| rest.lines().next().unwrap_or(rest).trim())
                .ok_or_else(|| anyhow::anyhow!("missing amount"))?,
        )
    } else {
        anyhow::bail!("no text display component in the container")
    };

    let cash = Cash::from_whole(amount as i64)
        .ok_or_else(|| anyhow::anyhow!("overflow"))?
        .checked_div_int(3)
        .unwrap_or(Cash::from_raw(0));

    let bank_account = get_bank_account(customer)
        .await?
        .ok_or_else(|| anyhow::anyhow!("No bank account"))?;
    let new_bank_account = BankAccount {
        account_id: bank_account.account_id,
        amount: bank_account.amount + (cash),
        frozen: bank_account.frozen,
    };

    DbTransaction::new(vec![
        edit_bank_account_instruction(&new_bank_account).await?,
    ])
    .run()
    .await?;

    state
        .client
        .update_message(state.configs.orders_channel, message.id)
        .components(Some(&[withdrawal_container(
            planet_id,
            coordinates,
            customer,
            Some(author_id),
            cash,
            true,
            true,
        )
        .into()]))
        .await?;

    state
        .client
        .interaction(state.application_id)
        .update_response(&event.token)
        .content(Some("Everything went successfully!"))
        .await?;

    state
        .client
        .delete_pin(message.channel_id, message.id)
        .await?;

    let container = ContainerBuilder::new()
        .accent_color(Some(0xE72323))
        .spoiler(false)
        .component(TextDisplayBuilder::new("# BUY ORDER COMPLETED").build())
        .component(SeparatorBuilder::new().build())
        .component(
            TextDisplayBuilder::new(format!(
                "<@{}> refunded <@{}>: {} uranium/{}<:magell:1587552317228585010>",
                author_id,
                customer,
                amount,
                Cash::from_whole(amount as i64)
                    .unwrap()
                    .checked_mul_int(3)
                    .ok_or_else(|| anyhow::anyhow!("overflow"))?
            ))
            .build(),
        )
        .build();

    state
        .client
        .create_message(state.configs.logging_channel)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[container.into()])
        .allowed_mentions(Some(&AllowedMentions::default()))
        .await?;

    Ok(())
}

fn withdrawal_container(
    planet_id: &str,
    coordinates: &str,
    customer: Id<UserMarker>,
    banker: Option<Id<UserMarker>>,
    amount: Cash,
    buttons_disabled: bool,
    refund: bool,
) -> Container {
    let mut builder = ContainerBuilder::new()
        .accent_color(Some(2191335))
        .spoiler(false)
        .component(
            TextDisplayBuilder::new(format!(
                "## Buy order\nBy: <@{}>\nUranium to deliver: {:#}\nTo: {}\nCoordinates: {}",
                customer,
                amount.checked_mul_int(3).unwrap_or(Cash::from_raw(0)),
                planet_id,
                coordinates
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
                        .custom_id("finish_pay")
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
        if refund {
            builder = builder.component(
                TextDisplayBuilder::new(format!("-# Refunded by <@{}>", banker_id)).build(),
            );
        } else {
            builder = builder.component(
                TextDisplayBuilder::new(format!("-# Claimed by <@{}>", banker_id)).build(),
            );
        }
    }

    builder.build()
}
