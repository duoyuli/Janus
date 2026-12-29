//! The `janus` program. Everything it does is the composition root's (`janus::start`), where its
//! tests are too: the binary compiles none of its own. What a package is built with is read here and
//! nowhere else, so another release compiles this file again and nothing before it.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    janus::start::main(janus::start::Build {
        version: option_env!("JANUS_VERSION"),
        github_secret: option_env!("JANUS_GITHUB_CLIENT_SECRET").unwrap_or_default(),
    })
    .await
}
