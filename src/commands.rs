use std::sync::Arc;

use common::{AppState, Configs};
use twilight_model::{
    application::{
        command::{Command, CommandType},
        interaction::{
            Interaction, InteractionContextType, application_command::CommandData,
            message_component::MessageComponentInteractionData, modal::ModalInteractionData,
        },
    },
    oauth::ApplicationIntegrationType,
};
use twilight_util::builder::command::{
    BooleanBuilder, ChannelBuilder, CommandBuilder, IntegerBuilder, StringBuilder, UserBuilder,
};

use crate::commands;

pub mod add_role_employee;
pub mod pretzel;
pub mod update_configs;

pub fn get_commands(configs: &Configs) -> anyhow::Result<Vec<Command>> {
    Ok(vec![
        /*
        CommandBuilder::new("edit_db", "Edit a planet/moon", CommandType::ChatInput)
            .option(StringBuilder::new("index", "What planet/moon to edit").required(true))
            .option(StringBuilder::new("input", "Self explanatory").required(true))
            .contexts(vec![InteractionContextType::Guild])
            .validate()?
            .build(),
        CommandBuilder::new("get_db", "Get a planet/moon", CommandType::ChatInput)
            .option(StringBuilder::new("index", "What planet/moon to get").required(true))
            .contexts(vec![InteractionContextType::Guild])
            .validate()?
            .build(),
        CommandBuilder::new(
            "search_db",
            "Search for planets/moons",
            CommandType::ChatInput,
        )
        .option(StringBuilder::new("input", "Self explanatory").required(true))
        .contexts(vec![InteractionContextType::Guild])
        .validate()?
        .build(),
        CommandBuilder::new("remove_db", "Remove a planet/moon", CommandType::ChatInput)
            .option(
                StringBuilder::new("index", "An index of a planet/moon to remove").required(true),
            )
            .contexts(vec![InteractionContextType::Guild])
            .validate()?
            .build(),
        */
        CommandBuilder::new("say", "Say as a bot", CommandType::ChatInput)
            .option(ChannelBuilder::new("channel", "Pick a channel to send"))
            .option(
                StringBuilder::new(
                    "sticker",
                    "Type a sticker's id to send a message with sticker",
                )
                .choices(configs.stickers.clone()),
            )
            .option(StringBuilder::new(
                "reply",
                "Type a message's url to reply (will overwrite channel parameter)",
            ))
            .option(StringBuilder::new(
                "forward",
                "Paste a message's url to forward it",
            ))
            .option(BooleanBuilder::new(
                "mention_author",
                "Mention author while replying?",
            ))
            .option(BooleanBuilder::new(
                "silent",
                "Should the message be silent?",
            ))
            .option(BooleanBuilder::new(
                "tts",
                "Should Discord say the message's content?",
            ))
            .contexts(vec![InteractionContextType::Guild])
            .integration_types(vec![ApplicationIntegrationType::GuildInstall])
            .validate()?
            .build(),
        CommandBuilder::new("edit", "Edits a message by a bot", CommandType::ChatInput)
            .option(
                StringBuilder::new("message_url", "Insert a message link to edit").required(true),
            )
            .contexts(vec![InteractionContextType::Guild])
            .integration_types(vec![ApplicationIntegrationType::GuildInstall])
            .validate()?
            .build(),
        CommandBuilder::new("Sentence to Morgoft", "", CommandType::User)
            .contexts(vec![InteractionContextType::Guild])
            .integration_types(vec![ApplicationIntegrationType::GuildInstall])
            .validate()?
            .build(),
        CommandBuilder::new("Add Employee Role", "", CommandType::User)
            .contexts(vec![InteractionContextType::Guild])
            .integration_types(vec![ApplicationIntegrationType::GuildInstall])
            .validate()?
            .build(),
        CommandBuilder::new(
            "update_configs",
            "Updates configs of a bot (only owner is allowed to run this)",
            CommandType::ChatInput,
        )
        .contexts(vec![InteractionContextType::Guild])
        .integration_types(vec![ApplicationIntegrationType::GuildInstall])
        .validate()?
        .build(),
        CommandBuilder::new(
            "add_magells",
            "Adds magells to a bank account (only admins since it can inflate the economy)",
            CommandType::ChatInput,
        )
        .option(UserBuilder::new("user", "Who to pay").required(true))
        .option(IntegerBuilder::new("amount", "Amount to transfer").required(true))
        .contexts(vec![InteractionContextType::Guild])
        .integration_types(vec![ApplicationIntegrationType::GuildInstall])
        .validate()?
        .build(),
        CommandBuilder::new(
            "remove_magells",
            "Removes magells from a bank account (only admins since it can inflate the economy)",
            CommandType::ChatInput,
        )
        .option(UserBuilder::new("user", "User to remove magells from").required(true))
        .option(IntegerBuilder::new("amount", "Amount to remove").required(true))
        .contexts(vec![InteractionContextType::Guild])
        .integration_types(vec![ApplicationIntegrationType::GuildInstall])
        .validate()?
        .build(),
        CommandBuilder::new(
            "freeze_bank_account",
            "Freezes (and unfreezes) user's bank account",
            CommandType::ChatInput,
        )
        .option(UserBuilder::new("user", "User to freeze").required(true))
        .contexts(vec![InteractionContextType::Guild])
        .integration_types(vec![ApplicationIntegrationType::GuildInstall])
        .validate()?
        .build(),
        CommandBuilder::new(
            "register_bank_account",
            "Registers a new bank account (one account per user)",
            CommandType::ChatInput,
        )
        .contexts(vec![
            InteractionContextType::Guild,
            InteractionContextType::BotDm,
            InteractionContextType::PrivateChannel,
        ])
        .integration_types(vec![
            ApplicationIntegrationType::GuildInstall,
            ApplicationIntegrationType::UserInstall,
        ])
        .validate()?
        .build(),
        CommandBuilder::new(
            "delete_bank_account",
            "Delete your bank account",
            CommandType::ChatInput,
        )
        .contexts(vec![
            InteractionContextType::Guild,
            InteractionContextType::BotDm,
            InteractionContextType::PrivateChannel,
        ])
        .integration_types(vec![
            ApplicationIntegrationType::GuildInstall,
            ApplicationIntegrationType::UserInstall,
        ])
        .validate()?
        .build(),
        CommandBuilder::new(
            "transfer",
            "Transfer money between users",
            CommandType::ChatInput,
        )
        .option(UserBuilder::new("user", "Who to pay").required(true))
        .option(IntegerBuilder::new("amount", "Amount to transfer").required(true))
        .option(StringBuilder::new("reason", "Reason to transfer").required(false))
        .contexts(vec![
            InteractionContextType::Guild,
            InteractionContextType::BotDm,
            InteractionContextType::PrivateChannel,
        ])
        .integration_types(vec![
            ApplicationIntegrationType::GuildInstall,
            ApplicationIntegrationType::UserInstall,
        ])
        .validate()?
        .build(),
        CommandBuilder::new(
            "salary",
            "Automatically pay someone on a schedule",
            CommandType::ChatInput,
        )
        .option(UserBuilder::new("user", "Who to pay").required(true))
        .option(IntegerBuilder::new("amount", "Amount to transfer").required(true))
        .option(IntegerBuilder::new("interval_hours", "How often to pay").required(true))
        .contexts(vec![
            InteractionContextType::Guild,
            InteractionContextType::BotDm,
            InteractionContextType::PrivateChannel,
        ])
        .integration_types(vec![
            ApplicationIntegrationType::GuildInstall,
            ApplicationIntegrationType::UserInstall,
        ])
        .validate()?
        .build(),
        CommandBuilder::new(
            "balance",
            "Check balance of the user (or yours)",
            CommandType::ChatInput,
        )
        .option(
            UserBuilder::new(
                "user",
                "User to check balance of (if left empty will display your balance)",
            )
            .required(false),
        )
        .contexts(vec![
            InteractionContextType::Guild,
            InteractionContextType::BotDm,
            InteractionContextType::PrivateChannel,
        ])
        .integration_types(vec![
            ApplicationIntegrationType::GuildInstall,
            ApplicationIntegrationType::UserInstall,
        ])
        .validate()?
        .build(),
        CommandBuilder::new(
            "user_bank_information",
            "Check user's bank information (or yours)",
            CommandType::ChatInput,
        )
        .option(
            UserBuilder::new(
                "user",
                "User to check bank information (if left empty will display your information)",
            )
            .required(false),
        )
        .contexts(vec![InteractionContextType::Guild])
        .integration_types(vec![ApplicationIntegrationType::GuildInstall])
        .validate()?
        .build(),
        CommandBuilder::new("salaries", "Check your salaries", CommandType::ChatInput)
            .contexts(vec![
                InteractionContextType::Guild,
                InteractionContextType::BotDm,
                InteractionContextType::PrivateChannel,
            ])
            .integration_types(vec![
                ApplicationIntegrationType::GuildInstall,
                ApplicationIntegrationType::UserInstall,
            ])
            .validate()?
            .build(),
        CommandBuilder::new(
            "remove_salary",
            "Remove salary with an id",
            CommandType::ChatInput,
        )
        .option(
            StringBuilder::new("id", "Provide an id of a salary to remove (in /salaries)")
                .required(true),
        )
        .contexts(vec![
            InteractionContextType::Guild,
            InteractionContextType::BotDm,
            InteractionContextType::PrivateChannel,
        ])
        .integration_types(vec![
            ApplicationIntegrationType::GuildInstall,
            ApplicationIntegrationType::UserInstall,
        ])
        .validate()?
        .build(),
        CommandBuilder::new("sell", "Sell uranium for magells", CommandType::ChatInput)
            .option(
                StringBuilder::new("bank", "Which bank to sell at")
                    .required(true)
                    .choices(configs.banks.clone()),
            )
            .contexts(vec![InteractionContextType::Guild])
            .integration_types(vec![ApplicationIntegrationType::GuildInstall])
            .validate()?
            .build(),
        CommandBuilder::new(
            "buy",
            "Sell magells for uranium, a banker will deliver it to you",
            CommandType::ChatInput,
        )
        .option(IntegerBuilder::new("amount", "How many units of uranium to buy").required(true))
        .option(StringBuilder::new("planet_id", "Planet id to drop off at").required(true))
        .option(
            StringBuilder::new("coordinates", "Delivery coordinates to drop off at").required(true),
        )
        .contexts(vec![InteractionContextType::Guild])
        .integration_types(vec![ApplicationIntegrationType::GuildInstall])
        .validate()?
        .build(),
    ])
}

