use std::{
    borrow::Cow,
    sync::{Arc, OnceLock},
};

use db::{
    helpers::{cash::Cash, execute},
    types::{DatabaseStruct, DbInstruction},
};
use sea_query::ExprTrait;
use tracing::instrument;
use turso::Builder;
use twilight_model::id::{Id, marker::UserMarker};

use crate::{
    commands::deposit::Bank,
    db::internal_types::{BankAccount, BankAccounts, Banks, Salaries, Salary},
};

static DB: OnceLock<DatabaseStruct> = OnceLock::new();

#[instrument(err)]
pub async fn establish_database(database_url: &str) -> anyhow::Result<()> {
    let db = Builder::new_local(database_url)
        //.experimental_custom_types(true) // so turso disabled custom types for sqlite mode however tursopg isn't stable yet so i am not switching but maybe in the future
        .build()
        .await?;
    DB.set(DatabaseStruct {
        database: Arc::new(db),
    })
    .map_err(|_| anyhow::anyhow!("DB is already initialized"))?;

    Ok(())
}

pub fn get_db() -> anyhow::Result<&'static DatabaseStruct> {
    Ok(DB
        .get()
        .ok_or_else(|| anyhow::anyhow!("DB is not initialized"))?)
}

#[instrument(err)]
pub async fn get_salary(id: uuid::Uuid) -> anyhow::Result<Option<Salary>> {
    if id.get_version_num() != 7 {
        anyhow::bail!("Invalid UUID version")
    }

    let db = DB
        .get()
        .ok_or_else(|| anyhow::anyhow!("DB is not initialized"))?;

    let payments = execute(
        &mut db.get_conn().await?,
        vec![DbInstruction::Query {
            query: Cow::Borrowed("SELECT * FROM salaries WHERE id = ?1 LIMIT 1"),
            params: vec![id.as_bytes().as_slice().into()],
        }]
        .as_slice(),
    )
    .await?
    .into_rows();

    if let Some(mut payments) = payments {
        if let Some(row) = payments.next().await? {
            return Ok(Some(row.try_into()?));
        }
    }

    Ok(None)
}

#[instrument(err)]
pub async fn get_coming_salary() -> anyhow::Result<Option<Salary>> {
    let db = DB
        .get()
        .ok_or_else(|| anyhow::anyhow!("DB is not initialized"))?;

    let payments = execute(
        &mut db.get_conn().await?,
        vec![DbInstruction::Query {
            query: Cow::Borrowed("SELECT * FROM salaries ORDER BY run_at ASC LIMIT 1"),
            params: Vec::new(),
        }]
        .as_slice(),
    )
    .await?
    .into_rows();

    if let Some(mut payments) = payments {
        if let Some(row) = payments.next().await? {
            return Ok(Some(row.try_into()?));
        }
    }

    Ok(None)
}

#[instrument(err)]
pub async fn search_salaries(
    bank_account: &BankAccount,
    page: u32,
) -> anyhow::Result<Option<Vec<Salary>>> {
    if bank_account.frozen {
        anyhow::bail!("Frozen account")
    }

    let db = DB
        .get()
        .ok_or_else(|| anyhow::anyhow!("DB is not initialized"))?;

    let per_page = 10;
    let offset = (page - 1) * per_page;

    let payments = execute(
        &mut db.get_conn().await?,
        vec![DbInstruction::Query {
            query: Cow::Borrowed(
                "SELECT * FROM salaries WHERE from_account = ?1 LIMIT ?2 OFFSET ?3",
            ),
            params: vec![
                (bank_account.account_id.get() as i64).into(),
                per_page.into(),
                offset.into(),
            ],
        }]
        .as_slice(),
    )
    .await?
    .into_rows();

    if let Some(mut payments) = payments {
        let mut salaries: Vec<Salary> = Vec::new();
        while let Some(row) = payments.next().await? {
            salaries.push(row.try_into()?);
        }

        return Ok(Some(salaries));
    }

    Ok(None)
}

#[instrument(err)]
pub async fn remove_salary_instruction(id: uuid::Uuid) -> anyhow::Result<DbInstruction> {
    if id.get_version_num() != 7 {
        anyhow::bail!("Invalid UUID version")
    }

    Ok(DbInstruction::Execute {
        execute: Cow::Borrowed("DELETE FROM salaries WHERE id = ?1"),
        params: vec![id.as_bytes().as_slice().into()],
    })
}

