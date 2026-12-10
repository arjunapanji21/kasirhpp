// KasirHPP Rust Core: integer-money HPP engine, double-entry ledger,
// SQLite migrations, and Argon2id PIN auth. See docs/DESIGN.md section 3
// for the formulas and docs/DATABASE.md for the schema and pragmas.

pub mod auth;
pub mod catalog;
pub mod error;
pub mod hpp;
pub mod ledger;
pub mod migrate;

pub use auth::{hash_pin, validate_pin_format, verify_pin};
pub use catalog::{
    get_product_with_hpp, list_categories, list_materials, list_products_with_hpp,
    low_margin_threshold, recalculate_product_hpp, recalculate_products_for_materials,
    upsert_material, upsert_product_recipe, ProductCategory, ProductRecipeInput,
    ProductWithHpp, RawMaterial, RawMaterialInput, RecipeIngredientInput, RecipeLine,
};
pub use error::CoreError;
pub use hpp::{gross_profit, is_low_margin, margin_pct, true_unit_hpp, weighted_average_unit_cost};
pub use ledger::{insert_journal, post_journal, validate_balanced, JournalLine, JournalSource};
pub use migrate::{open_database, run_migrations, user_version};
