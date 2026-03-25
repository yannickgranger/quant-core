#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Pure trading primitives — cross-cutting value objects for quantitative finance.
//!
//! Leaf crate: no internal dependencies. Only external: chrono, rust_decimal, serde, thiserror.
//!
//! # Provided types
//!
//! - [`Candle`] — OHLCV bar with timestamp
//! - [`Interval`] — time granularity (minute, hour, day, week)
//! - [`Symbol`] — trading pair (e.g., BTC/USDT)
//! - [`Ticker`] — universal asset identifier with venue/asset class metadata
//! - [`Currency`] — currency code (e.g., USD, BTC)
//! - [`PositionConfig`] — position sizing rules

mod bps;
mod candle;
pub mod crypto_classifier;
mod currency;
mod fraction;
mod interval;
mod percentage;
mod position_config;
mod symbol;
pub mod taxonomy;

pub use bps::{Bps, BpsError};
pub use candle::{Candle, CandleError, CandleQuality, CandleRange, VolumeSource};
pub use currency::Currency;
pub use fraction::{Fraction, FractionError};
pub use interval::{interval_duration, Interval, IntervalError};
pub use percentage::{Percentage, PercentageError};
pub use position_config::{PositionConfig, PositionConfigError};
pub use symbol::{Symbol, SymbolError};
pub use taxonomy::{AssetClass, AssetType, Derivative, Ticker, TickerError, Underlying, VenueType};
