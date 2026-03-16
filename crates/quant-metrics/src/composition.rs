//! Portfolio composition — weighted return aggregation.
//!
//! Combines multiple return series with weights into a single portfolio
//! equity curve. Pure math, no I/O.

use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, Datelike, Utc};
use rust_decimal::Decimal;

use crate::MetricsError;

// Re-export analytics and risk_metrics through composition for backward compatibility.
pub use crate::analytics::*;
pub use crate::risk_metrics::*;

/// Per-leg return lookup: timestamp → return value.
type ReturnLookup = HashMap<DateTime<Utc>, Decimal>;

/// Observation frequency of a return series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frequency {
    Hourly,
    FourHour,
    Daily,
    Weekly,
}

impl Frequency {
    /// Trading periods per year for this frequency.
    ///
    /// Crypto trades 24/7/365, equities ~252 days. We use the crypto
    /// convention (365 days) for daily since the return series doesn't
    /// know asset class. Callers can override via metrics functions.
    pub fn periods_per_year(self) -> u32 {
        match self {
            Frequency::Hourly => 8760,   // 365 * 24
            Frequency::FourHour => 2190, // 365 * 6
            Frequency::Daily => 365,
            Frequency::Weekly => 52,
        }
    }

    /// Infer frequency from median timestamp spacing.
    pub fn infer(timestamps: &[DateTime<Utc>]) -> Result<Self, MetricsError> {
        if timestamps.len() < 2 {
            return Err(MetricsError::InsufficientData {
                required: 2,
                actual: timestamps.len(),
            });
        }

        // Compute median gap in seconds
        let mut gaps: Vec<i64> = timestamps
            .windows(2)
            .map(|w| (w[1] - w[0]).num_seconds())
            .filter(|&g| g > 0)
            .collect();

        if gaps.is_empty() {
            return Err(MetricsError::InvalidParameter(
                "all timestamp gaps are zero or negative".into(),
            ));
        }

        gaps.sort_unstable();
        let median = gaps[gaps.len() / 2];

        match median {
            0..=5400 => Ok(Frequency::Hourly),       // <= 1.5h
            5401..=18000 => Ok(Frequency::FourHour), // 1.5h - 5h
            18001..=259200 => Ok(Frequency::Daily),  // 5h - 3d
            _ => Ok(Frequency::Weekly),              // > 3d
        }
    }
}

/// A single return observation.
#[derive(Debug, Clone, Copy)]
pub struct ReturnPoint {
    pub timestamp: DateTime<Utc>,
    pub value: Decimal,
}

/// A timestamped series of returns with a label and frequency.
#[derive(Debug, Clone)]
pub struct ReturnSeries {
    pub label: String,
    pub points: Vec<ReturnPoint>,
    pub frequency: Frequency,
}

/// An equity point (timestamp + value) for portfolio output.
#[derive(Debug, Clone)]
pub struct PortfolioEquityPoint {
    pub timestamp: DateTime<Utc>,
    pub value: Decimal,
}

/// Result of portfolio composition.
#[derive(Debug, Clone)]
pub struct CompositionResult {
    /// Portfolio equity curve.
    pub equity_curve: Vec<PortfolioEquityPoint>,
    /// Per-leg equity curves (same timeline as portfolio).
    pub leg_equity_curves: Vec<Vec<PortfolioEquityPoint>>,
    /// Periods per year (derived from frequency).
    pub periods_per_year: u32,
    /// Per-leg labels for reference.
    pub leg_labels: Vec<String>,
}

impl CompositionResult {
    /// Extract equity values as `Vec<Decimal>` for feeding to metrics functions.
    pub fn equity_values(&self) -> Vec<Decimal> {
        self.equity_curve.iter().map(|p| p.value).collect()
    }

    /// Extract per-leg equity values for feeding to metrics functions.
    pub fn leg_equity_values(&self, leg_index: usize) -> Option<Vec<Decimal>> {
        self.leg_equity_curves
            .get(leg_index)
            .map(|curve| curve.iter().map(|p| p.value).collect())
    }
}

impl ReturnSeries {
    /// Derive a return series from an equity curve.
    ///
    /// Returns `r(t) = (EC(t) - EC(t-1)) / EC(t-1)` for each consecutive pair.
    /// Frequency is inferred from timestamp spacing.
    pub fn from_equity_curve<S: Into<String>>(
        label: S,
        timestamps: &[DateTime<Utc>],
        values: &[Decimal],
    ) -> Result<Self, MetricsError> {
        if timestamps.len() != values.len() {
            return Err(MetricsError::InvalidParameter(
                "timestamps and values must have same length".into(),
            ));
        }
        if timestamps.len() < 2 {
            return Err(MetricsError::InsufficientData {
                required: 2,
                actual: timestamps.len(),
            });
        }

        let frequency = Frequency::infer(timestamps)?;

        let points: Vec<ReturnPoint> = timestamps
            .windows(2)
            .zip(values.windows(2))
            .filter_map(|(ts, vs)| {
                if vs[0] == Decimal::ZERO {
                    None
                } else {
                    Some(ReturnPoint {
                        timestamp: ts[1],
                        value: (vs[1] - vs[0]) / vs[0],
                    })
                }
            })
            .collect();

        Ok(Self {
            label: label.into(),
            points,
            frequency,
        })
    }
}

