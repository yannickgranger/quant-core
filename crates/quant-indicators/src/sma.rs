//! Simple Moving Average (SMA) indicator.

use quant_primitives::Candle;
use rust_decimal::Decimal;

use crate::error::IndicatorError;
use crate::indicator::Indicator;
use crate::series::Series;

/// Simple Moving Average indicator.
///
/// Computes the arithmetic mean of closing prices over the specified period.
///
/// # Formula
///
/// SMA = (P1 + P2 + ... + Pn) / n
///
/// where P is the closing price and n is the period.
///
/// # Example
///
/// ```ignore
/// use quant_indicators::{Indicator, Sma};
///
/// let sma = Sma::new(20)?;
/// let series = sma.compute(&candles)?;
/// ```
#[derive(Debug, Clone)]
pub struct Sma {
    period: usize,
    name: String,
}

impl Sma {
    /// Create a new SMA indicator with the specified period.
    ///
    /// # Errors
    ///
    /// Returns `InvalidParameter` if period is 0.
    pub fn new(period: usize) -> Result<Self, IndicatorError> {
        if period == 0 {
            return Err(IndicatorError::InvalidParameter {
                message: "SMA period must be > 0".to_string(),
            });
        }
        Ok(Self {
            period,
            name: format!("SMA({})", period),
        })
    }
}

impl Indicator for Sma {
    fn name(&self) -> &str {
        &self.name
    }

    fn warmup_period(&self) -> usize {
        self.period
    }

    fn compute(&self, candles: &[Candle]) -> Result<Series, IndicatorError> {
        if candles.len() < self.period {
            return Err(IndicatorError::InsufficientData {
                required: self.period,
                actual: candles.len(),
            });
        }

        let mut values = Vec::with_capacity(candles.len() - self.period + 1);
        let period_dec = Decimal::from(self.period as u64);

        for window in candles.windows(self.period) {
            let sum: Decimal = window.iter().map(|c| c.close()).sum();
            let avg = sum / period_dec;
            // Safe: windows(n) always yields slices of length n when n > 0
            let ts = window[self.period - 1].timestamp();
            values.push((ts, avg));
        }

        Ok(Series::new(values))
    }
}

#[cfg(test)]
#[path = "sma_tests.rs"]
mod tests;
