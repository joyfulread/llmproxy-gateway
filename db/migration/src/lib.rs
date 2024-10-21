pub use sea_orm_migration::prelude::*;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20240912_095558_create_user_table::Migration),
            Box::new(m20240912_114405_create_account_table::Migration),
            Box::new(m20240912_141254_create_api_key_table::Migration),
            Box::new(m20240912_170612_create_pending_transactions_table::Migration),
            Box::new(m20240912_170619_create_transactions_table::Migration),
            Box::new(m20240913_150941_create_check_api_key_limit_trigger::Migration),
            Box::new(m20240914_021028_create_deduct_account_procedure::Migration),
            Box::new(m20240915_075759_create_topup_sub_api_key_procedure::Migration),
            Box::new(m20240916_083351_create_deduct_sub_api_key_procedure::Migration),
            Box::new(m20240916_092809_create_add_to_sub_api_key_procedure::Migration),
            Box::new(m20240925_040943_create_user_daily_usage_table::Migration),
            Box::new(m20241016_225246_create_pending_payment_table::Migration),
            Box::new(m20241018_015440_create_payment_table::Migration),
        ]
    }
}

mod m20240912_095558_create_user_table;
mod m20240912_114405_create_account_table;
mod m20240912_141254_create_api_key_table;
mod m20240912_170612_create_pending_transactions_table;
mod m20240912_170619_create_transactions_table;
mod m20240913_150941_create_check_api_key_limit_trigger;
mod m20240914_021028_create_deduct_account_procedure;
mod m20240915_075759_create_topup_sub_api_key_procedure;
mod m20240916_083351_create_deduct_sub_api_key_procedure;
mod m20240916_092809_create_add_to_sub_api_key_procedure;
mod m20240925_040943_create_user_daily_usage_table;
mod m20241016_225246_create_pending_payment_table;
mod m20241018_015440_create_payment_table;
