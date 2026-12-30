use std::sync::Arc;

use common::{AppState, defer, respond};
use db::helpers::cash::Cash;
use tracing::instrument;
use twilight_model::{
    application::interaction::{
        Interaction,
        application_command::{CommandData, CommandOptionValue},
    },
    channel::message::AllowedMentions,
    id::Id,
};
use twilight_util::builder::embed::EmbedBuilder;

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
    defer(state.clone(), &event, true).await?;

    let user = event
        .member
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("Not a member"))?;
    let author_id = event
        .author_id()
        .ok_or_else(|| anyhow::anyhow!("No author id"))?;
    let user_roles = &user.roles;

    if (!user_roles.contains(&Id::new(1410929363863732234)) // co-owner
            && !user_roles.contains(&Id::new(1410929110502608896)) // owner
            && !user_roles.contains(&Id::new(1559773167780626453)) // magellanic president
            && !user_roles.contains(&Id::new(1569003594152149063))) // high rank officials
        && author_id != Id::new(1021835061433225296)
    // owner of the bot
    {
        respond(state.clone(), &event.token, "Not allowed to run command").await?;
        return Ok(()); // just to suppress error
    }

    let mut user_id = None;
    let mut amount_to_add = None;

    if data.options.is_empty() {
        anyhow::bail!("No options")
    }

    for option in &data.options {
        match (&*option.name, &option.value) {
            ("user", CommandOptionValue::User(user_id2)) => {
                user_id = Some(user_id2.clone());
            }
            ("amount", CommandOptionValue::Integer(amount)) => {
                amount_to_add = Some(amount.clone());
            }
            _ => {}
        }
    }
    let user_id = user_id.ok_or_else(|| anyhow::anyhow!("Missing user option"))?;
    let amount_to_add = amount_to_add.ok_or_else(|| anyhow::anyhow!("Missing amount option"))?;

    let old_bank_account = match get_bank_account(user_id).await? {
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

    if old_bank_account.frozen {
        anyhow::bail!("The account is frozen")
    }

    let new_bank_account = BankAccount {
        account_id: user_id,
        amount: Cash::from_whole(amount_to_add).ok_or_else(|| anyhow::anyhow!("Overflow"))?
            + old_bank_account.amount,
        frozen: old_bank_account.frozen,
    };
    DbTransaction::new(vec![
        edit_bank_account_instruction(&new_bank_account).await?,
    ])
    .run()
    .await?;

    state
        .client
        .create_message(state.configs.logging_channel)
        .embeds(&[EmbedBuilder::new()
            .title("Magells have been spawned out of thin air!!!")
            .color(0x02ff00)
            .description(format!(
                "By: <@{}>\nTo: <@{}>\nAmount: {}<:magell:1587552317228585010>",
                author_id, user_id, amount_to_add
            ))
            .validate()?
            .build()])
        .allowed_mentions(Some(&AllowedMentions::default()))
        .await?;

    respond(
        state.clone(),
        &event.token,
        "Successfully added ~~pretzels~~ magells",
    )
    .await?;

    Ok(())
}