#[instrument(err)]
pub async fn edit_salary_instruction(query: &Salary) -> anyhow::Result<DbInstruction> {
    let (sql, query_values) = {
        let columns = vec![
            Salaries::Id,
            Salaries::FromAccount,
            Salaries::ToAccount,
            Salaries::Amount,
            Salaries::IntervalHours,
            Salaries::RunAt,
        ];
        let values: Vec<sea_query::SimpleExpr> = vec![
            query.id.as_bytes().as_slice().into(),
            query.from_account.get().into(),
            query.to_account.get().into(),
            query.amount.into(),
            query.interval_hours.into(),
            query.run_at.strftime("%F %T%.3f").to_string().into(),
        ];

        sea_query::Query::insert()
            .into_table(Salaries::Table)
            .columns(columns)
            .values(values)?
            .on_conflict(
                sea_query::OnConflict::column(Salaries::Id)
                    .update_column(Salaries::RunAt)
                    .to_owned(),
            )
            .build(sea_query::SqliteQueryBuilder)
    };

    let turso_params: Vec<turso::Value> = query_values
        .into_iter()
        .map(|v| {
            Ok(match v {
                sea_query::Value::Int(Some(i)) => turso::Value::Integer(i as i64),
                sea_query::Value::BigInt(Some(i)) => turso::Value::Integer(i),
                sea_query::Value::BigUnsigned(Some(i)) => turso::Value::Integer(i64::try_from(i)?),
                sea_query::Value::Double(Some(f)) => turso::Value::Real(f),
                sea_query::Value::String(Some(s)) => turso::Value::Text(s),
                sea_query::Value::Bool(Some(b)) => turso::Value::Integer(b as i64),
                sea_query::Value::Bytes(Some(b)) => turso::Value::Blob(b),
                other => anyhow::bail!("unsupported sea query value:\n{other:?}"),
            })
        })
        .collect::<anyhow::Result<_>>()?;

    Ok(DbInstruction::Execute {
        execute: sql.into(),
        params: turso_params,
    })
}

#[instrument(err)]
pub async fn edit_bank_account_instruction(
    bank_account: &BankAccount,
) -> anyhow::Result<DbInstruction> {
    let (sql, query_values) = {
        let columns = vec![
            BankAccounts::AccountId,
            BankAccounts::Amount,
            BankAccounts::Frozen,
        ];
        let values: Vec<sea_query::Expr> = vec![
            bank_account.account_id.get().into(),
            bank_account.amount.into(),
            bank_account.frozen.into(),
        ];

        sea_query::Query::insert()
            .into_table(BankAccounts::Table)
            .columns(columns)
            .values(values)?
            .on_conflict(
                sea_query::OnConflict::column(BankAccounts::AccountId)
                    .update_columns([BankAccounts::Frozen, BankAccounts::Amount])
                    .to_owned(),
            )
            .build(sea_query::SqliteQueryBuilder)
    };

    let turso_params: Vec<turso::Value> = query_values
        .into_iter()
        .map(|v| {
            Ok(match v {
                sea_query::Value::Int(Some(i)) => turso::Value::Integer(i as i64),
                sea_query::Value::BigInt(Some(i)) => turso::Value::Integer(i),
                sea_query::Value::BigUnsigned(Some(i)) => turso::Value::Integer(i64::try_from(i)?),
                sea_query::Value::Double(Some(f)) => turso::Value::Real(f),
                sea_query::Value::String(Some(s)) => turso::Value::Text(s),
                sea_query::Value::Bool(Some(b)) => turso::Value::Integer(b as i64),
                sea_query::Value::Bytes(Some(b)) => turso::Value::Blob(b),
                other => anyhow::bail!("unsupported sea query value:\n{other:?}"),
            })
        })
        .collect::<anyhow::Result<_>>()?;

    Ok(DbInstruction::Execute {
        execute: sql.into(),
        params: turso_params,
    })
}

#[instrument(err)]
pub async fn get_bank_account(account_id: Id<UserMarker>) -> anyhow::Result<Option<BankAccount>> {
    let db = DB
        .get()
        .ok_or_else(|| anyhow::anyhow!("DB is not initialized"))?;

    let accounts = execute(
        &mut db.get_conn().await?,
        vec![DbInstruction::Query {
            query: Cow::Borrowed("SELECT * FROM bank_accounts WHERE account_id = ?1 LIMIT 1"),
            params: vec![(account_id.get() as i64).into()],
        }]
        .as_slice(),
    )
    .await?
    .into_rows();

    if let Some(mut accounts) = accounts {
        if let Some(row) = accounts.next().await? {
            return Ok(Some(row.try_into()?));
        }
    }

    Ok(None)
}