/// Validate that all legs share one frequency and weights sum to 1.0.
fn validate_compose_inputs(legs: &[(&ReturnSeries, Decimal)]) -> Result<Frequency, MetricsError> {
    if legs.is_empty() {
        return Err(MetricsError::InvalidParameter(
            "at least one leg required".into(),
        ));
    }

    let frequency = legs[0].0.frequency;
    for (series, _) in legs.iter().skip(1) {
        if series.frequency != frequency {
            return Err(MetricsError::InvalidParameter(format!(
                "frequency mismatch: leg '{}' is {:?} but leg '{}' is {:?}",
                legs[0].0.label, frequency, series.label, series.frequency,
            )));
        }
    }

    let weight_sum: Decimal = legs.iter().map(|(_, w)| w).sum();
    let tolerance = Decimal::new(1, 3); // 0.001
    if (weight_sum - Decimal::ONE).abs() > tolerance {
        return Err(MetricsError::InvalidParameter(format!(
            "weights sum to {weight_sum}, expected 1.0 (tolerance: {tolerance})",
        )));
    }

    Ok(frequency)
}

type Timeline = Vec<DateTime<Utc>>;
type ReturnLookups = Vec<std::collections::HashMap<DateTime<Utc>, Decimal>>;

/// Build the union timeline and per-leg return lookups for `compose`.
fn build_compose_timeline(
    legs: &[(&ReturnSeries, Decimal)],
) -> Result<(Timeline, ReturnLookups), MetricsError> {
    let mut all_timestamps = BTreeSet::new();
    for (series, _) in legs {
        for point in &series.points {
            all_timestamps.insert(point.timestamp);
        }
    }

    let timeline: Vec<DateTime<Utc>> = all_timestamps.into_iter().collect();
    if timeline.is_empty() {
        return Err(MetricsError::InsufficientData {
            required: 1,
            actual: 0,
        });
    }

    // Build per-leg return lookup (timestamp -> return value)
    let leg_lookups: Vec<ReturnLookup> = legs
        .iter()
        .map(|(series, _)| {
            series
                .points
                .iter()
                .map(|p| (p.timestamp, p.value))
                .collect()
        })
        .collect();

    Ok((timeline, leg_lookups))
}

/// Compose multiple return series into a portfolio equity curve.
///
/// `legs` is a slice of (return series, weight) pairs.
/// `capital` is the starting portfolio value.
///
/// All legs must have the same frequency. Weights must sum to 1.0 (within tolerance).
pub fn compose(
    legs: &[(&ReturnSeries, Decimal)],
    capital: Decimal,
) -> Result<CompositionResult, MetricsError> {
    let frequency = validate_compose_inputs(legs)?;
    let (timeline, leg_lookups) = build_compose_timeline(legs)?;

    // Compose: R(t) = Σ w_i * r_i(t), EC(t) = EC(t-1) * (1 + R(t))
    let synthetic_t0 = timeline[0] - chrono::Duration::seconds(1);

    let mut equity_curve = Vec::with_capacity(timeline.len() + 1);
    equity_curve.push(PortfolioEquityPoint {
        timestamp: synthetic_t0,
        value: capital,
    });

    // Per-leg equity curves: each leg starts at weight * capital
    let mut leg_equity_curves: Vec<Vec<PortfolioEquityPoint>> = legs
        .iter()
        .map(|(_, weight)| {
            let mut curve = Vec::with_capacity(timeline.len() + 1);
            curve.push(PortfolioEquityPoint {
                timestamp: synthetic_t0,
                value: *weight * capital,
            });
            curve
        })
        .collect();
    let mut leg_values: Vec<Decimal> = legs.iter().map(|(_, w)| *w * capital).collect();

    let mut current_value = capital;
    for &ts in &timeline {
        let mut portfolio_return = Decimal::ZERO;

        for (i, ((_, weight), lookup)) in legs.iter().zip(leg_lookups.iter()).enumerate() {
            let leg_return = lookup.get(&ts).copied().unwrap_or(Decimal::ZERO);
            portfolio_return += *weight * leg_return;

            leg_values[i] *= Decimal::ONE + leg_return;
            leg_equity_curves[i].push(PortfolioEquityPoint {
                timestamp: ts,
                value: leg_values[i],
            });
        }

        current_value *= Decimal::ONE + portfolio_return;
        equity_curve.push(PortfolioEquityPoint {
            timestamp: ts,
            value: current_value,
        });
    }

    let leg_labels = legs.iter().map(|(s, _)| s.label.clone()).collect();

    Ok(CompositionResult {
        equity_curve,
        leg_equity_curves,
        periods_per_year: frequency.periods_per_year(),
        leg_labels,
    })
}

