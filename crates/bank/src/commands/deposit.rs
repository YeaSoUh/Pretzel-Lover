use std::{fmt, str::FromStr, sync::Arc};

use common::{AppState, defer, respond};
use db::helpers::cash::Cash;
use tracing::instrument;
use twilight_model::{
    application::interaction::{
        Interaction,
        application_command::{CommandData, CommandOptionValue},
        message_component::MessageComponentInteractionData,
        modal::{ModalInteractionComponent, ModalInteractionData},
    },
    channel::message::{
        AllowedMentions, Component, MessageFlags,
        component::{ButtonStyle, Container, SeparatorSpacingSize, TextInput, TextInputStyle},
    },
    id::{
        Id,
        marker::{ChannelMarker, MessageMarker, UserMarker},
    },
};
use twilight_util::builder::{
    interaction_response::ModalBuilder,
    message::{
        ActionRowBuilder, ButtonBuilder, ContainerBuilder, LabelBuilder, SeparatorBuilder,
        TextDisplayBuilder,
    },
};

use crate::db::{
    connection::{
        edit_bank_account_instruction, get_bank_account, update_bank_row_query_instruction,
    },
    internal_types::{BankAccount, BankData, DbTransaction},
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Coordinates {
    pub planet_id: String,
    pub lat: i16,
    pub lon: i16,
}

impl fmt::Display for Coordinates {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ns = if self.lat >= 0 { 'N' } else { 'S' };
        let ew = if self.lon >= 0 { 'E' } else { 'W' };
        write!(
            f,
            "{}, {}{} {}{}",
            self.planet_id,
            self.lat.unsigned_abs(),
            ns,
            self.lon.unsigned_abs(),
            ew
        )
    }
}

#[derive(Debug, Clone)]
pub enum Bank {
    NA, // NA is New Astruxia
    Aeusvane,
    Iratha,
    Athenaeum,
}

impl FromStr for Bank {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase() {
            name if name.contains("new astruxia") => Ok(Bank::NA),
            name if name.contains("aeusvane") => Ok(Bank::Aeusvane),
            name if name.contains("iratha") => Ok(Bank::Iratha),
            name if name.contains("athenaeum") => Ok(Bank::Athenaeum),
            _ => Err(anyhow::anyhow!("Invalid bank")),
        }
    }
}

impl std::fmt::Display for Bank {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Bank::NA => {
                if f.alternate() {
                    write!(f, "NA")?;
                } else {
                    write!(f, "New Astruxia")?;
                }
            }
            Bank::Aeusvane => write!(f, "Aeusvane")?,
            Bank::Iratha => write!(f, "Iratha")?,
            Bank::Athenaeum => write!(f, "Athenaeum")?,
        }

        write!(f, " Bank")
    }
}

impl Bank {
    pub fn get_max_rows(&self) -> i32 {
        match self {
            Bank::NA => 6,
            Bank::Athenaeum => 5,
            Bank::Iratha => 3,
            _ => 1,
        }
    }

