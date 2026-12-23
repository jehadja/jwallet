//! Shared schema operations used by registered migrations and fresh-connection setup.
use laravel::db::AnyTransaction;

pub(crate) async fn wallets(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let tables = laravel::config()
        .section::<crate::config::WalletTables>()
        .clone();
    tx.schema()
        .create(tables.physical(&tables.wallet), |table| {
            table.id();
            table.string("holder_type");
            table.big_integer("holder_id");
            table.string("name");
            table.string("slug").index();
            table.uuid("uuid").unique();
            table.string("description").nullable();
            table.json("meta").nullable();
            table.text("balance").default("0");
            table.integer("decimal_places").default(2);
            table.timestamps();
            table.soft_deletes();
            table.unique(["holder_type", "holder_id", "slug"]);
        })
        .await
}

pub(crate) async fn transactions(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let tables = laravel::config()
        .section::<crate::config::WalletTables>()
        .clone();
    tx.schema()
        .create(tables.physical(&tables.transaction), |table| {
            table.id();
            table.string("payable_type");
            table.big_integer("payable_id");
            table
                .foreign_id("wallet_id")
                .references(tables.physical(&tables.wallet))
                .cascade_on_delete();
            table.enumeration("type", ["deposit", "withdraw"]).index();
            table.text("amount");
            table.boolean("confirmed");
            table.json("meta").nullable();
            table.uuid("uuid").unique();
            table.string("bank_method").nullable();
            table.timestamps();
            table.soft_deletes();
            table.index(["payable_type", "payable_id"]);
            table.index(["wallet_id", "confirmed"]);
        })
        .await
}

pub(crate) async fn transfers(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let tables = laravel::config()
        .section::<crate::config::WalletTables>()
        .clone();
    tx.schema()
        .create(tables.physical(&tables.transfer), |table| {
            table.id();
            table
                .foreign_id("deposit_id")
                .references(tables.physical(&tables.transaction))
                .cascade_on_delete();
            table
                .foreign_id("withdraw_id")
                .references(tables.physical(&tables.transaction))
                .cascade_on_delete();
            table
                .foreign_id("from_id")
                .references(tables.physical(&tables.wallet))
                .cascade_on_delete();
            table
                .foreign_id("to_id")
                .references(tables.physical(&tables.wallet))
                .cascade_on_delete();
            let states = ["exchange", "transfer", "paid", "refund", "gift"];
            table
                .enumeration("status", states)
                .default("transfer")
                .index();
            table.enumeration("status_last", states).nullable();
            table.text("discount").default("0");
            table.text("fee").default("0");
            table.json("extra").nullable();
            table.uuid("uuid").unique();
            table.timestamps();
            table.soft_deletes();
        })
        .await
}

pub(crate) async fn purchases(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let tables = laravel::config()
        .section::<crate::config::WalletTables>()
        .clone();
    tx.schema()
        .create(tables.physical(&tables.purchase), |table| {
            table.id();
            table
                .foreign_id("transfer_id")
                .unique()
                .references(tables.physical(&tables.transfer))
                .cascade_on_delete();
            table.big_integer("from_id").unsigned();
            table.big_integer("to_id").unsigned();
            table
                .enumeration("status", ["exchange", "transfer", "paid", "refund", "gift"])
                .default("transfer");
            table.timestamps();
            table.index(["from_id", "to_id", "status", "id"]);
            table.index(["to_id", "status", "id"]);
        })
        .await
}

pub(crate) async fn transfer_history_index(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let tables = laravel::config()
        .section::<crate::config::WalletTables>()
        .clone();
    tx.schema()
        .alter(tables.physical(&tables.transfer), |table| {
            table.index(["from_id", "to_id", "deleted_at", "id"]);
        })
        .await
}
