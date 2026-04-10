#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic
)]

//! Integration test for issue #28 — proves `synthesize_ratio_candles` output is
//! consumable by `Supertrend` end-to-end via the public crate API.
//!
//! This is the missing acceptance criterion from issue #28: "Output is
//! consumable by Supertrend (#27) — integration test with both composed".

use chrono::{DateTime, TimeZone, Utc};
use quant_indicators::{synthesize_ratio_candles, Indicator, Supertrend};
use quant_primitives::Candle;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

fn ts(i: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + i * 3600, 0).unwrap()
}

fn candle(open: Decimal, high: Decimal, low: Decimal, close: Decimal, t: DateTime<Utc>) -> Candle {
    Candle::new(open, high, low, close, dec!(1000), t).expect("valid synthetic candle")
}

#[test]
fn ratio_candles_feed_supertrend_end_to_end() {
    // Series A: linear uptrend (price climbs steadily).
    // Series B: flat (price hovers near constant).
    // Ratio A/B therefore trends up — Supertrend should produce a clean uptrend
    // signal (+1) by the end of the series after the ATR warmup window.
    let a: Vec<Candle> = (0..30)
        .map(|i| {
            let base = dec!(100) + Decimal::from(i * 2);
            candle(base, base + dec!(2), base - dec!(2), base + dec!(1), ts(i))
        })
        .collect();

    let b: Vec<Candle> = (0..30)
        .map(|i| candle(dec!(50), dec!(51), dec!(49), dec!(50), ts(i)))
        .collect();

    // Step 1: synthesize the ratio candles (issue #24 functionality).
    let ratio = synthesize_ratio_candles(&a, &b).expect("ratio synthesis succeeds");
    assert_eq!(
        ratio.len(),
        30,
        "ratio output preserves length when aligned"
    );

    // Sanity check the first ratio bar: open = 100/50 = 2, close = 101/50 = 2.02.
    assert_eq!(ratio[0].open(), dec!(2));
    assert_eq!(ratio[0].close(), dec!(2.02));
    // Max-spread: high = A.high / B.low = 102 / 49.
    assert_eq!(ratio[0].high(), dec!(102) / dec!(49));
    assert_eq!(ratio[0].low(), dec!(98) / dec!(51));

    // Step 2: feed the synthetic candles into Supertrend (issue #27 functionality).
    let st = Supertrend::new(10, dec!(2)).expect("valid Supertrend params");
    let series = st
        .compute(&ratio)
        .expect("Supertrend accepts ratio candles");

    // Step 3: assert end-to-end behaviour.
    assert!(
        !series.is_empty(),
        "Supertrend produces output from ratio candles"
    );

    // The composed pipeline should classify the rising ratio as an uptrend
    // by the end of the series (after the ATR warmup absorbs the early bars).
    let (_, last) = series.last().expect("series has at least one value");
    assert_eq!(
        last,
        dec!(1),
        "rising ratio should produce uptrend (+1) at the end"
    );
}

#[test]
fn ratio_candles_downtrend_feeds_supertrend() {
    // Series A: linear downtrend; Series B: flat → ratio trends down.
    let a: Vec<Candle> = (0..30)
        .map(|i| {
            let base = dec!(200) - Decimal::from(i * 2);
            candle(base, base + dec!(2), base - dec!(2), base - dec!(1), ts(i))
        })
        .collect();

    let b: Vec<Candle> = (0..30)
        .map(|i| candle(dec!(50), dec!(51), dec!(49), dec!(50), ts(i)))
        .collect();

    let ratio = synthesize_ratio_candles(&a, &b).expect("ratio synthesis succeeds");
    let st = Supertrend::new(10, dec!(2)).expect("valid Supertrend params");
    let series = st
        .compute(&ratio)
        .expect("Supertrend accepts ratio candles");

    let (_, last) = series.last().expect("series has at least one value");
    assert_eq!(
        last,
        dec!(-1),
        "falling ratio should produce downtrend (-1) at the end"
    );
}
