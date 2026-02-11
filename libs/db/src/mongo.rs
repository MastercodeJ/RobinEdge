use anyhow::Result;
use mongodb::{options::ClientOptions, Client, Database};
use tracing::info;

#[derive(Clone)]
pub struct MongoDb {
    client: Client,
    db: Database,
}

impl MongoDb {
    pub async fn connect(connection_string: &str, database: &str) -> Result<Self> {
        let opts = ClientOptions::parse(connection_string).await?;
        let client = Client::with_options(opts)?;

        // Verify connectivity.
        client
            .database("admin")
            .run_command(mongodb::bson::doc! { "ping": 1 }, None)
            .await?;

        let db = client.database(database);
        info!(database, "Connected to MongoDB");
        Ok(Self { client, db })
    }

    pub fn database(&self) -> &Database {
        &self.db
    }

    pub fn client(&self) -> &Client {
        &self.client
    }
}