// ---------------------------------------------------------------------------
// Mixed-frequency composition with rebalancing
// ---------------------------------------------------------------------------

/// Rebalancing mode for portfolio composition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebalanceMode {
    /// Buy-and-hold: weights drift with performance.
    None,
    /// Reset weights to target every period.
    Daily,
    /// Reset weights to target at each week boundary (Monday).
    Weekly,
    /// Reset weights to target at each month boundary.
    Monthly,
    /// Reset weights to target at each quarter boundary.
    Quarterly,
}

/// A rebalance event recording when and how much turnover occurred.
#[derive(Debug, Clone)]
pub struct RebalanceEvent {
    pub timestamp: DateTime<Utc>,
    pub turnover: Decimal,
    pub weights_before: Vec<Decimal>,
    pub weights_after: Vec<Decimal>,
}

/// An entry in a time-varying weight schedule.
#[derive(Debug, Clone)]
pub struct WeightScheduleEntry {
    pub date: DateTime<Utc>,
    pub weights: Vec<Decimal>,
}

/// Allocation method for portfolio composition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllocationMethod {
    /// Use weights as provided (user-specified).
    Custom,
    /// Equal weight: 1/N for each leg.
    EqualWeight,
    /// Inverse volatility: allocate inversely proportional to trailing vol.
    InverseVol {
        /// Lookback window in periods for volatility calculation.
        lookback: usize,
    },
    /// Hierarchical Risk Parity: correlation-aware diversification weights.
    Hrp,
}

/// Options for mixed-frequency portfolio composition.
#[derive(Debug, Clone)]
pub struct ComposeOptions {
    pub capital: Decimal,
    pub rebalance: RebalanceMode,
    pub weight_schedule: Vec<WeightScheduleEntry>,
    pub allocation: AllocationMethod,
}

/// Result of mixed-frequency composition with rebalancing.
#[derive(Debug, Clone)]
pub struct MixedCompositionResult {
    pub equity_curve: Vec<PortfolioEquityPoint>,
    pub leg_equity_curves: Vec<Vec<PortfolioEquityPoint>>,
    pub periods_per_year: u32,
    pub leg_labels: Vec<String>,
    /// Initial weights as computed by the allocation method (before any drift).
    pub effective_weights: Vec<(String, Decimal)>,
    pub final_weights: Vec<(String, Decimal)>,
    pub rebalance_events: Vec<RebalanceEvent>,
    pub margin_call: bool,
    pub warnings: Vec<String>,
}

/// Resolve current target weights from a schedule, falling back to defaults.
fn resolve_target_weights(
    ts: DateTime<Utc>,
    schedule: &[WeightScheduleEntry],
    default: &[Decimal],
) -> Vec<Decimal> {
    let mut current = default.to_vec();
    for entry in schedule {
        if ts >= entry.date {
            current.clone_from(&entry.weights);
        }
    }
    current
}

/// Forward-fill returns: use actual return if available, else carry last known.
/// Before a leg's first observation, return is zero (don't fabricate data).
fn forward_fill_returns(
    ts: DateTime<Utc>,
    n_legs: usize,
    leg_lookups: &[ReturnLookup],
    leg_first_ts: &[Option<DateTime<Utc>>],
    last_known_return: &mut [Decimal],
) {
    for i in 0..n_legs {
        if let Some(r) = leg_lookups[i].get(&ts) {
            last_known_return[i] = *r;
        }
        if let Some(first) = leg_first_ts[i] {
            if ts < first {
                last_known_return[i] = Decimal::ZERO;
            }
        }
    }
}

/// Mutable state for rebalance period tracking.
#[derive(Default)]
struct RebalanceState {
    last_day: Option<u32>,
    last_week: Option<u32>,
    last_month: Option<u32>,
    last_quarter: Option<u32>,
}

/// Returns true (and updates `slot`) when `current` differs from the stored value.
/// Suppresses the first observation so the initial period is never a rebalance.
fn period_changed(slot: &mut Option<u32>, current: u32, is_first: bool) -> bool {
    if *slot == Some(current) {
        return false;
    }
    *slot = Some(current);
    !is_first
}

