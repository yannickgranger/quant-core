//! Tests for Supertrend indicator.

use chrono::{TimeZone, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::Indicator;

use super::Supertrend;

fn ts(i: i64) -> chrono::DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + i * 3600, 0).unwrap()
}

/// Build a candle with explicit OHLC at a given index (used for timestamp).
fn candle(
    i: i64,
    open: Decimal,
    high: Decimal,
    low: Decimal,
    close: Decimal,
) -> quant_primitives::Candle {
    quant_primitives::Candle::new(open, high, low, close, dec!(1000), ts(i)).unwrap()
}

#[test]
fn new_rejects_zero_period() {
    let err = Supertrend::new(0, dec!(2)).unwrap_err();
    assert!(err.to_string().contains("period must be > 0"));
}

#[test]
fn new_rejects_zero_multiplier() {
    let err = Supertrend::new(14, dec!(0)).unwrap_err();
    assert!(err.to_string().contains("multiplier must be > 0"));
}

#[test]
fn new_rejects_negative_multiplier() {
    let err = Supertrend::new(14, dec!(-1)).unwrap_err();
    assert!(err.to_string().contains("multiplier must be > 0"));
}

#[test]
fn insufficient_data() {
    let st = Supertrend::new(14, dec!(2)).unwrap();
    let candles: Vec<_> = (0..10)
        .map(|i| candle(i, dec!(100), dec!(110), dec!(90), dec!(100)))
        .collect();
    let err = st.compute(&candles).unwrap_err();
    assert!(err.to_string().contains("insufficient data"));
}

#[test]
fn name_includes_params() {
    let st = Supertrend::new(10, dec!(2.5)).unwrap();
    assert_eq!(st.name(), "Supertrend(10,2.5)");
}

#[test]
fn warmup_period_is_atr_period_plus_one() {
    let st = Supertrend::new(10, dec!(2)).unwrap();
    assert_eq!(st.warmup_period(), 11);
}

#[test]
fn uptrend_detected_in_rising_series() {
    // Generate a steadily rising price series
    let candles: Vec<_> = (0..30)
        .map(|i| {
            let base = Decimal::from(100 + i * 2);
            candle(i, base, base + dec!(5), base - dec!(3), base + dec!(3))
        })
        .collect();

    let st = Supertrend::new(10, dec!(2)).unwrap();
    let series = st.compute(&candles).unwrap();

    // After warmup, direction should be +1 (uptrend) for rising prices
    let last_value = series.values().last().unwrap().1;
    assert_eq!(
        last_value,
        dec!(1),
        "Expected uptrend (+1) for rising series"
    );
}

#[test]
fn downtrend_detected_in_falling_series() {
    // Generate a steadily falling price series
    let candles: Vec<_> = (0..30)
        .map(|i| {
            let base = Decimal::from(200 - i * 2);
            candle(i, base, base + dec!(3), base - dec!(5), base - dec!(3))
        })
        .collect();

    let st = Supertrend::new(10, dec!(2)).unwrap();
    let series = st.compute(&candles).unwrap();

    let last_value = series.values().last().unwrap().1;
    assert_eq!(
        last_value,
        dec!(-1),
        "Expected downtrend (-1) for falling series"
    );
}

#[test]
fn trend_flip_on_decisive_move() {
    // Start rising, then drop sharply
    let mut candles = Vec::with_capacity(40);

    // Rising phase: 20 bars
    for i in 0..20 {
        let base = Decimal::from(100 + i * 2);
        candles.push(candle(
            i,
            base,
            base + dec!(3),
            base - dec!(2),
            base + dec!(2),
        ));
    }

    // Sharp drop: 20 bars
    for i in 0..20 {
        let idx = (20 + i) as i64;
        let base = Decimal::from(140 - i * 4); // aggressive drop
        candles.push(candle(
            idx,
            base,
            base + dec!(2),
            base - dec!(5),
            base - dec!(4),
        ));
    }

    let st = Supertrend::new(10, dec!(2)).unwrap();
    let series = st.compute(&candles).unwrap();

    let values = series.values();

    // Early values should be uptrend (+1)
    let early_direction = values[5].1; // 5 bars into output (after warmup)
    assert_eq!(early_direction, dec!(1), "Expected uptrend early");

    // Late values should be downtrend (-1) after the drop
    let late_direction = values.last().unwrap().1;
    assert_eq!(
        late_direction,
        dec!(-1),
        "Expected downtrend after sharp drop"
    );

    // Verify a flip occurred — at least one transition from +1 to -1
    let flips: Vec<_> = values.windows(2).filter(|w| w[0].1 != w[1].1).collect();
    assert!(!flips.is_empty(), "Expected at least one direction flip");
}

