#[tokio::main]
async fn main() -> std::io::Result<()> {
    app::create().serve("127.0.0.1:8741").await
}