/// Check whether a rebalance should fire at this timestamp.
fn should_rebalance(
    mode: &RebalanceMode,
    ts: DateTime<Utc>,
    is_first: bool,
    state: &mut RebalanceState,
) -> bool {
    match mode {
        RebalanceMode::None => false,
        RebalanceMode::Daily => period_changed(&mut state.last_day, ts.ordinal(), is_first),
        RebalanceMode::Weekly => {
            period_changed(&mut state.last_week, ts.iso_week().week(), is_first)
        }
        RebalanceMode::Monthly => period_changed(&mut state.last_month, ts.month(), is_first),
        RebalanceMode::Quarterly => {
            period_changed(&mut state.last_quarter, (ts.month() - 1) / 3, is_first)
        }
    }
}

/// Execute a rebalance: reset dollar allocations to target weights.
/// Returns turnover (sum of absolute weight changes).
fn execute_rebalance(
    dollar_alloc: &mut [Decimal],
    total: Decimal,
    target_weights: &[Decimal],
) -> (Decimal, Vec<Decimal>) {
    let weights_before: Vec<Decimal> = dollar_alloc.iter().map(|d| *d / total).collect();
    let mut turnover = Decimal::ZERO;
    for i in 0..dollar_alloc.len() {
        let old_w = dollar_alloc[i] / total;
        turnover += (target_weights[i] - old_w).abs();
        dollar_alloc[i] = target_weights[i] * total;
    }
    (turnover, weights_before)
}

/// Compute inverse-volatility weights from return series.
///
/// Returns `(weights, warnings)`. If a leg has zero vol or insufficient data,
/// warnings are emitted and fallback behavior is applied.
fn compute_inverse_vol_weights(
    series: &[ReturnSeries],
    lookback: usize,
) -> (Vec<Decimal>, Vec<String>) {
    let mut warnings = Vec::new();
    let n = series.len();
    let mut vols: Vec<f64> = Vec::with_capacity(n);

    for s in series {
        let returns: Vec<f64> = s
            .points
            .iter()
            .rev()
            .take(lookback)
            .map(|p| p.value.try_into().unwrap_or(0.0))
            .collect();

        if returns.len() < lookback {
            warnings.push(format!(
                "leg '{}': only {} periods available for {}-period lookback",
                s.label,
                returns.len(),
                lookback
            ));
        }

        if returns.len() < 2 {
            vols.push(0.0);
            continue;
        }

        let mean: f64 = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance: f64 =
            returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (returns.len() - 1) as f64;
        vols.push(variance.sqrt());
    }

    // Check for zero-vol legs
    let has_zero = vols.iter().any(|v| *v < 1e-12);
    if has_zero {
        warnings.push("zero volatility detected in one or more legs — using equal weights".into());
        let equal_w = Decimal::ONE / Decimal::from(n as u32);
        return (vec![equal_w; n], warnings);
    }

    // Inverse vol: w_i = (1/σ_i) / Σ(1/σ_j)
    let inv_vols: Vec<f64> = vols.iter().map(|v| 1.0 / v).collect();
    let sum_inv: f64 = inv_vols.iter().sum();

    let weights: Vec<Decimal> = inv_vols
        .iter()
        .map(|iv| Decimal::try_from(iv / sum_inv).unwrap_or(Decimal::ZERO))
        .collect();

    (weights, warnings)
}

