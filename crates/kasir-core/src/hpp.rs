// True HPP calculations, DESIGN.md section 3.1. All money stays i64 whole
// Rupiah; only physical quantities use f64, and every result is rounded
// deterministically so the same inputs always produce the same stored cost.
//
// Cost basis (M12, Arjuna 2026-12-16): a material's price is its HARGA
// BELI per purchase unit (Rp per Galon, per Kg, per Pack) — what the
// user actually pays and knows — never a per-smallest-unit price the
// user would have to compute by hand. Recipe line cost divides by the
// conversion factor at calculation time, exactly:
//   ceil(usage_base_qty * purchase_price / conversion_factor)
// so Air Galon at Rp 20.000/Galon (36.000 ml) used 200 ml costs
// ceil(200 * 20.000 / 36.000) = Rp 112, with no fractional-Rupiah
// per-ml price ever stored or shown as an input.

/// Cost of one recipe line: `usage_base_qty` base units of a material
/// bought at `purchase_price` Rupiah per purchase unit, where one
/// purchase unit converts to `conversion_factor` base units.
pub fn recipe_line_cost(usage_base_qty: f64, purchase_price: i64, conversion_factor: f64) -> i64 {
    if !usage_base_qty.is_finite()
        || usage_base_qty <= 0.0
        || purchase_price <= 0
        || !conversion_factor.is_finite()
        || conversion_factor <= 0.0
    {
        return 0;
    }
    let line = (usage_base_qty * purchase_price as f64 / conversion_factor).ceil();
    if !line.is_finite() || line <= 0.0 {
        0
    } else if line >= i64::MAX as f64 {
        i64::MAX
    } else {
        line as i64
    }
}

/// Derived per-base-unit cost cache: round(purchase_price / factor).
/// Stored in raw_materials.current_unit_cost for inventory movement
/// snapshots and audit display only — HPP never reads it, because for
/// cheap-per-ml materials it would round to Rp 0 or Rp 1 and distort
/// every recipe line.
pub fn derived_unit_cost(purchase_price: i64, conversion_factor: f64) -> i64 {
    if purchase_price <= 0 || !conversion_factor.is_finite() || conversion_factor <= 0.0 {
        return 0;
    }
    let unit = (purchase_price as f64 / conversion_factor).round();
    if !unit.is_finite() || unit <= 0.0 {
        0
    } else if unit >= i64::MAX as f64 {
        i64::MAX
    } else {
        unit as i64
    }
}

/// Weighted-average purchase price after a purchase receipt, in Rupiah
/// per purchase unit. Previous stock is valued at the previous purchase
/// price; the incoming quantity is already in purchase units (the unit
/// the user buys and prices in). Rounded to the nearest Rupiah.
pub fn weighted_average_purchase_price(
    prev_stock_base_qty: f64,
    prev_purchase_price: i64,
    conversion_factor: f64,
    incoming_purchase_qty: f64,
    incoming_total_cost: i64,
) -> i64 {
    if !incoming_purchase_qty.is_finite() || incoming_purchase_qty <= 0.0 {
        return 0;
    }
    if incoming_total_cost <= 0 {
        return 0;
    }
    let prev_purchase_units = if prev_stock_base_qty > 0.0
        && prev_purchase_price > 0
        && conversion_factor.is_finite()
        && conversion_factor > 0.0
    {
        prev_stock_base_qty / conversion_factor
    } else {
        0.0
    };
    let total_cost = prev_purchase_units * prev_purchase_price as f64 + incoming_total_cost as f64;
    let total_units = prev_purchase_units + incoming_purchase_qty;
    if total_units <= 0.0 {
        return 0;
    }
    let price = (total_cost / total_units).round();
    if !price.is_finite() || price <= 0.0 {
        0
    } else if price >= i64::MAX as f64 {
        i64::MAX
    } else {
        price as i64
    }
}

/// Material HPP + production cost. Each ingredient is
/// (usage_base_qty, purchase_price, conversion_factor).
pub fn true_unit_hpp(ingredients: &[(f64, i64, f64)], unit_production_cost: i64) -> i64 {
    let mut total: i64 = 0;
    for &(qty, purchase_price, conversion_factor) in ingredients {
        total = total.saturating_add(recipe_line_cost(qty, purchase_price, conversion_factor));
    }
    total.saturating_add(unit_production_cost.max(0))
}