#[tracing::instrument(fields(user = ?event.author_id()), skip_all, err)]
pub async fn cmd_handler(
    state: Arc<AppState>,
    event: Interaction,
    data: CommandData,
) -> anyhow::Result<()> {
    let result = match data.name.as_str() {
        // they are discontinued due to low usage but they can come back
        //"edit_db" => commands::edit::run(state, &event, &data).await,
        //"get_db" => commands::get::run(state, &event, &data).await,
        //"remove_db" => commands::remove::run(state, &event, &data).await,
        //"search_db" => commands::search::run(state, &event, &data).await,
        "say" => commands::pretzel::say::run(state, event, data).await,
        "edit" => commands::pretzel::edit::run(state, event, data).await,
        "Sentence to Morgoft" => commands::pretzel::morgoft::run(state, event, data).await,
        "Add Employee Role" => commands::add_role_employee::run(state, event, data).await,
        "update_configs" => commands::update_configs::run(state, event, data).await,
        "balance" => bank::commands::balance::run(state, event, data).await,
        "add_magells" => bank::commands::add_pretzels::run(state, event, data).await,
        "remove_magells" => bank::commands::remove_pretzels::run(state, event, data).await,
        "freeze_bank_account" => bank::commands::freeze::run(state, event, data).await,
        "register_bank_account" => bank::commands::register::run(state, event, data).await,
        "delete_bank_account" => bank::commands::delete_account::run(state, event, data).await,
        "user_bank_information" => {
            bank::commands::account_information::run(state, event, data).await
        }
        "transfer" => bank::commands::transfer::run(state, event, data).await,
        "salary" => bank::commands::salary::run(state, event, data).await,
        "salaries" => bank::commands::salaries_list::run(state, event, data).await,
        "remove_salary" => bank::commands::remove_salary::run(state, event, data).await,
        "sell" => bank::commands::deposit::run(state, event, data).await,
        "buy" => bank::commands::withdrawal::run(state, event, data).await,
        // discontinued too
        // "channel_manager" => todo!(),
        // "kitty" => todo!(),
        // "doge" => todo!(),
        _ => unreachable!("Non existent command"),
    };

    if let Err(e) = &result {
        tracing::error!(?e, "AN ERROR!!!!!!!!!!!")
    }
    result
}