/// Compute Hierarchical Risk Parity weights from return series.
///
/// Three-phase algorithm:
/// 1. Correlation → distance matrix → agglomerative clustering (average linkage)
/// 2. Build dendrogram (binary tree of clusters)
/// 3. Recursive bisection with inverse-variance weighting
///
/// Returns `(weights, warnings)`. Falls back to equal weights on insufficient data
/// or zero-variance legs.
fn compute_hrp_weights(series: &[ReturnSeries]) -> (Vec<Decimal>, Vec<String>) {
    let mut warnings = Vec::new();
    let n = series.len();

    if n <= 1 {
        return (vec![Decimal::ONE; n], warnings);
    }

    let min_obs = 30;

    // Per-leg returns: each leg keeps ALL its own observations for variance.
    let per_leg: Vec<Vec<f64>> = series
        .iter()
        .map(|s| {
            s.points
                .iter()
                .map(|p| p.value.try_into().unwrap_or(0.0))
                .collect()
        })
        .collect();

    // Check per-leg minimum observations
    for (i, returns) in per_leg.iter().enumerate() {
        if returns.len() < min_obs {
            warnings.push(format!(
                "HRP: leg '{}' has only {} observations (< {min_obs}) — using equal weights",
                series[i].label,
                returns.len()
            ));
            let w = Decimal::ONE / Decimal::from(n as u32);
            return (vec![w; n], warnings);
        }
    }

    // Per-leg means and variances from ALL observations (no data loss)
    let means: Vec<f64> = per_leg.iter().map(|r| hrp_mean(r)).collect();
    let variances: Vec<f64> = per_leg
        .iter()
        .enumerate()
        .map(|(i, r)| hrp_variance(r, means[i]))
        .collect();

    // Check for zero-variance legs
    if variances.iter().any(|v| *v < 1e-20) {
        warnings.push("HRP: zero variance detected — using equal weights".into());
        let w = Decimal::ONE / Decimal::from(n as u32);
        return (vec![w; n], warnings);
    }

    // Per-leg timestamp lookup for pairwise intersection
    let ts_lookups: Vec<HashMap<DateTime<Utc>, f64>> = series
        .iter()
        .map(|s| {
            s.points
                .iter()
                .map(|p| (p.timestamp, p.value.try_into().unwrap_or(0.0)))
                .collect()
        })
        .collect();

    // Step 1: Pairwise correlation matrix — each pair uses only their
    // common timestamps, preserving maximum data per pair (#1355).
    let corr = hrp_pairwise_correlation(&ts_lookups, series, min_obs, &mut warnings);
    let dist = hrp_distance_matrix(&corr);

    // Pairwise deletion can produce non-PSD matrices. Detect via triangle
    // inequality violations in the distance matrix — these would corrupt
    // the UPGMA dendrogram.
    if !hrp_check_triangle_inequality(&dist) {
        warnings.push(
            "HRP: pairwise correlation matrix may not be positive semi-definite \
             (triangle inequality violated) — dendrogram quality degraded"
                .into(),
        );
    }

    // Step 2: Build dendrogram
    let tree = hrp_build_dendrogram(&dist, n);

    // Step 3: Recursive bisection (uses per-leg variances from full data)
    let mut weights_f64 = vec![0.0; n];
    hrp_recursive_bisect(&tree, &variances, 1.0, &mut weights_f64);

    // Convert to Decimal
    let weights: Vec<Decimal> = weights_f64
        .iter()
        .map(|w| {
            let scaled = (w * 1_000_000.0).round() / 1_000_000.0;
            Decimal::try_from(scaled).unwrap_or(Decimal::ZERO)
        })
        .collect();

    (weights, warnings)
}

fn hrp_mean(data: &[f64]) -> f64 {
    data.iter().sum::<f64>() / data.len() as f64
}

fn hrp_variance(data: &[f64], mean: f64) -> f64 {
    data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (data.len() - 1) as f64
}

/// Pairwise Pearson correlation: each (i,j) pair is computed using only the
/// timestamps where BOTH legs have data. This avoids global intersection
/// which throws away data when one leg has gaps.
fn hrp_pairwise_correlation(
    ts_lookups: &[HashMap<DateTime<Utc>, f64>],
    series: &[ReturnSeries],
    min_obs: usize,
    warnings: &mut Vec<String>,
) -> Vec<Vec<f64>> {
    let n = ts_lookups.len();
    let mut corr = vec![vec![1.0; n]; n];

    for i in 0..n {
        for j in (i + 1)..n {
            // Collect returns at timestamps common to both legs
            let (ri, rj): (Vec<f64>, Vec<f64>) = ts_lookups[i]
                .iter()
                .filter_map(|(ts, &vi)| ts_lookups[j].get(ts).map(|&vj| (vi, vj)))
                .unzip();

            let common = ri.len();
            let longer = ts_lookups[i].len().max(ts_lookups[j].len());

            if common < min_obs {
                // Not enough shared data — assume zero correlation (conservative)
                warnings.push(format!(
                    "HRP: pair ('{}','{}') has only {} common observations (< {min_obs}) — assuming zero correlation",
                    series[i].label, series[j].label, common
                ));
                corr[i][j] = 0.0;
                corr[j][i] = 0.0;
                continue;
            }

            // Warn when significant data is lost for this pair (only when
            // we actually compute correlation — avoids contradicting the
            // zero-correlation fallback above)
            if common < longer * 80 / 100 {
                warnings.push(format!(
                    "HRP: pair ('{}','{}') shares only {}/{} timestamps — correlation may be noisy",
                    series[i].label, series[j].label, common, longer
                ));
            }

            // Pairwise mean and covariance on shared observations only
            let mean_i = ri.iter().sum::<f64>() / common as f64;
            let mean_j = rj.iter().sum::<f64>() / common as f64;

            let cov: f64 = ri
                .iter()
                .zip(rj.iter())
                .map(|(a, b)| (a - mean_i) * (b - mean_j))
                .sum::<f64>()
                / (common - 1) as f64;

            let var_i: f64 =
                ri.iter().map(|x| (x - mean_i).powi(2)).sum::<f64>() / (common - 1) as f64;
            let var_j: f64 =
                rj.iter().map(|x| (x - mean_j).powi(2)).sum::<f64>() / (common - 1) as f64;

            let denom = var_i.sqrt() * var_j.sqrt();
            let r = if denom < 1e-20 {
                0.0
            } else {
                (cov / denom).clamp(-1.0, 1.0)
            };

            corr[i][j] = r;
            corr[j][i] = r;
        }
    }

    corr
}

