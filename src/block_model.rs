use std::{
    cell::RefCell,
    error::Error,
    rc::{Rc, Weak},
};
use tokio_postgres::{Client, NoTls};

// A discrete volume of a mining block with an assumed homogeneous characteristic
pub struct Block {
    // Primary key used in the database
    id: i32,

    // Blocks which are required to be excavated first to have a valid mining sequence.
    dependencies: Vec<Weak<RefCell<Block>>>,

    // Dry weights of each rock type in the block
    dmt_lim: f64,
    dmt_rck: f64,
    dmt_sap: f64,

    // Elemental constituents of each rock type.
    lim_ni: f64,
    sap_ni: f64,
    // Over-all economic value of the block in Philippine Peso
    //value: f64,
}

// A 3D representation of a mineral reserve
pub struct BlockModel {
    blocks: Vec<Rc<RefCell<Block>>>,

    // Source of block model data
    db_client: Option<Client>,
    db_host: Option<String>,
    db_name: Option<String>,
    db_password: Option<String>,
    db_schema: Option<String>,
    db_table: Option<String>,
    db_user: Option<String>,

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
        let _ = self.blocks.clear();
        if let Some(table) = &self.db_table {
            if let Some(client) = &self.db_client {
                let mut sql = format!(
                    "
                    select
                        max(id)::integer max_id,
                        count(*)::integer row_count
                    from \"{}\".\"{}\"
                    ",
                    &self.get_schema(),
                    table
                );
                let mut rows = client.query(sql.as_str(), &[]).await?;
                let max_id: i32 = rows[0].get("max_id");
                let row_count: i32 = rows[0].get("row_count");
                if max_id == row_count {
                    sql = format!(
                        "
                        select
                            id::integer,
                            coalesce(dmt_lim, 0)::float8 dmt_lim,
                            coalesce(dmt_rck, 0)::float8 dmt_rck,
                            coalesce(dmt_sap, 0)::float8 dmt_sap,
                            coalesce(lim_ni, 0)::float8 lim_ni,
                            coalesce(sap_ni, 0)::float8 sap_ni
                        from \"{}\".\"{}\"
                        order by id
                        ",
                        &self.get_schema(),
                        table
                    );
                    rows = client.query(sql.as_str(), &[]).await?;
                    for row in rows {
                        let block = Block {
                            id: row.get("id"),
                            dependencies: Vec::new(),
                            dmt_lim: row.get("dmt_lim"),
                            dmt_rck: row.get("dmt_rck"),
                            dmt_sap: row.get("dmt_sap"),
                            lim_ni: row.get("lim_ni"),
                            sap_ni: row.get("sap_ni"),
                        };
                        self.blocks.push(Rc::new(RefCell::new(block)));
                    }
                    sql = format!(
                        "
                        select tab_a.id::integer - 1 block_id, above.id::integer - 1 requirement_id
                        from \"{}\".\"{}\" tab_a
                        left join lateral (
                            select id
                            from \"{}\".\"{}\" tab_b
                            where tab_a.geom && tab_b.geom
                                and tab_a.bench < tab_b.bench
                            order by bench asc
                            limit 1
                        ) above on true
                        where above.id is not null
                        ",
                        &self.get_schema(),
                        table,
                        &self.get_schema(),
                        table
                    );
                    rows = client.query(sql.as_str(), &[]).await?;
                    for row in rows {
                        let block_id: i32 = row.get("block_id");
                        let req_id: i32 = row.get("requirement_id");
                        let block: Rc<RefCell<Block>> = Rc::clone(&self.blocks[block_id as usize]);
                        let requirement: Rc<RefCell<Block>> =
                            Rc::clone(&self.blocks[req_id as usize]);
                        block
                            .borrow_mut()
                            .dependencies
                            .push(Rc::downgrade(&requirement));
                    }
                    sql = format!(
                        "
                        select tab_a.id::integer - 1 block_id, above.id::integer - 1 requirement_id
                        from \"{}\".\"{}\" tab_a
                        left join lateral (
                            select id
                            from \"{}\".\"{}\" tab_b
                            where tab_a.geom && tab_b.geom_adjacent
                                and st_overlaps(tab_a.geom, tab_b.geom_adjacent)
                                and tab_a.bench + 9 = tab_b.bench
                        ) above on true
                        where above.id is not null
                        ",
                        &self.get_schema(),
                        table,
                        &self.get_schema(),
                        table
                    );
                    rows = client.query(sql.as_str(), &[]).await?;
                    for row in rows {
                        let block_id: i32 = row.get("block_id");
                        let req_id: i32 = row.get("requirement_id");
                        let block: Rc<RefCell<Block>> = Rc::clone(&self.blocks[block_id as usize]);
                        let requirement: Rc<RefCell<Block>> =
                            Rc::clone(&self.blocks[req_id as usize]);
                        block
                            .borrow_mut()
                            .dependencies
                            .push(Rc::downgrade(&requirement));
                    }
                    Ok(())
                } else {
                    Err("Column id must have no skips.".into())
                }
            } else {
                Err("No database connection established.".into())
            }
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

    pub fn get_schema(&self) -> String {
        if let Some(schema) = &self.db_schema {
            schema.to_string()
        } else {
            "public".to_string()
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
