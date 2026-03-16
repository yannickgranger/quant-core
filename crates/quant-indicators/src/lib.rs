#![cfg_attr(
    test,
    allow(
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Pure indicator math library for trading.
//!
//! All functions are pure math - no I/O, no async, WASM-compatible.
//!
//! # Example
//!
//! ```ignore
//! use quant_indicators::{Indicator, Sma, Ema};
//! use quant_primitives::Candle;
//!
//! let sma = Sma::new(20).expect("valid period");
//! let series = sma.compute(&candles).expect("sufficient data");
//!
//! // Indicators are composable
//! let ema = Ema::new(20).expect("valid period");
//! let ema_series = ema.compute(&candles).expect("sufficient data");
//! ```

mod test_helpers;

mod atr;
mod bollinger;
mod close;
mod combinators;
mod detrended;
mod efficiency_ratio;
mod ema;
mod error;
pub mod hrp;
mod hull;
mod indicator;
mod ma;
mod ma_type;
mod macd;
mod momentum;
mod rsi;
mod series;
mod sma;
mod stddev;
mod variance_ratio;
mod volume_signal;
mod wma;

pub use atr::{rolling_atr_mean, true_range, Atr};
pub use bollinger::{BollingerBands, BollingerResult};
pub use close::Close;
pub use combinators::{Diff, Lag, Ratio, Scale};
pub use detrended::DetrendedOscillator;
pub use efficiency_ratio::EfficiencyRatio;
pub use ema::Ema;
pub use error::IndicatorError;
pub use hull::HullMa;
pub use indicator::{ClassificationIndicator, Indicator};
pub use ma::Ma;
pub use ma_type::MaType;
pub use macd::Macd;
pub use momentum::Momentum;
pub use rsi::Rsi;
pub use series::Series;
pub use sma::Sma;
pub use stddev::StdDev;
pub use variance_ratio::VarianceRatio;
pub use volume_signal::{VolSignalConfig, VolumeAnomaly, VolumeSignal, VolumeSignalIndicator};
pub use wma::Wma;
