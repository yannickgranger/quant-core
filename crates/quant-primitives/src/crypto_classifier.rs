//! Crypto classification heuristics — single source of truth.
//!
//! Used by both `Symbol::is_crypto()` and `Ticker::FromStr` to determine
//! whether a trading pair is a cryptocurrency pair.

/// Check if quote currency is a crypto quote (stablecoins, BTC, ETH, etc.).
pub fn is_crypto_quote(quote: &str) -> bool {
    matches!(
        quote.to_uppercase().as_str(),
        "USDT" | "USDC" | "BTC" | "ETH" | "BNB" | "BUSD" | "DAI" | "TUSD"
    )
}

/// Check if base symbol is a known cryptocurrency.
pub fn is_crypto_base(base: &str) -> bool {
    matches!(
        base.to_uppercase().as_str(),
        "BTC"
            | "ETH"
            | "SOL"
            | "ADA"
            | "DOT"
            | "AVAX"
            | "MATIC"
            | "LINK"
            | "UNI"
            | "ATOM"
            | "XRP"
            | "LTC"
            | "BCH"
            | "DOGE"
            | "SHIB"
            | "TRX"
            | "ETC"
            | "XLM"
            | "XMR"
            | "ALGO"
            | "VET"
            | "ICP"
            | "FIL"
            | "AAVE"
            | "MKR"
            | "SUSHI"
            | "COMP"
            | "YFI"
            | "SNX"
            | "CRV"
            | "BAL"
            | "ZRX"
            | "1INCH"
    )
}
