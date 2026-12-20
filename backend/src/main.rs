//! The `janus` program. Everything it does is the composition root's (`janus::start`), where its
//! tests are too: the binary compiles none of its own.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    janus::start::main().await
}