/// Convert correlation to distance: d(i,j) = sqrt((1 - corr(i,j)) / 2)
fn hrp_distance_matrix(corr: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = corr.len();
    let mut dist = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in (i + 1)..n {
            let d = ((1.0 - corr[i][j]) / 2.0).sqrt();
            dist[i][j] = d;
            dist[j][i] = d;
        }
    }
    dist
}

/// Check triangle inequality on distance matrix: d(i,k) <= d(i,j) + d(j,k).
/// Violations indicate a non-PSD correlation matrix from pairwise deletion.
fn hrp_check_triangle_inequality(dist: &[Vec<f64>]) -> bool {
    let n = dist.len();
    for i in 0..n {
        for j in (i + 1)..n {
            for k in (j + 1)..n {
                let eps = 1e-9;
                if dist[i][k] > dist[i][j] + dist[j][k] + eps
                    || dist[i][j] > dist[i][k] + dist[j][k] + eps
                    || dist[j][k] > dist[i][j] + dist[i][k] + eps
                {
                    return false;
                }
            }
        }
    }
    true
}

#[derive(Debug)]
enum HrpClusterNode {
    Leaf(usize),
    Branch {
        left: Box<HrpClusterNode>,
        right: Box<HrpClusterNode>,
    },
}

/// Find the pair of active nodes with the smallest distance.
fn hrp_find_closest_pair(
    nodes: &[Option<HrpClusterNode>],
    work_dist: &[Vec<f64>],
) -> (usize, usize) {
    let active: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| n.as_ref().map(|_| i))
        .collect();

    let mut min_d = f64::INFINITY;
    let mut best = (active[0], *active.get(1).unwrap_or(&active[0]));
    for (ai, &i) in active.iter().enumerate() {
        for &j in &active[ai + 1..] {
            if work_dist[i][j] < min_d {
                min_d = work_dist[i][j];
                best = (i, j);
            }
        }
    }
    best
}

/// Update the distance matrix after merging clusters `ci` and `cj` (UPGMA linkage).
/// Invalidates column/row `cj` by setting distances to infinity.
fn hrp_update_distances(
    nodes: &[Option<HrpClusterNode>],
    work_dist: &mut [Vec<f64>],
    sizes: &[usize],
    ci: usize,
    cj: usize,
    size_merged: usize,
) {
    for k in 0..nodes.len() {
        if k == ci || k == cj || nodes[k].is_none() {
            continue;
        }
        let d_new = (work_dist[ci][k] * sizes[ci] as f64 + work_dist[cj][k] * sizes[cj] as f64)
            / size_merged as f64;
        work_dist[ci][k] = d_new;
        work_dist[k][ci] = d_new;
    }
    for val in &mut work_dist[cj] {
        *val = f64::INFINITY;
    }
    for row in work_dist.iter_mut() {
        row[cj] = f64::INFINITY;
    }
}

/// Build dendrogram via agglomerative clustering with weighted average linkage (UPGMA).
fn hrp_build_dendrogram(dist: &[Vec<f64>], n: usize) -> HrpClusterNode {
    if n == 1 {
        return HrpClusterNode::Leaf(0);
    }

    let mut nodes: Vec<Option<HrpClusterNode>> =
        (0..n).map(|i| Some(HrpClusterNode::Leaf(i))).collect();
    let mut work_dist: Vec<Vec<f64>> = dist.to_vec();
    let mut sizes: Vec<usize> = vec![1; n];

    for _ in 0..(n - 1) {
        let (ci, cj) = hrp_find_closest_pair(&nodes, &work_dist);

        let Some(left) = nodes[ci].take() else {
            continue;
        };
        let Some(right) = nodes[cj].take() else {
            nodes[ci] = Some(left);
            continue;
        };

        let size_merged = sizes[ci] + sizes[cj];
        hrp_update_distances(&nodes, &mut work_dist, &sizes, ci, cj, size_merged);
        sizes[ci] = size_merged;

        nodes[ci] = Some(HrpClusterNode::Branch {
            left: Box::new(left),
            right: Box::new(right),
        });
    }

    nodes
        .into_iter()
        .find_map(|n| n)
        .unwrap_or(HrpClusterNode::Leaf(0))
}