#[tracing::instrument(fields(user = ?event.author_id()), skip_all, err)]
pub async fn modal_handler(
    state: Arc<AppState>,
    event: Interaction,
    data: ModalInteractionData,
) -> anyhow::Result<()> {
    let result = match data.custom_id.as_str() {
        id if id.starts_with("say_modal") => {
            commands::pretzel::say::modal(state, event, data).await
        }
        id if id.starts_with("edit_modal") => {
            commands::pretzel::edit::modal(state, event, data).await
        }
        id if id.starts_with("deposit_modal") => {
            bank::commands::deposit::modal(state, event, data).await
        }
        _ => unreachable!("Non existent modal"),
    };

    if let Err(e) = &result {
        tracing::error!(?e, "AN ERROR!!!!!!!!!!!")
    }
    result
}

#[tracing::instrument(fields(user = ?event.author_id()), skip_all, err)]
pub async fn message_component_handler(
    state: Arc<AppState>,
    event: Interaction,
    data: MessageComponentInteractionData,
) -> anyhow::Result<()> {
    let result = match data.custom_id.as_str() {
        "previous_page" => bank::commands::salaries_list::previous_page(state, event, data).await,
        "next_page" => bank::commands::salaries_list::next_page(state, event, data).await,
        "pay" => bank::commands::deposit::pay_button(state, event, data).await,
        "finish_pay" => bank::commands::withdrawal::pay_button(state, event, data).await,
        "refund" => bank::commands::withdrawal::refund_button(state, event, data).await,
        _ => unreachable!("Non existent message component"),
    };

    if let Err(e) = &result {
        tracing::error!(?e, "AN ERROR!!!!!!!!!!!")
    }
    result
}
