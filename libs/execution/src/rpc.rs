use anyhow::{Context, Result};
use ethers::types::{Address, U256};

/// Lightweight JSON-RPC client for EVM interactions.
pub struct RpcClient {
    endpoint: String,
    client: reqwest::Client,
}

impl RpcClient {
    pub fn new(endpoint: String) -> Self {
        Self {
            endpoint,
            client: reqwest::Client::new(),
        }
    }

    pub async fn get_balance(&self, address: &Address) -> Result<U256> {
        let result = self
            .call_rpc("eth_getBalance", serde_json::json!([format!("{:?}", address), "latest"]))
            .await?;
        let hex = result.as_str().unwrap_or("0x0");
        Ok(U256::from_str_radix(hex.trim_start_matches("0x"), 16)?)
    }

    pub async fn get_nonce(&self, address: &Address) -> Result<u64> {
        let result = self
            .call_rpc(
                "eth_getTransactionCount",
                serde_json::json!([format!("{:?}", address), "pending"]),
            )
            .await?;
        let hex = result.as_str().unwrap_or("0x0");
        Ok(u64::from_str_radix(hex.trim_start_matches("0x"), 16)?)
    }

    pub async fn get_gas_price(&self) -> Result<U256> {
        let result = self.call_rpc("eth_gasPrice", serde_json::json!([])).await?;
        let hex = result.as_str().unwrap_or("0x0");
        Ok(U256::from_str_radix(hex.trim_start_matches("0x"), 16)?)
    }

    pub async fn get_block_number(&self) -> Result<u64> {
        let result = self.call_rpc("eth_blockNumber", serde_json::json!([])).await?;
        let hex = result.as_str().unwrap_or("0x0");
        Ok(u64::from_str_radix(hex.trim_start_matches("0x"), 16)?)
    }

    pub async fn send_raw_transaction(&self, raw_tx: &str) -> Result<String> {
        let result = self
            .call_rpc("eth_sendRawTransaction", serde_json::json!([raw_tx]))
            .await?;
        Ok(result.as_str().unwrap_or("").to_string())
    }

    pub async fn get_transaction_receipt(
        &self,
        tx_hash: &str,
    ) -> Result<Option<serde_json::Value>> {
        let result = self
            .call_rpc(
                "eth_getTransactionReceipt",
                serde_json::json!([tx_hash]),
            )
            .await?;
        if result.is_null() {
            Ok(None)
        } else {
            Ok(Some(result))
        }
    }

    pub async fn eth_call(
        &self,
        to: &Address,
        data: &[u8],
    ) -> Result<Vec<u8>> {
        let result = self
            .call_rpc(
                "eth_call",
                serde_json::json!([{
                    "to": format!("{:?}", to),
                    "data": format!("0x{}", hex::encode(data)),
                }, "latest"]),
            )
            .await?;
        let hex_str = result.as_str().unwrap_or("0x");
        Ok(hex::decode(hex_str.trim_start_matches("0x")).unwrap_or_default())
    }

    /// Wait for a transaction receipt with polling.
    pub async fn wait_for_receipt(
        &self,
        tx_hash: &str,
        timeout_secs: u64,
        poll_interval_ms: u64,
    ) -> Result<serde_json::Value> {
        let start = std::time::Instant::now();
        loop {
            if start.elapsed().as_secs() > timeout_secs {
                anyhow::bail!("Timeout waiting for receipt: {}", tx_hash);
            }

            if let Some(receipt) = self.get_transaction_receipt(tx_hash).await? {
                return Ok(receipt);
            }

            tokio::time::sleep(std::time::Duration::from_millis(poll_interval_ms)).await;
        }
    }

    async fn call_rpc(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });

        let resp: serde_json::Value = self
            .client
            .post(&self.endpoint)
            .json(&body)
            .send()
            .await
            .context("RPC request failed")?
            .json()
            .await
            .context("Failed to parse RPC response")?;

        if let Some(error) = resp.get("error") {
            anyhow::bail!("RPC error: {}", error);
        }

        Ok(resp.get("result").cloned().unwrap_or(serde_json::Value::Null))
    }
}
