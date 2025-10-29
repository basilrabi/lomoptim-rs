use std::error::Error;
use tokio_postgres::{Client, NoTls};

// A discrete volume of a mining block with an assumed homogeneous characteristic
pub struct Block {
    // Primary key used in the database
    id: i64,

    // Dry weights of each rock type in the block
    dmt_lim: f64,
    dmt_rck: f64,
    dmt_sap: f64,

    // Elemental constituents of each rock type.
    fe_lim: f64,
    fe_rck: f64,
    fe_sap: f64,
    mg_lim: f64,
    mg_rck: f64,
    mg_sap: f64,
    ni_lim: f64,
    ni_rck: f64,
    ni_sap: f64,

    // Over-all economic value of the block in Philippine Peso
    value: f64,

    // Wet weights of each rock type in the block
    wmt_lim: f64,
    wmt_rck: f64,
    wmt_sap: f64,
}

// A 3D representation of a mineral reserve
pub struct BlockModel {
    blocks: Vec<Block>,

    // Source of block model data
    db_client: Option<Client>,
    db_host: Option<String>,
    db_name: Option<String>,
    db_password: Option<String>,
    db_schema: Option<String>,
    db_table: Option<String>,
    db_user: Option<String>,

    // Is the block model data successfully imported?
    initialized: bool,

    // Required annual production per rock type in wet metric ton
    minimum_production: Vec<f64>,

    // Annual extraction limit in wet metric tons
    mining_limit: f64,

    // Annual production limit
    production_limit: f64,
}

impl BlockModel {
    pub async fn connect(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(con_str) = self.connection_params() {
            let (client, connection) = tokio_postgres::connect(con_str.as_str(), NoTls).await?;
            tokio::spawn(async move {
                if let Err(e) = connection.await {
                    eprintln!("Connection error: {}", e);
                }
            });
            self.db_client = Some(client);
            Ok(())
        } else {
            Err("Empty connection string.".into())
        }
    }

    pub async fn initialize_blockmodel(&mut self) -> Result<(), Box<dyn Error>> {
        if let Some(table) = &self.db_table {
            Ok(())
        } else {
            Err("Table name is empty.".into())
        }
    }

    pub fn connection_params(&self) -> Option<String> {
        if let Some(db_host) = &self.db_host {
            if let Some(db_name) = &self.db_name {
                if let Some(db_user) = &self.db_user {
                    if let Some(db_password) = &self.db_password {
                        Some(format!(
                            "postgres://{}:{}@{}/{}",
                            db_user, db_password, db_host, db_name
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    }

    pub fn new() -> BlockModel {
        BlockModel {
            blocks: Vec::new(),
            db_client: None,
            db_host: None,
            db_name: None,
            db_password: None,
            db_schema: None,
            db_table: None,
            db_user: None,
            initialized: false,
            minimum_production: Vec::new(),
            mining_limit: 0.0,
            production_limit: 0.0,
        }
    }

    pub fn set_db_host(&mut self, text: String) {
        if text != "".to_string() {
            self.db_host = Some(text);
        } else {
            self.db_host = None;
        }
    }

    pub fn set_db_name(&mut self, text: String) {
        if text != "".to_string() {
            self.db_name = Some(text);
        } else {
            self.db_name = None;
        }
    }

    pub fn set_db_password(&mut self, text: String) {
        if text != "".to_string() {
            self.db_password = Some(text);
        } else {
            self.db_password = None;
        }
    }

    pub fn set_db_schema(&mut self, text: String) {
        if text != "".to_string() {
            self.db_schema = Some(text);
        } else {
            self.db_schema = None;
        }
    }

    pub fn set_db_table(&mut self, text: String) {
        if text != "".to_string() {
            self.db_table = Some(text);
        } else {
            self.db_table = None;
        }
    }

    pub fn set_db_user(&mut self, text: String) {
        if text != "".to_string() {
            self.db_user = Some(text);
        } else {
            self.db_user = None;
        }
    }
}
