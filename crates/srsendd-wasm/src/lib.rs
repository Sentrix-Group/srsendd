//! The srsendd engine for browsers.
//!
//! A browser has no UDP socket, no threads and no filesystem, so everything
//! here goes through a relay over WebSocket. This first step only proves the
//! build: it binds a relay-only endpoint and reports its id.

use iroh::endpoint::presets;
use iroh::{Endpoint, RelayMode, RelayUrl};
use wasm_bindgen::prelude::*;

/// Binds an endpoint that talks to `relay` only, and returns its id.
///
/// # Errors
///
/// When the relay address is not a URL or the endpoint cannot start.
#[wasm_bindgen]
pub async fn probe(relay: String) -> Result<String, JsError> {
    let url: RelayUrl = relay.parse().map_err(|e| JsError::new(&format!("{e}")))?;
    let endpoint = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Custom(std::iter::once(url).collect()))
        .bind()
        .await
        .map_err(|e| JsError::new(&format!("{e}")))?;
    let id = endpoint.id().to_string();
    endpoint.close().await;
    Ok(id)
}
