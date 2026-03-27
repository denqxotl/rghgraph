mod app;
mod github;
mod runtime;
mod terminal;
mod ui;

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    runtime::run().await
}
