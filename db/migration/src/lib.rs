pub use sea_orm_migration::prelude::*;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20240912_095558_create_user_table::Migration),
            Box::new(m20240912_114405_create_account_table::Migration),
            Box::new(m20240912_141254_create_api_key_table::Migration),
            Box::new(m20240912_153238_create_model_table::Migration),
            Box::new(m20240912_170612_create_pending_transactions_table::Migration),
            Box::new(m20240912_170619_create_transactions_table::Migration),
            Box::new(m20240913_150941_create_check_api_key_limit_trigger::Migration),
            Box::new(m20240914_021028_create_account_deduct_credit_procedure::Migration),
            Box::new(m20240915_075759_create_topup_sub_api_key_procedure::Migration),
            Box::new(m20240915_095842_create_delete_api_key_procedure::Migration),
        ]
    }
}

mod m20240912_095558_create_user_table;
mod m20240912_114405_create_account_table;
mod m20240912_141254_create_api_key_table;
mod m20240912_153238_create_model_table;
mod m20240912_170612_create_pending_transactions_table;
mod m20240912_170619_create_transactions_table;
mod m20240913_150941_create_check_api_key_limit_trigger;
mod m20240914_021028_create_account_deduct_credit_procedure;
mod m20240915_075759_create_topup_sub_api_key_procedure;
mod m20240915_095842_create_delete_api_key_procedure;