/// Walk the dendrogram, splitting weight between subtrees using inverse-variance.
fn hrp_recursive_bisect(node: &HrpClusterNode, variances: &[f64], weight: f64, out: &mut [f64]) {
    match node {
        HrpClusterNode::Leaf(i) => {
            out[*i] = weight;
        }
        HrpClusterNode::Branch { left, right } => {
            let var_left = hrp_cluster_variance(left, variances);
            let var_right = hrp_cluster_variance(right, variances);
            let total = var_left + var_right;

            if total < 1e-30 {
                hrp_recursive_bisect(left, variances, weight * 0.5, out);
                hrp_recursive_bisect(right, variances, weight * 0.5, out);
            } else {
                let alpha = 1.0 - var_left / total;
                hrp_recursive_bisect(left, variances, weight * alpha, out);
                hrp_recursive_bisect(right, variances, weight * (1.0 - alpha), out);
            }
        }
    }
}

fn hrp_cluster_variance(node: &HrpClusterNode, variances: &[f64]) -> f64 {
    match node {
        HrpClusterNode::Leaf(i) => variances[*i],
        HrpClusterNode::Branch { left, right } => {
            hrp_cluster_variance(left, variances) + hrp_cluster_variance(right, variances)
        }
    }
}

enum StepResult {
    Continue(Decimal),
    MarginCall,
}

/// Process one timeline period: forward-fill, apply returns, check margin call.
fn step_one_period(
    ts: DateTime<Utc>,
    n_legs: usize,
    leg_lookups: &[ReturnLookup],
    leg_first_ts: &[Option<DateTime<Utc>>],
    last_known_return: &mut [Decimal],
    dollar_alloc: &mut [Decimal],
) -> StepResult {
    forward_fill_returns(ts, n_legs, leg_lookups, leg_first_ts, last_known_return);

    let total_before: Decimal = dollar_alloc.iter().sum();
    if total_before <= Decimal::ZERO {
        return StepResult::MarginCall;
    }

    for i in 0..n_legs {
        dollar_alloc[i] *= Decimal::ONE + last_known_return[i];
    }

    let total_after: Decimal = dollar_alloc.iter().sum();
    if total_after <= Decimal::ZERO {
        return StepResult::MarginCall;
    }

    StepResult::Continue(total_after)
}

/// Build the master timeline from all legs' timestamps.
fn build_timeline(series: &[ReturnSeries]) -> Vec<DateTime<Utc>> {
    let mut all_timestamps = BTreeSet::new();
    for s in series {
        for p in &s.points {
            all_timestamps.insert(p.timestamp);
        }
    }
    all_timestamps.into_iter().collect()
}

/// Compose multiple return series of potentially different frequencies.
///
/// Lower-frequency legs are forward-filled: the last known return value is
/// carried forward until the next observation. This avoids the zero-fill bias
/// that understates volatility and overstates Sharpe.
///
/// `series` and `weights` must have the same length.
/// Validate inputs for `compose_mixed` and return early on bad data.
fn validate_mixed_inputs(series: &[ReturnSeries], weights: &[Decimal]) -> Result<(), MetricsError> {
    if series.is_empty() {
        return Err(MetricsError::InvalidParameter(
            "at least one leg required".into(),
        ));
    }
    if series.len() != weights.len() {
        return Err(MetricsError::InvalidParameter(
            "series and weights must have same length".into(),
        ));
    }
    Ok(())
}

/// Resolve allocation-method weights and collect any warnings.
fn resolve_allocation_weights(
    series: &[ReturnSeries],
    weights: &[Decimal],
    allocation: &AllocationMethod,
) -> (Vec<Decimal>, Vec<String>) {
    let n_legs = series.len();
    let mut warnings = Vec::new();
    let effective = match allocation {
        AllocationMethod::Custom => weights.to_vec(),
        AllocationMethod::EqualWeight => {
            let w = Decimal::ONE / Decimal::from(n_legs as u32);
            vec![w; n_legs]
        }
        AllocationMethod::InverseVol { lookback } => {
            let (inv_weights, inv_warnings) = compute_inverse_vol_weights(series, *lookback);
            warnings.extend(inv_warnings);
            inv_weights
        }
        AllocationMethod::Hrp => {
            let (hrp_weights, hrp_warnings) = compute_hrp_weights(series);
            warnings.extend(hrp_warnings);
            hrp_weights
        }
    };
    (effective, warnings)
}

/// Compute final effective weights from dollar allocations.
fn compute_final_weights(
    series: &[ReturnSeries],
    dollar_alloc: &[Decimal],
) -> Vec<(String, Decimal)> {
    let total_final: Decimal = dollar_alloc.iter().sum();
    if total_final > Decimal::ZERO {
        series
            .iter()
            .enumerate()
            .map(|(i, s)| (s.label.clone(), dollar_alloc[i] / total_final))
            .collect()
    } else {
        series
            .iter()
            .map(|s| (s.label.clone(), Decimal::ZERO))
            .collect()
    }
}

