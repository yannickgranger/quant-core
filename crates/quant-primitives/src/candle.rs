//! OHLCV candle representing price action over a time interval.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CandleError {
    #[error("high ({high}) must be >= low ({low})")]
    HighBelowLow { high: Decimal, low: Decimal },

    #[error("aggregation received empty OHLC data")]
    EmptyAggregation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candle {
    open: Decimal,
    high: Decimal,
    low: Decimal,
    close: Decimal,
    volume: Decimal,
    timestamp: DateTime<Utc>,
}

impl Candle {
    pub fn new(
        open: Decimal,
        high: Decimal,
        low: Decimal,
        close: Decimal,
        volume: Decimal,
        timestamp: DateTime<Utc>,
    ) -> Result<Self, CandleError> {
        if high < low {
            return Err(CandleError::HighBelowLow { high, low });
        }
        Ok(Self {
            open,
            high,
            low,
            close,
            volume,
            timestamp,
        })
    }

    #[must_use]
    pub fn open(&self) -> Decimal {
        self.open
    }

    #[must_use]
    pub fn high(&self) -> Decimal {
        self.high
    }

    #[must_use]
    pub fn low(&self) -> Decimal {
        self.low
    }

    #[must_use]
    pub fn close(&self) -> Decimal {
        self.close
    }

    #[must_use]
    pub fn volume(&self) -> Decimal {
        self.volume
    }

    #[must_use]
    pub fn timestamp(&self) -> DateTime<Utc> {
        self.timestamp
    }
}

/// Time boundaries extracted from a candle slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandleRange {
    pub earliest: DateTime<Utc>,
    pub latest: DateTime<Utc>,
}

impl CandleRange {
    /// Extract time boundaries from a non-empty, sorted candle slice.
    /// Returns `None` if the slice is empty.
    #[must_use]
    pub fn from_candles(candles: &[Candle]) -> Option<Self> {
        let earliest = candles.first()?.timestamp;
        let latest = candles.last()?.timestamp;
        Some(Self { earliest, latest })
    }
}

#[cfg(test)]
#[path = "candle_tests.rs"]
mod tests;