pub fn gross_profit(selling_price: i64, true_hpp: i64) -> i64 {
    selling_price.saturating_sub(true_hpp)
}

pub fn margin_pct(selling_price: i64, true_hpp: i64) -> i64 {
    if selling_price <= 0 {
        return 0;
    }
    // i128 intermediate so (price - hpp) * 100 cannot overflow i64.
    let margin = (selling_price as i128 - true_hpp as i128) * 100 / selling_price as i128;
    margin.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

pub fn is_low_margin(margin_pct: i64, threshold_pct: i64) -> bool {
    margin_pct < threshold_pct
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_average_with_previous_stock() {
        // 100 lembar in stock = 10 Pack at Rp 15.000/Pack; buy 5 Pack
        // for Rp 90.000 total: (10 x 15.000 + 90.000) / 15 = 16.000.
        assert_eq!(
            weighted_average_purchase_price(100.0, 15_000, 10.0, 5.0, 90_000),
            16_000
        );
    }

    #[test]
    fn weighted_average_zero_previous_stock() {
        // No stock: 1 Pack for Rp 15.000 is the price.
        assert_eq!(weighted_average_purchase_price(0.0, 0, 10.0, 1.0, 15_000), 15_000);
    }

    #[test]
    fn weighted_average_no_incoming_quantity_returns_zero() {
        assert_eq!(weighted_average_purchase_price(100.0, 15_000, 10.0, 0.0, 90_000), 0);
        assert_eq!(weighted_average_purchase_price(100.0, 15_000, 10.0, -5.0, 90_000), 0);
    }

    #[test]
    fn recipe_line_cost_from_purchase_price() {
        // Arjuna's Air Galon (2026-12-16): Rp 20.000 per Galon,
        // 1 Galon = 36.000 ml, recipe uses 200 ml.
        // ceil(200 * 20.000 / 36.000) = ceil(111,11) = 112.
        assert_eq!(recipe_line_cost(200.0, 20_000, 36_000.0), 112);
        // Exact divisions stay exact: 2 lembar of a Rp 15.000/10-lembar Pack.
        assert_eq!(recipe_line_cost(2.0, 15_000, 10.0), 3000);
        // Guards.
        assert_eq!(recipe_line_cost(0.0, 20_000, 36_000.0), 0);
        assert_eq!(recipe_line_cost(200.0, 0, 36_000.0), 0);
        assert_eq!(recipe_line_cost(200.0, 20_000, 0.0), 0);
    }

    #[test]
    fn derived_unit_cost_is_cache_only() {
        assert_eq!(derived_unit_cost(15_000, 10.0), 1500);
        // Rp 20.000 / 36.000 ml rounds to Rp 1 — exactly why HPP must
        // not use this cache (200 ml would cost Rp 200, not Rp 112).
        assert_eq!(derived_unit_cost(20_000, 36_000.0), 1);
        assert_eq!(derived_unit_cost(0, 10.0), 0);
    }

    #[test]
    fn true_unit_hpp_verified_example() {
        // Roti Bakar Cokelat from harga beli: Roti Rp 15.000/Pack (10
        // lembar), Mentega Rp 120.000/Kg, Selai Rp 200.000/Kg.
        let ingredients = [(2.0, 15_000, 10.0), (15.0, 120_000, 1000.0), (25.0, 200_000, 1000.0)];
        assert_eq!(true_unit_hpp(&ingredients, 1000), 10_800);
        assert_eq!(gross_profit(15_000, 10_800), 4200);
        assert_eq!(margin_pct(15_000, 10_800), 28);
        assert!(!is_low_margin(28, 20));
        assert!(is_low_margin(15, 20));
    }

    #[test]
    fn margin_pct_zero_price_returns_zero() {
        assert_eq!(margin_pct(0, 10_800), 0);
        assert_eq!(margin_pct(-100, 10_800), 0);
    }
}