pub fn compose_mixed(
    series: &[ReturnSeries],
    weights: &[Decimal],
    options: &ComposeOptions,
) -> Result<MixedCompositionResult, MetricsError> {
    validate_mixed_inputs(series, weights)?;

    let n_legs = series.len();
    let timeline = build_timeline(series);

    if timeline.is_empty() {
        return Err(MetricsError::InsufficientData {
            required: 1,
            actual: 0,
        });
    }

    let max_freq = series
        .iter()
        .map(|s| s.frequency.periods_per_year())
        .max()
        .unwrap_or(365);

    let leg_lookups: Vec<ReturnLookup> = series
        .iter()
        .map(|s| s.points.iter().map(|p| (p.timestamp, p.value)).collect())
        .collect();
    let leg_first_ts: Vec<Option<DateTime<Utc>>> = series
        .iter()
        .map(|s| s.points.first().map(|p| p.timestamp))
        .collect();

    let (effective_weights, mut warnings) =
        resolve_allocation_weights(series, weights, &options.allocation);

    let initial_effective_weights: Vec<(String, Decimal)> = series
        .iter()
        .enumerate()
        .map(|(i, s)| (s.label.clone(), effective_weights[i]))
        .collect();

    let mut last_known_return: Vec<Decimal> = vec![Decimal::ZERO; n_legs];
    let mut dollar_alloc: Vec<Decimal> = effective_weights
        .iter()
        .map(|w| *w * options.capital)
        .collect();

    let synthetic_t0 = timeline[0] - chrono::Duration::seconds(1);
    let mut equity_curve = vec![PortfolioEquityPoint {
        timestamp: synthetic_t0,
        value: options.capital,
    }];
    let mut leg_equity_curves: Vec<Vec<PortfolioEquityPoint>> = (0..n_legs)
        .map(|i| {
            vec![PortfolioEquityPoint {
                timestamp: synthetic_t0,
                value: dollar_alloc[i],
            }]
        })
        .collect();

    let mut rebalance_events: Vec<RebalanceEvent> = Vec::new();
    let mut margin_call = false;
    let mut rebalance_state = RebalanceState::default();

    for (step_idx, &ts) in timeline.iter().enumerate() {
        let total_after = match step_one_period(
            ts,
            n_legs,
            &leg_lookups,
            &leg_first_ts,
            &mut last_known_return,
            &mut dollar_alloc,
        ) {
            StepResult::MarginCall => {
                margin_call = true;
                equity_curve.push(PortfolioEquityPoint {
                    timestamp: ts,
                    value: Decimal::ZERO,
                });
                break;
            }
            StepResult::Continue(total) => total,
        };

        if should_rebalance(&options.rebalance, ts, step_idx == 0, &mut rebalance_state) {
            let target = resolve_target_weights(ts, &options.weight_schedule, &effective_weights);
            let (turnover, weights_before) =
                execute_rebalance(&mut dollar_alloc, total_after, &target);
            rebalance_events.push(RebalanceEvent {
                timestamp: ts,
                turnover,
                weights_before,
                weights_after: target,
            });
        }

        equity_curve.push(PortfolioEquityPoint {
            timestamp: ts,
            value: total_after,
        });
        for i in 0..n_legs {
            leg_equity_curves[i].push(PortfolioEquityPoint {
                timestamp: ts,
                value: dollar_alloc[i],
            });
        }
    }

    let final_weights = compute_final_weights(series, &dollar_alloc);
    let leg_labels = series.iter().map(|s| s.label.clone()).collect();

    let weight_sum: Decimal = effective_weights.iter().map(|w| w.abs()).sum();
    if weight_sum > Decimal::ONE {
        warnings.push(format!(
            "leverage detected: absolute weight sum is {} (>1.0)",
            weight_sum
        ));
    }

    Ok(MixedCompositionResult {
        equity_curve,
        leg_equity_curves,
        periods_per_year: max_freq,
        leg_labels,
        effective_weights: initial_effective_weights,
        final_weights,
        rebalance_events,
        margin_call,
        warnings,
    })
}

/// Splice two return series at a given date.
///
/// Returns a new series with returns from `old` before `splice_date`
/// and returns from `new_series` from `splice_date` onward.
pub fn splice_returns(
    old: &ReturnSeries,
    new_series: &ReturnSeries,
    splice_date: DateTime<Utc>,
) -> ReturnSeries {
    let points: Vec<ReturnPoint> = old
        .points
        .iter()
        .filter(|p| p.timestamp < splice_date)
        .copied()
        .chain(
            new_series
                .points
                .iter()
                .filter(|p| p.timestamp >= splice_date)
                .copied(),
        )
        .collect();

    // Infer frequency from combined series
    let timestamps: Vec<DateTime<Utc>> = points.iter().map(|p| p.timestamp).collect();
    let frequency = Frequency::infer(&timestamps).unwrap_or(Frequency::Daily);

    ReturnSeries {
        label: format!("{}+{}", old.label, new_series.label),
        points,
        frequency,
    }
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod tests;
