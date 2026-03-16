# quant-core

Pure-math trading library for Rust. Zero I/O, zero async, WASM-compatible.

## Crates

| Crate | Description | Internal deps |
|-------|-------------|---------------|
| `quant-primitives` | Candle, Interval, Symbol, Currency, Ticker, PositionConfig | none (leaf) |
| `quant-indicators` | 18 technical indicators: MA, RSI, Bollinger, MACD, ATR, HRP... | quant-primitives |
| `quant-metrics` | Portfolio statistics: Sharpe, Sortino, drawdown, VaR, composition | none (standalone) |

## Dependency diagram

```
quant-primitives    quant-metrics
       ^
       |
quant-indicators
```

## Usage

```toml
[dependencies]
quant-primitives = { git = "https://agency.lab:3000/yg/quant-core.git", tag = "v0.1.0" }
quant-indicators = { git = "https://agency.lab:3000/yg/quant-core.git", tag = "v0.1.0" }
quant-metrics    = { git = "https://agency.lab:3000/yg/quant-core.git", tag = "v0.1.0" }
```

```rust
use quant_primitives::{Candle, Interval, Symbol};
use quant_indicators::{Indicator, Sma, Rsi};
use quant_metrics::{sharpe_ratio, max_drawdown};
```

## Versioning

- Semver, independent of qbot-core version
- Consumers pin to a specific git rev or tag
- Bump process: push tag `vX.Y.Z` on main after review

## License

MIT