#[test]
fn holds_through_minor_pullback() {
    // Strong uptrend with a small dip that should NOT flip
    let mut candles = Vec::with_capacity(30);

    // Strong rise: 15 bars
    for i in 0..15 {
        let base = Decimal::from(100 + i * 3);
        candles.push(candle(
            i,
            base,
            base + dec!(4),
            base - dec!(2),
            base + dec!(3),
        ));
    }

    // Minor pullback: 5 bars, slight dip
    for i in 0..5 {
        let idx = (15 + i) as i64;
        let base = Decimal::from(145 - i); // very small decline
        candles.push(candle(
            idx,
            base,
            base + dec!(3),
            base - dec!(2),
            base - dec!(1),
        ));
    }

    // Resume rise: 10 bars
    for i in 0..10 {
        let idx = (20 + i) as i64;
        let base = Decimal::from(140 + i * 3);
        candles.push(candle(
            idx,
            base,
            base + dec!(4),
            base - dec!(2),
            base + dec!(3),
        ));
    }

    let st = Supertrend::new(10, dec!(3)).unwrap(); // wide multiplier
    let series = st.compute(&candles).unwrap();

    // With wide multiplier (3.0), a minor pullback should NOT flip direction
    let last_direction = series.values().last().unwrap().1;
    assert_eq!(
        last_direction,
        dec!(1),
        "Wide-multiplier Supertrend should hold through minor pullback"
    );
}

#[test]
fn multiplier_affects_sensitivity() {
    // Create a series with moderate volatility
    let candles: Vec<_> = (0..40)
        .map(|i| {
            // Oscillating with slight upward bias
            let base = Decimal::from(100 + i);
            let noise = if i % 3 == 0 { dec!(8) } else { dec!(-5) };
            candle(
                i,
                base,
                base + dec!(6) + noise,
                base - dec!(6),
                base + noise,
            )
        })
        .collect();

    let st_tight = Supertrend::new(10, dec!(1)).unwrap();
    let st_wide = Supertrend::new(10, dec!(3)).unwrap();

    let series_tight = st_tight.compute(&candles).unwrap();
    let series_wide = st_wide.compute(&candles).unwrap();

    // Count direction flips
    let count_flips = |series: &crate::Series| -> usize {
        series
            .values()
            .windows(2)
            .filter(|w| w[0].1 != w[1].1)
            .count()
    };

    let flips_tight = count_flips(&series_tight);
    let flips_wide = count_flips(&series_wide);

    assert!(
        flips_tight >= flips_wide,
        "Tight multiplier ({} flips) should have >= flips than wide ({} flips)",
        flips_tight,
        flips_wide
    );
}

#[test]
fn output_length_is_candles_minus_atr_period() {
    let candles: Vec<_> = (0..30)
        .map(|i| candle(i, dec!(100), dec!(110), dec!(90), dec!(100)))
        .collect();

    let st = Supertrend::new(10, dec!(2)).unwrap();
    let series = st.compute(&candles).unwrap();

    assert_eq!(
        series.len(),
        30 - 10,
        "Output length = candles - atr_period"
    );
}

#[test]
fn output_values_are_only_plus_or_minus_one() {
    let candles: Vec<_> = (0..30)
        .map(|i| {
            let base = Decimal::from(100 + i);
            candle(i, base, base + dec!(5), base - dec!(3), base + dec!(2))
        })
        .collect();

    let st = Supertrend::new(10, dec!(2)).unwrap();
    let series = st.compute(&candles).unwrap();

    for (_, val) in series.values() {
        assert!(
            *val == dec!(1) || *val == dec!(-1),
            "Direction must be +1 or -1, got {}",
            val
        );
    }
}