    pub fn coordinates(&self) -> Coordinates {
        match self {
            Bank::NA => Coordinates {
                planet_id: String::from("14219-3"),
                lat: 17,
                lon: -81,
            },
            Bank::Athenaeum => Coordinates {
                planet_id: String::from("12700-3"),
                lat: 64,
                lon: -6,
            },
            Bank::Iratha => Coordinates {
                planet_id: String::from("15810-3"),
                lat: 40,
                lon: -50,
            },
            _ => Coordinates {
                planet_id: String::from("0"),
                lat: 0,
                lon: 0,
            },
        }
    }
}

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

    if data.options.is_empty() {
        anyhow::bail!("No options")
    }

    let mut bank = None;

    for option in &data.options {
        match (&*option.name, &option.value) {
            ("bank", CommandOptionValue::String(bank2)) => {
                bank = Some(bank2.clone());
            }
            _ => {}
        }
    }
    let bank = match bank
        .ok_or_else(|| anyhow::anyhow!("No bank option"))?
        .parse::<Bank>()
    {
        Ok(bank) => bank,
        Err(e) => {
            respond(state.clone(), &event.token, "Invalid bank").await?;

            return Err(e);
        }
    };

    let orders_channel = match &bank {
        &Bank::Iratha => Id::<ChannelMarker>::new(1579358941823897651),
        _ => state.configs.orders_channel,
    };
    let banker_role_id = match &bank {
        &Bank::Iratha => Id::<UserMarker>::new(1579358967274938489), // iorath banker role id
        _ => Id::<UserMarker>::new(1574742806226796645),             // mu banker role id
    };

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

    let bankdata: BankData = DbTransaction::new(vec![
        update_bank_row_query_instruction(&bank, bank.get_max_rows() as usize, None).await?,
    ])
    .run()
    .await?
    .into_rows()
    .ok_or_else(|| anyhow::anyhow!("No rows"))?
    .next()
    .await?
    .ok_or_else(|| anyhow::anyhow!("No row"))?
    .try_into()?;

    let message = state
        .client
        .create_message(orders_channel)
        .flags(MessageFlags::IS_COMPONENTS_V2)
        .components(&[
            TextDisplayBuilder::new(format!("<@&{}>", banker_role_id))
                .build()
                .into(),
            deposit_container(
                user_id,
                None,
                bank.clone(),
                bankdata.changed_row as i32,
                None,
                false,
            )
            .into(),
        ])
        .await?
        .model()
        .await?;

    respond(
        state.clone(),
        &event.token,
        &format!(
            "Your order has been placed. Please place uranium in row `{}` of the {} ({}).",
            bankdata.changed_row,
            bank,
            bank.coordinates()
        ),
    )
    .await?;

    state
        .client
        .create_pin(message.channel_id, message.id)
        .await?;

    let container = ContainerBuilder::new()
        .accent_color(Some(0xE72323))
        .spoiler(false)
        .component(TextDisplayBuilder::new("# SELL ORDER PLACED").build())
        .component(SeparatorBuilder::new().build())
        .component(
            TextDisplayBuilder::new(format!(
                "<@{}> claimed row {} at {}",
                user_id, bankdata.changed_row, bank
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
    let modal_id = format!(
        "deposit_modal:{}",
        event
            .message
            .ok_or_else(|| anyhow::anyhow!("No message related to the button component"))?
            .id
    );
    let modal = ModalBuilder::new(
        &modal_id,
        "Deposit",
        [
            Component::Label(
                LabelBuilder::new(
                    "Amount of uranium",
                    Component::TextInput(TextInput {
                    id: Some(0),
                    custom_id: "amount".to_string(),
                    max_length: Some(2000),
                    min_length: Some(1),
                    required: Some(true),
                    style: TextInputStyle::Short,
                    placeholder: None,
                    #[allow(deprecated)] // can't make a textinput without a deprecated label
                    label: None,
                    value: None,
                }),
                )
                .description("Input how many uranium there is")
                .build(),
            ),
            Component::TextDisplay(
                TextDisplayBuilder::new("# Extra Info:\nType 0 if there is nothing").build(),
            ),
        ],
    )
    .build();

    state
        .client
        .interaction(state.application_id)
        .create_response(event.id, &event.token, &modal)
        .await?;

    Ok(())
}

#[instrument(err, skip_all)]
pub async fn modal(
    state: Arc<AppState>,
    event: Interaction,
    data: ModalInteractionData,
) -> anyhow::Result<()> {
    defer(state.clone(), &event, true).await?;

    let orders_channel = match event.guild_id.unwrap().get() {
        1552880858736758944 => Id::<ChannelMarker>::new(1579358941823897651), // iorath bank orders
        _ => state.configs.orders_channel,
    };

    let mut amount_uranium = "";

    for component in &data.components {
        match component {
            ModalInteractionComponent::Label(sub_comp) => match &*sub_comp.component {
                ModalInteractionComponent::TextInput(val) => match &val.custom_id {
                    str if str == "amount" => {
                        amount_uranium = &val.value;
                    }
                    _ => {}
                },
                _ => continue,
            },
            _ => continue,
        }
    }

    let amount_uranium = match amount_uranium.trim().parse::<i32>() {
        Ok(amount) if amount >= 0 => amount,
        other => {
            state
                .client
                .interaction(state.application_id)
                .update_response(&event.token)
                .content(Some("invalid amount"))
                .await?;

            return match other {
                Err(e) => Err(e.into()),
                Ok(amount) => Err(anyhow::anyhow!("amount must be positive, got {amount}")),
            };
        }
    };

    let message_id = if let Some((_before, after)) = data.custom_id.split_once(":") {
        after.parse::<Id<MessageMarker>>()?
    } else {
        anyhow::bail!("No message id in custom id")
    };
    let order_message = state
        .client
        .message(orders_channel, message_id)
        .await?
        .model()
        .await?;

    let container = if let Component::Container(container) = order_message
        .components
        .get(1)
        .ok_or_else(|| anyhow::anyhow!("No components"))?
    {
        container
    } else {
        anyhow::bail!("Not a container component")
    };

    if let Some(Component::TextDisplay(_)) = container.components.last() {
        state
            .client
            .interaction(state.application_id)
            .update_response(&event.token)
            .content(Some("Already claimed"))
            .await?;

        return Ok(());
    }

    let (bank, row, customer) = if let Component::TextDisplay(text) = container
        .components
        .get(0)
        .ok_or_else(|| anyhow::anyhow!("No component in the container"))?
    {
        (
            text.content
                .split_once("Bank: ")
                .and_then(|(_, rest)| rest.split_once('\n'))
                .map(|(bank, _)| bank)
                .ok_or_else(|| anyhow::anyhow!("missing bank"))?
                .parse::<Bank>()?,
            text.content
                .split_once("Row: ")
                .and_then(|(_, rest)| rest.split_once('\n'))
                .map(|(row, _)| row)
                .ok_or_else(|| anyhow::anyhow!("missing row"))?
                .parse::<i32>()?,
            text.content
                .split_once("By: <@")
                .and_then(|(_, rest)| rest.split_once('>'))
                .and_then(|(id, _)| id.parse::<u64>().ok())
                .and_then(Id::<UserMarker>::new_checked)
                .ok_or_else(|| anyhow::anyhow!("missing user"))?,
        )
    } else {
        anyhow::bail!("no text display component in the container")
    };

    let bank_account = get_bank_account(customer)
        .await?
        .ok_or_else(|| anyhow::anyhow!("No bank account"))?;
    let new_bank_account = BankAccount {
        account_id: bank_account.account_id,
        amount: bank_account.amount
            + (Cash::from_whole(amount_uranium as i64)
                .ok_or_else(|| anyhow::anyhow!("overflow"))?
                .checked_div_int(3)
                .unwrap_or(Cash::from_raw(0))),
        frozen: bank_account.frozen,
    };

    DbTransaction::new(vec![
        edit_bank_account_instruction(&new_bank_account).await?,
        update_bank_row_query_instruction(&bank, bank.get_max_rows() as usize, Some(row as i8))
            .await?,
    ])
    .run()
    .await?
    .into_inner()
    .into_iter()
    .nth(1)
    .ok_or_else(|| anyhow::anyhow!("Didn't find row_query_instruction"))?
    .into_rows()
    .ok_or_else(|| anyhow::anyhow!("Didn't find Rows"))?
    .next()
    .await?
    .ok_or_else(|| anyhow::anyhow!("Bank not found when removing row"))?;

    state
        .client
        .update_message(orders_channel, message_id)
        .components(Some(&[deposit_container(
            customer,
            Some(
                event
                    .author_id()
                    .ok_or_else(|| anyhow::anyhow!("No author id"))?,
            ),
            bank,
            row,
            Some((
                amount_uranium,
                amount_uranium
                    .checked_div(3)
                    .ok_or_else(|| anyhow::anyhow!("Didn't divide by 3"))?,
            )),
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
        .delete_pin(order_message.channel_id, order_message.id)
        .await?;

    let container = ContainerBuilder::new()
            .accent_color(Some(0x09FF00))
            .spoiler(false)
            .component(TextDisplayBuilder::new("# SELL ORDER COMPLETED").build())
            .component(SeparatorBuilder::new().build())
            .component(
                TextDisplayBuilder::new(format!("Sell order handled by <@{}>\nFrom: <@{}>\nUranium: {}\nReceived: {}<:magell:1587552317228585010>\nRow {} freed", event.author_id().unwrap(), customer, amount_uranium, amount_uranium.checked_div(3).unwrap(), row)).build(),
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

fn deposit_container(
    customer: Id<UserMarker>,
    banker: Option<Id<UserMarker>>,
    bank: Bank,
    row: i32,
    amount: Option<(i32, i32)>,
    button_disabled: bool,
) -> Container {
    let mut builder = ContainerBuilder::new()
        .accent_color(Some(2191335))
        .spoiler(false)
        .component(
            TextDisplayBuilder::new(format!(
                "## Sell order\nBank: {}\nRow: {}\nBy: <@{}>",
                bank, row, customer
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
                        .label("Close & Pay")
                        .disabled(button_disabled)
                        .custom_id("pay")
                        .build(),
                )
                .build(),
        );

    if let Some(banker_id) = banker
        && let Some((uranium, magells)) = amount
        && button_disabled
    {
        builder = builder.component(
            TextDisplayBuilder::new(format!(
                "-# Claimed by <@{}>, uranium received: {}, magells paid: {}<:magell:1587552317228585010>",
                banker_id, uranium, magells
            ))
            .build(),
        );
    }

    builder.build()
}
