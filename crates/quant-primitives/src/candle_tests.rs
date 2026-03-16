use super::*;
use chrono::{TimeZone, Utc};
use rust_decimal_macros::dec;

#[test]
fn create_valid_candle() {
    let ts = Utc::now();
    let candle = Candle::new(dec!(100), dec!(110), dec!(90), dec!(105), dec!(1000), ts)
        .expect("valid candle");
    assert_eq!(candle.open(), dec!(100));
    assert_eq!(candle.high(), dec!(110));
    assert_eq!(candle.low(), dec!(90));
    assert_eq!(candle.close(), dec!(105));
    assert_eq!(candle.volume(), dec!(1000));
}

#[test]
fn high_below_low_fails() {
    let ts = Utc::now();
    let result = Candle::new(dec!(100), dec!(80), dec!(90), dec!(85), dec!(1000), ts);
    assert!(matches!(result, Err(CandleError::HighBelowLow { .. })));
}

#[test]
fn high_equals_low_succeeds() {
    let ts = Utc::now();
    let candle = Candle::new(dec!(100), dec!(100), dec!(100), dec!(100), dec!(500), ts)
        .expect("valid candle");
    assert_eq!(candle.high(), candle.low());
}

#[test]
fn zero_volume_succeeds() {
    let ts = Utc::now();
    let candle =
        Candle::new(dec!(100), dec!(110), dec!(90), dec!(105), dec!(0), ts).expect("valid candle");
    assert_eq!(candle.volume(), dec!(0));
}

#[test]
fn high_below_low_error_contains_values() {
    let ts = Utc::now();
    let result = Candle::new(dec!(100), dec!(80), dec!(90), dec!(85), dec!(1000), ts);
    match result {
        Err(CandleError::HighBelowLow { high, low }) => {
            assert_eq!(high, dec!(80));
            assert_eq!(low, dec!(90));
        }
        _ => panic!("expected HighBelowLow error"),
    }
}

#[test]
fn timestamp_is_preserved() {
    let ts = Utc
        .with_ymd_and_hms(2026, 1, 15, 12, 0, 0)
        .single()
        .expect("valid datetime");
    let candle = Candle::new(dec!(100), dec!(110), dec!(90), dec!(105), dec!(500), ts)
        .expect("valid candle");
    assert_eq!(candle.timestamp(), ts);
}

#[test]
fn serde_roundtrip() {
    let ts = Utc
        .with_ymd_and_hms(2026, 3, 1, 0, 0, 0)
        .single()
        .expect("valid datetime");
    let original = Candle::new(dec!(100), dec!(110), dec!(90), dec!(105), dec!(1000), ts)
        .expect("valid candle");
    let json = serde_json::to_string(&original).expect("valid json");
    let parsed: Candle = serde_json::from_str(&json).expect("valid json");
    assert_eq!(parsed, original);
}

#[test]
fn candle_error_display_high_below_low() {
    let err = CandleError::HighBelowLow {
        high: dec!(80),
        low: dec!(90),
    };
    let msg = err.to_string();
    assert!(msg.contains("80"), "should contain high value");
    assert!(msg.contains("90"), "should contain low value");
}

#[test]
fn candle_error_display_empty_aggregation() {
    let err = CandleError::EmptyAggregation;
    assert!(err.to_string().contains("empty"));
}

#[test]
fn candle_range_empty_slice_returns_none() {
    assert_eq!(CandleRange::from_candles(&[]), None);
}

#[test]
fn candle_range_single_candle() {
    let ts = Utc
        .with_ymd_and_hms(2026, 1, 1, 0, 0, 0)
        .single()
        .expect("valid datetime");
    let candle = Candle::new(dec!(100), dec!(110), dec!(90), dec!(105), dec!(1000), ts)
        .expect("valid candle");
    let range = CandleRange::from_candles(&[candle]).expect("non-empty slice");
    assert_eq!(range.earliest, ts);
    assert_eq!(range.latest, ts);
}

#[test]
fn candle_range_multiple_candles() {
    use chrono::Duration;
    let ts1 = Utc
        .with_ymd_and_hms(2026, 1, 1, 0, 0, 0)
        .single()
        .expect("valid datetime");
    let ts2 = ts1 + Duration::days(5);
    let c1 =
        Candle::new(dec!(100), dec!(110), dec!(90), dec!(105), dec!(1000), ts1).expect("valid");
    let c2 =
        Candle::new(dec!(200), dec!(210), dec!(190), dec!(205), dec!(2000), ts2).expect("valid");
    let range = CandleRange::from_candles(&[c1, c2]).expect("non-empty slice");
    assert_eq!(range.earliest, ts1);
    assert_eq!(range.latest, ts2);
}