#[instrument(err)]
pub async fn delete_bank_account_instruction(
    bank_account: &BankAccount,
) -> anyhow::Result<Vec<DbInstruction>> {
    Ok(vec![
        DbInstruction::Execute {
            execute: Cow::Borrowed("DELETE FROM bank_accounts WHERE account_id = ?1"),
            params: vec![(bank_account.account_id.get() as i64).into()],
        },
        DbInstruction::Execute {
            execute: Cow::Borrowed(
                "DELETE FROM salaries WHERE from_account = ?1 OR to_account = ?1",
            ),
            params: vec![(bank_account.account_id.get() as i64).into()],
        },
    ])
}

#[instrument(err)]
pub async fn transfer_pretzels_instruction(
    from: &BankAccount,
    to: &BankAccount,
    amount: Cash,
) -> anyhow::Result<Vec<DbInstruction>> {
    let ((from_sql, from_query_values), (to_sql, to_query_values)) = {
        let columns = vec![
            BankAccounts::AccountId,
            BankAccounts::Amount,
            BankAccounts::Frozen,
        ];
        let values: Vec<sea_query::Expr> = vec![
            from.account_id.get().into(),
            from.amount.into(),
            from.frozen.into(),
        ];

        let from_query = sea_query::Query::insert()
            .into_table(BankAccounts::Table)
            .columns(columns)
            .values(values)?
            .on_conflict(
                sea_query::OnConflict::column(BankAccounts::AccountId)
                    .update_column(BankAccounts::Frozen)
                    .value(
                        BankAccounts::Amount,
                        sea_query::Expr::col(BankAccounts::Amount)
                            .sub(sea_query::Expr::value(amount)),
                    )
                    .to_owned(),
            )
            .build(sea_query::SqliteQueryBuilder);

        let columns = vec![
            BankAccounts::AccountId,
            BankAccounts::Amount,
            BankAccounts::Frozen,
        ];
        let values: Vec<sea_query::Expr> = vec![
            to.account_id.get().into(),
            to.amount.into(),
            to.frozen.into(),
        ];

        let to_query = sea_query::Query::insert()
            .into_table(BankAccounts::Table)
            .columns(columns)
            .values(values)?
            .on_conflict(
                sea_query::OnConflict::column(BankAccounts::AccountId)
                    .update_column(BankAccounts::Frozen)
                    .value(
                        BankAccounts::Amount,
                        sea_query::Expr::col(BankAccounts::Amount)
                            .add(sea_query::Expr::value(amount)),
                    )
                    .to_owned(),
            )
            .build(sea_query::SqliteQueryBuilder);

        (from_query, to_query)
    };

    let from_turso_params: Vec<turso::Value> = from_query_values
        .into_iter()
        .map(|v| {
            Ok(match v {
                sea_query::Value::Int(Some(i)) => turso::Value::Integer(i as i64),
                sea_query::Value::BigInt(Some(i)) => turso::Value::Integer(i),
                sea_query::Value::BigUnsigned(Some(i)) => turso::Value::Integer(i64::try_from(i)?),
                sea_query::Value::Double(Some(f)) => turso::Value::Real(f),
                sea_query::Value::String(Some(s)) => turso::Value::Text(s),
                sea_query::Value::Bool(Some(b)) => turso::Value::Integer(b as i64),
                sea_query::Value::Bytes(Some(b)) => turso::Value::Blob(b),
                other => anyhow::bail!("unsupported sea query value:\n{other:?}"),
            })
        })
        .collect::<anyhow::Result<_>>()?;

    let to_turso_params: Vec<turso::Value> = to_query_values
        .into_iter()
        .map(|v| {
            Ok(match v {
                sea_query::Value::Int(Some(i)) => turso::Value::Integer(i as i64),
                sea_query::Value::BigInt(Some(i)) => turso::Value::Integer(i),
                sea_query::Value::BigUnsigned(Some(i)) => turso::Value::Integer(i64::try_from(i)?),
                sea_query::Value::Double(Some(f)) => turso::Value::Real(f),
                sea_query::Value::String(Some(s)) => turso::Value::Text(s),
                sea_query::Value::Bool(Some(b)) => turso::Value::Integer(b as i64),
                sea_query::Value::Bytes(Some(b)) => turso::Value::Blob(b),
                other => anyhow::bail!("unsupported sea query value:\n{other:?}"),
            })
        })
        .collect::<anyhow::Result<_>>()?;

    Ok(vec![
        DbInstruction::Execute {
            execute: Cow::Owned(from_sql),
            params: from_turso_params,
        },
        DbInstruction::Execute {
            execute: Cow::Owned(to_sql),
            params: to_turso_params,
        },
    ])
}

