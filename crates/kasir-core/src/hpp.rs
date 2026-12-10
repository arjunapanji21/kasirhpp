// True HPP calculations, DESIGN.md section 3.1. All money stays i64 whole
// Rupiah; only physical quantities use f64, and every result is rounded
// deterministically (floor for averages, ceil per recipe line) so the same
// inputs always produce the same stored cost.

pub fn weighted_average_unit_cost(
    prev_qty: f64,
    prev_unit_cost: i64,
    incoming_base_qty: f64,
    incoming_total_cost: i64,
) -> i64 {
    if !incoming_base_qty.is_finite() || incoming_base_qty <= 0.0 {
        return 0;
    }
    if incoming_total_cost <= 0 {
        return 0;
    }
    let total_cost = if prev_qty > 0.0 && prev_unit_cost > 0 {
        prev_qty * prev_unit_cost as f64 + incoming_total_cost as f64
    } else {
        incoming_total_cost as f64
    };
    let total_qty = if prev_qty > 0.0 && prev_unit_cost > 0 {
        prev_qty + incoming_base_qty
    } else {
        incoming_base_qty
    };
    if total_qty <= 0.0 {
        return 0;
    }
    let unit = (total_cost / total_qty).floor();
    if !unit.is_finite() || unit <= 0.0 {
        0
    } else if unit >= i64::MAX as f64 {
        i64::MAX
    } else {
        unit as i64
    }
}

pub fn true_unit_hpp(ingredients: &[(f64, i64)], unit_production_cost: i64) -> i64 {
    let mut total: i64 = 0;
    for &(qty, unit_cost) in ingredients {
        if !qty.is_finite() || qty <= 0.0 || unit_cost <= 0 {
            continue;
        }
        let line = (qty * unit_cost as f64).ceil();
        if !line.is_finite() || line <= 0.0 {
            continue;
        }
        let line = if line >= i64::MAX as f64 { i64::MAX } else { line as i64 };
        total = total.saturating_add(line);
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
        assert_eq!(weighted_average_unit_cost(100.0, 1500, 50.0, 90_000), 1600);
    }

    #[test]
    fn weighted_average_zero_previous_stock() {
        assert_eq!(weighted_average_unit_cost(0.0, 0, 10.0, 15_000), 1500);
    }

    #[test]
    fn weighted_average_no_incoming_quantity_returns_zero() {
        assert_eq!(weighted_average_unit_cost(100.0, 1500, 0.0, 90_000), 0);
        assert_eq!(weighted_average_unit_cost(100.0, 1500, -5.0, 90_000), 0);
    }

    #[test]
    fn true_unit_hpp_verified_example() {
        let ingredients = [(2.0, 1500), (15.0, 120), (25.0, 200)];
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
