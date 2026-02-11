use anyhow::Result;
use ethers::types::Address;
use tracing::debug;

use robinpump_types::RiskFlag;

/// Analyzes a token contract's bytecode for rug-pull indicators.
pub struct TokenAnalyzer {
    rpc_endpoint: String,
    client: reqwest::Client,
}

/// Result of analyzing a token contract.
#[derive(Debug, Clone)]
pub struct TokenAnalysis {
    pub has_mint_function: bool,
    pub has_blacklist: bool,
    pub has_transfer_restrictions: bool,
    pub is_proxy: bool,
    pub is_verified: bool,
    pub flags: Vec<RiskFlag>,
    pub score: u8,
}

impl TokenAnalyzer {
    pub fn new(rpc_endpoint: String) -> Self {
        Self {
            rpc_endpoint,
            client: reqwest::Client::new(),
        }
    }

    pub async fn analyze(&self, token: &Address) -> Result<TokenAnalysis> {
        let bytecode = self.get_bytecode(token).await?;

        let mut flags = Vec::new();
        let mut score: u8 = 100;

        // Check for hidden mint function.
        // Common mint selectors: mint(address,uint256) = 0x40c10f19
        //                       _mint = internal, but public wrappers vary
        let has_mint = bytecode_contains_selector(&bytecode, &[0x40, 0xc1, 0x0f, 0x19])
            || bytecode_contains_selector(&bytecode, &[0xa0, 0x71, 0x2d, 0x68]); // mint(uint256)
        if has_mint {
            flags.push(RiskFlag::HiddenMint);
            score = score.saturating_sub(40);
        }

        // Check for blacklist/blocklist functions.
        // blacklist(address) common selectors
        let has_blacklist = bytecode_contains_selector(&bytecode, &[0x44, 0x33, 0x7e, 0xa1]) // blacklist(address)
            || bytecode_contains_pattern(&bytecode, b"blacklist")
            || bytecode_contains_pattern(&bytecode, b"blocklist");
        if has_blacklist {
            flags.push(RiskFlag::Blacklist);
            score = score.saturating_sub(25);
        }

        // Check for proxy patterns (delegatecall).
        // delegatecall opcode = 0xf4
        let is_proxy = bytecode.contains(&0xf4)
            && bytecode.len() < 500; // Proxies are typically small
        if is_proxy {
            flags.push(RiskFlag::Proxy);
            score = score.saturating_sub(20);
        }

        // Check for transfer restriction patterns.
        // Look for revert-on-transfer patterns by checking if there are
        // more than expected conditional jumps around transfer.
        let has_restrictions = check_transfer_restrictions(&bytecode);
        if has_restrictions {
            flags.push(RiskFlag::TransferRestrictions);
            score = score.saturating_sub(30);
        }

        // Check verification status via block explorer API (optional, may rate-limit).
        let is_verified = self.check_verified(token).await.unwrap_or(false);
        if !is_verified {
            flags.push(RiskFlag::Unverified);
            score = score.saturating_sub(10);
        }

        let analysis = TokenAnalysis {
            has_mint_function: has_mint,
            has_blacklist,
            has_transfer_restrictions: has_restrictions,
            is_proxy,
            is_verified,
            flags,
            score,
        };

        debug!(token = %token, score = analysis.score, "Token analysis complete");
        Ok(analysis)
    }

    async fn get_bytecode(&self, address: &Address) -> Result<Vec<u8>> {
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "eth_getCode",
            "params": [format!("{:?}", address), "latest"]
        });

        let resp: serde_json::Value = self
            .client
            .post(&self.rpc_endpoint)
            .json(&body)
            .send()
            .await?
            .json()
            .await?;

        let code = resp
            .get("result")
            .and_then(|r| r.as_str())
            .unwrap_or("0x");

        Ok(hex::decode(code.trim_start_matches("0x")).unwrap_or_default())
    }

    async fn check_verified(&self, _address: &Address) -> Result<bool> {
        // Placeholder — integrate Basescan/Etherscan API:
        // GET https://api.basescan.org/api?module=contract&action=getabi&address={addr}&apikey={key}
        // If result != "Contract source code not verified", it's verified.
        Ok(true) // Default to true to avoid false negatives.
    }
}

fn bytecode_contains_selector(bytecode: &[u8], selector: &[u8; 4]) -> bool {
    bytecode.windows(4).any(|w| w == selector)
}

fn bytecode_contains_pattern(bytecode: &[u8], pattern: &[u8]) -> bool {
    bytecode
        .windows(pattern.len())
        .any(|w| w == pattern)
}

/// Heuristic: if the bytecode has significantly more conditional jumps (JUMPI = 0x57)
/// than a standard ERC-20, it may have transfer restrictions.
fn check_transfer_restrictions(bytecode: &[u8]) -> bool {
    let jumpi_count = bytecode.iter().filter(|&&b| b == 0x57).count();
    // Standard ERC-20 has ~10-20 JUMPI. Honeypots often have 40+.
    jumpi_count > 50
}