#[instrument(err)]
pub async fn update_bank_row_query_instruction(
    bank: &Bank,
    max_rows: usize,
    row_to_remove: Option<i8>,
) -> anyhow::Result<DbInstruction> {
    let table_name = "banks";
    let rows_busy_col = "rows_busy";

    let col = format!(r#""{table_name}"."{rows_busy_col}""#);

    let (sql, query_values) = match row_to_remove {
        None => {
            anyhow::ensure!(max_rows > 0, "max_rows must be at least 1");

            let candidates = format!(
                "[{}]",
                (1..=max_rows)
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            );

            let free_row_sql = format!(
                r#"(SELECT MIN(c.value) FROM json_each(?) AS c
                    WHERE c.value NOT IN (SELECT je.value FROM json_each({col}) AS je))"#
            );

            let append_free_row = sea_query::CaseStatement::new()
                .case(
                    sea_query::Expr::cust_with_values(
                        format!("{free_row_sql} IS NULL"),
                        [candidates.clone()],
                    ),
                    sea_query::Expr::val(Option::<i64>::None),
                )
                .finally(sea_query::Func::cust("json_insert").args([
                    sea_query::Expr::col((Banks::Table, Banks::RowsBusy)).into(),
                    sea_query::Expr::cust(format!(
                        r#"'$[' || json_array_length({col}) || ']'"#
                    )),
                    sea_query::Expr::cust_with_values(free_row_sql, [candidates]),
                ]));

            let columns = vec![Banks::Name, Banks::RowsBusy, Banks::MaxRows];
            let values: Vec<sea_query::Expr> = vec![
                bank.to_string().into(),
                sea_query::Expr::cust("json_array(1)"),
                (max_rows as i64).into(),
            ];

            sea_query::Query::insert()
                .into_table(Banks::Table)
                .columns(columns)
                .values(values)?
                .on_conflict(
                    sea_query::OnConflict::column(Banks::Name)
                        .value(Banks::RowsBusy, append_free_row)
                        .update_column(Banks::MaxRows)
                        .to_owned(),
                )
                .returning(sea_query::ReturningClause::Exprs(vec![
                    sea_query::Expr::col(Banks::Name).into(),
                    sea_query::Expr::col(Banks::RowsBusy).into(),
                    sea_query::Expr::col(Banks::MaxRows).into(),
                    sea_query::Expr::cust(format!(
                        r#"json_extract("{rows_busy_col}", '$[' || (json_array_length("{rows_busy_col}") - 1) || ']') AS "changed_row""#
                    )),
                ]))
                .build(sea_query::SqliteQueryBuilder)
        }
        Some(target) => {
            let target_row = target as i64;

            let remove_strict = sea_query::CaseStatement::new()
                .case(
                    sea_query::Expr::cust_with_values(
                        format!(
                            r#"EXISTS (SELECT 1 FROM json_each({col}) AS je WHERE je.value = ?)"#
                        ),
                        [target_row],
                    ),
                    sea_query::Expr::cust_with_values(
                        format!(
                            r#"(SELECT json_group_array(je.value) FROM json_each({col}) AS je WHERE je.value <> ?)"#
                        ),
                        [target_row],
                    ),
                )
                .finally(sea_query::Expr::val(Option::<i64>::None));

            sea_query::Query::update()
                .table(Banks::Table)
                .value(Banks::RowsBusy, remove_strict)
                .and_where(sea_query::Expr::col(Banks::Name).eq(bank.to_string()))
                .returning(sea_query::ReturningClause::Exprs(vec![
                    sea_query::Expr::col(Banks::Name).into(),
                    sea_query::Expr::col(Banks::RowsBusy).into(),
                    sea_query::Expr::col(Banks::MaxRows).into(),
                    sea_query::Expr::val(target_row).into(),
                ]))
                .build(sea_query::SqliteQueryBuilder)
        }
    };

    let turso_params: Vec<turso::Value> = query_values
        .into_iter()
        .map(|v| {
            Ok(match v {
                sea_query::Value::Int(Some(i)) => turso::Value::Integer(i as i64),
                sea_query::Value::BigInt(Some(i)) => turso::Value::Integer(i),
                sea_query::Value::BigInt(None) => turso::Value::Null,
                sea_query::Value::BigUnsigned(Some(i)) => turso::Value::Integer(i64::try_from(i)?),
                sea_query::Value::Double(Some(f)) => turso::Value::Real(f),
                sea_query::Value::String(Some(s)) => turso::Value::Text(s),
                sea_query::Value::Bool(Some(b)) => turso::Value::Integer(b as i64),
                sea_query::Value::Bytes(Some(b)) => turso::Value::Blob(b),
                other => anyhow::bail!("unsupported sea query value:\n{other:?}"),
            })
        })
        .collect::<anyhow::Result<_>>()?;

    Ok(DbInstruction::Query {
        query: Cow::Owned(sql),
        params: turso_params,
    })
}
