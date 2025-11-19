use crate::dinic::Dinic;
use chrono::Local;
use dirs::config_dir;
use gtk::Label;
use serde::{Deserialize, Serialize};
use serde_json::to_string_pretty;
use std::{
    cell::RefCell,
    error::Error,
    fs::{create_dir_all, write},
    path::PathBuf,
    rc::{Rc, Weak},
    sync::{Arc, Mutex},
};
use tokio::task::spawn_blocking;
use tokio_postgres::{
    Client, NoTls,
    binary_copy::BinaryCopyInWriter,
    types::{ToSql, Type},
};

// A discrete volume of a mining block with an assumed homogeneous characteristic
pub struct Block {
    // Primary key used in the database.
    id: i64,
    row_id: usize,

    // Blocks which are required to be excavated first to have a valid mining sequence.
    dependencies: Vec<Weak<RefCell<Block>>>,

    // Dry weights of each rock type in the block.
    dmt_lim: Option<f64>,
    dmt_rck: Option<f64>,
    dmt_sap: Option<f64>,

    // Elemental constituents of each rock type.
    ni_lim: Option<f64>,
    ni_sap: Option<f64>,

    // Flag whether the material will be treated as ore.
    ore_lim: bool,
    ore_sap: bool,

    // Priority rank of excavation.
    // Lower number means higher priority.
    rank: Option<i64>,

    // Saleable portion of limonite material.
    recovery_lim: Option<f64>,

    // Over-all economic value of the block in Philippine Peso.
    value: Option<i64>,
}

// A 3D representation of a mineral reserve
pub struct BlockModel {
    blocks: Vec<Rc<RefCell<Block>>>,

    // Source of block model data
    db_client: Option<Client>,
    config: Config,

    // Used for max flow - min cut algorithm
    graph: Option<Arc<Mutex<Dinic<i64>>>>,

    // Computed annual targets
    dmt_lim: Option<f64>,
    dmt_sap: Option<f64>,
    ni_lim: Option<f64>,
    ni_sap: Option<f64>,

    // Time stamp of initialization
    timestamp: String,

    // Estimated life
    year_lim: Option<f64>,
    year_sap: Option<f64>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Config {
    pub db_host: Option<String>,         // Database host
    pub db_name: Option<String>,         // Database name
    pub db_ore_lim: Option<String>,      // Is pp_lim treated as ore?
    pub db_ore_sap: Option<String>,      // Is pp_sap treated as ore?
    pub db_password: Option<String>,     // pg_password
    pub db_postfix: Option<String>,      // Exported table postfix
    pub db_rank: Option<String>,         // Ordinality of excavation per block
    pub db_recovery_lim: Option<String>, // Saleable portion of extracted limonite
    pub db_remaining: Option<String>,    // Fraction of unexcavated material per block
    pub db_schema: Option<String>,       // Block model schema
    pub db_table: Option<String>,        // Block model table
    pub db_user: Option<String>,         // pg_user
    pub db_value: Option<String>,        // PhP value of block
    pub inventory_lim_dmt: Option<f64>,  // Stockpiled limonite
    pub inventory_lim_ni: Option<f64>,   // Nickel content in percentage
    pub max_mining: Option<f64>,         // Annual extraction limit in wet metric tons
    pub max_production: Option<f64>,     // Annual production limit in wet metric tons
    pub moisture_lim: Option<f64>,       // Moisture percentage of limonite
    pub moisture_sap: Option<f64>,       // Moisture percentage of saprolite
    pub recovery_sap: Option<f64>,       // Saleable portion of extracted saprolite
    pub sales_lim: Option<f64>,          // Annual sales target for limonite in WMT
    pub sales_sap: Option<f64>,          // Annual sales target for saprolite in WMT
}

impl Block {
    pub fn dmt_ore_lim(&self) -> f64 {
        if self.ore_lim {
            self.dmt_lim.unwrap() * self.recovery_lim.unwrap()
        } else {
            0.0
        }
    }

    pub fn dmt_ore_sap(&self, recovery: f64) -> f64 {
        if self.ore_sap {
            self.dmt_sap.unwrap() * recovery
        } else {
            0.0
        }
    }

    pub fn wmt_ore_lim(&self, moisture: f64) -> f64 {
        if self.ore_lim {
            100.0 * self.dmt_ore_lim() / (100.0 - moisture)
        } else {
            0.0
        }
    }

    pub fn wmt_ore_sap(&self, moisture: f64, recovery: f64) -> f64 {
        if self.ore_sap {
            100.0 * self.dmt_ore_sap(recovery) / (100.0 - moisture)
        } else {
            0.0
        }
    }

    pub fn wmt_waste(
        &self,
        moisture_lim: f64,
        moisture_sap: f64,
        recovery_lim: f64,
        recovery_sap: f64,
    ) -> f64 {
        // TODO: Hard-coded rock moisture for now.
        let mut wmt = self.dmt_rck.unwrap() * 100.0 / (100.0 - 17.14);
        if !self.ore_lim {
            wmt += 100.0 * self.dmt_lim.unwrap() / (100.0 - moisture_lim);
        } else {
            wmt += 100.0 * self.dmt_lim.unwrap() * (1.0 - recovery_lim) / (100.0 - moisture_lim);
        }
        if !self.ore_sap {
            wmt += 100.0 * self.dmt_sap.unwrap() / (100.0 - moisture_sap);
        } else {
            wmt += 100.0 * self.dmt_sap.unwrap() * (1.0 - recovery_sap) / (100.0 - moisture_sap);
        }
        wmt
    }
}

impl BlockModel {
    async fn build_block_dependency(&self, toast: &Label) -> Result<(), Box<dyn Error>> {
        let client = &self.db_client.as_ref().unwrap();
        let mut sql = format!(
            "
            select
                tab_a.row_id block_id,
                tab_b.row_id requirement_id
            from \"{}\".\"lomoptim_{}\" tab_a,
                \"{}\".\"lomoptim_{}\" tab_b
            where tab_a.geom && tab_b.geom
                and tab_a.bench + 3 =  tab_b.bench
            ",
            &self.get_schema(),
            whoami::username(),
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Importing block dependency (above)...");
        let mut rows = client.query(sql.as_str(), &[]).await?;
        for row in rows {
            let block_id = row.get::<&str, i64>("block_id") as usize;
            let req_id = row.get::<&str, i64>("requirement_id") as usize;
            let block: Rc<RefCell<Block>> = Rc::clone(&self.blocks[block_id]);
            let requirement: Rc<RefCell<Block>> = Rc::clone(&self.blocks[req_id]);
            block
                .borrow_mut()
                .dependencies
                .push(Rc::downgrade(&requirement));
        }
        sql = format!(
            "
            select
                tab_a.row_id block_id,
                tab_b.row_id requirement_id
            from \"{}\".\"lomoptim_{}\" tab_a,
                \"{}\".\"lomoptim_{}\" tab_b
            where tab_a.geom && tab_b.geom_adjacent
                and st_overlaps(tab_a.geom, tab_b.geom_adjacent)
                and tab_a.bench + 9 =  tab_b.bench
            ",
            &self.get_schema(),
            whoami::username(),
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Importing block dependency (high wall)...");
        rows = client.query(sql.as_str(), &[]).await?;
        for row in rows {
            let block_id = row.get::<&str, i64>("block_id") as usize;
            let req_id = row.get::<&str, i64>("requirement_id") as usize;
            let block: Rc<RefCell<Block>> = Rc::clone(&self.blocks[block_id]);
            let requirement: Rc<RefCell<Block>> = Rc::clone(&self.blocks[req_id]);
            block
                .borrow_mut()
                .dependencies
                .push(Rc::downgrade(&requirement));
        }
        Ok(())
    }

    async fn drop_temporary_table(&self, toast: &Label) -> Result<(), Box<dyn Error>> {
        let client = &self.db_client.as_ref().unwrap();
        let sql = format!(
            "drop table if exists \"{}\".\"lomoptim_{}\"",
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Dropping temporary table...");
        let _ = client.execute(sql.as_str(), &[]).await?;
        Ok(())
    }

    async fn index_table(&self, toast: &Label) -> Result<(), Box<dyn Error>> {
        let client = &self.db_client.as_ref().unwrap();
        let mut sql = format!(
            "create unique index \"lomoptim_{}_rid\" on \"{}\".\"lomoptim_{}\" (row_id)",
            whoami::username(),
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Creating unique index for row_id...");
        let mut _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "create unique index \"lomoptim_{}_idx\" on \"{}\".\"lomoptim_{}\" (id)",
            whoami::username(),
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Creating unique index for id...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "create index \"lomoptim_{}_gix\" on \"{}\".\"lomoptim_{}\" using gist(geom)",
            whoami::username(),
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Creating gist index for geom...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "create index \"lomoptim_{}_gix_area\" on \"{}\".\"lomoptim_{}\" using gist(geom_adjacent)",
            whoami::username(),
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Creating gist index for geom_adjacent...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "create index \"lomoptim_{}_bench\" on \"{}\".\"lomoptim_{}\" (bench)",
            whoami::username(),
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Creating index for bench...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "vacuum analyze \"{}\".\"lomoptim_{}\"",
            &self.get_schema(),
            whoami::username()
        );
        toast.set_label("Performing vacuum analyze...");
        _query = client.execute(sql.as_str(), &[]).await?;
        Ok(())
    }

    fn compute_target(&mut self) {
        let inventory_lim_dmt = self.config.inventory_lim_dmt.unwrap();
        let moisture_lim = self.config.moisture_lim.unwrap();
        let moisture_sap = self.config.moisture_sap.unwrap();
        let recovery_sap = self.config.recovery_sap.unwrap();
        let sales_lim = self.config.sales_lim.unwrap();
        let sales_sap = self.config.sales_sap.unwrap();

        let mut dmt_lim = 0.0;
        let mut dmt_sap = 0.0;
        let mut dmt_ni_lim = 0.0;
        let mut dmt_ni_sap = 0.0;

        for block in &self.blocks {
            dmt_lim += block.borrow().dmt_ore_lim();
            dmt_sap += block.borrow().dmt_ore_sap(recovery_sap);
            dmt_ni_lim += block.borrow().dmt_ore_lim() * block.borrow().ni_lim.unwrap();
            dmt_ni_sap += block.borrow().dmt_ore_sap(recovery_sap) * block.borrow().ni_sap.unwrap();
        }

        self.dmt_lim = Some(
            (dmt_lim / (dmt_lim + inventory_lim_dmt)) * sales_lim * (100.0 - moisture_lim) / 100.0,
        );
        self.dmt_sap = Some(sales_sap * (100.0 - moisture_sap) / 100.0);
        self.ni_lim = Some(dmt_ni_lim / dmt_lim);
        self.ni_sap = Some(dmt_ni_sap / dmt_sap);
        self.year_lim = Some(dmt_lim / self.dmt_lim.unwrap());
        self.year_sap = Some(dmt_sap / self.dmt_sap.unwrap());
    }

    fn initialize_graph(&mut self) -> Result<(), Box<dyn Error>> {
        let mut graph: Dinic<i64> = Dinic::new(self.blocks.len() + 2);
        let source = self.blocks.len();
        let sink = self.blocks.len() + 1;
        for block in &self.blocks {
            if block.borrow().value.unwrap() > 0 {
                graph.add_edge(source, block.borrow().row_id, block.borrow().value.unwrap());
            } else if block.borrow().value.unwrap() < 0 {
                graph.add_edge(block.borrow().row_id, sink, -block.borrow().value.unwrap());
            }
            for dep in &block.borrow().dependencies {
                if let Some(dep_strong) = dep.upgrade() {
                    graph.add_edge(block.borrow().row_id, dep_strong.borrow().row_id, i64::MAX);
                } else {
                    return Err("Empty dependency pointer".into());
                }
            }
        }
        self.graph = Some(Arc::new(Mutex::new(graph)));
        Ok(())
    }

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

    pub async fn export_lom(&self, toast: &Label) -> Result<(), Box<dyn Error>> {
        let client = &self.db_client.as_ref().unwrap();
        let graph = &self.graph.as_ref().unwrap();
        toast.set_label("Clearing export table...");
        let mut sql = format!(
            "drop table if exists \"{}\".\"lomoptim_{}_{}\"",
            &self.get_schema(),
            whoami::username(),
            self.config.db_postfix.as_ref().unwrap()
        );
        let mut _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "
            create table \"{}\".\"lomoptim_{}_{}\" (
                id bigint primary key,
                value double precision
            )
            ",
            &self.get_schema(),
            whoami::username(),
            self.config.db_postfix.as_ref().unwrap()
        );
        toast.set_label("Creating export table...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "comment on table \"{}\".\"lomoptim_{}_{}\" is '{}: {}'",
            &self.get_schema(),
            whoami::username(),
            self.config.db_postfix.as_ref().unwrap(),
            &self.timestamp,
            self.config.db_value.as_ref().unwrap()
        );
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "copy \"{}\".\"lomoptim_{}_{}\" (id, value) from stdin binary",
            &self.get_schema(),
            whoami::username(),
            self.config.db_postfix.as_ref().unwrap()
        );
        toast.set_label("Exporting Life of Mine...");
        let graph_clone = Arc::clone(graph);
        let block_len = self.blocks.len();
        let reachable = spawn_blocking(move || {
            let mut_graph = graph_clone.lock().unwrap();
            mut_graph.min_cut(block_len)
        })
        .await?;
        let export: Vec<(i64, f64)> = reachable
            .iter()
            .zip(self.blocks.iter())
            .filter_map(|(&flag, block)| {
                if flag {
                    Some((
                        block.borrow().id,
                        (block.borrow().value.unwrap() as f64) / 100.0,
                    ))
                } else {
                    None
                }
            })
            .collect();
        let sink = client.copy_in(&sql).await?;
        let writer = BinaryCopyInWriter::new(sink, &[Type::INT8, Type::FLOAT8]);
        let mut writer = Box::pin(writer);
        for item in export {
            let id: &(dyn ToSql + Sync) = &item.0;
            let value: &(dyn ToSql + Sync) = &item.1;
            writer.as_mut().write(&[id, value]).await?;
        }
        writer.as_mut().finish().await?;
        sql = format!(
            "vacuum analyze \"{}\".\"lomoptim_{}_{}\"",
            &self.get_schema(),
            whoami::username(),
            self.config.db_postfix.as_ref().unwrap()
        );
        _query = client.execute(sql.as_str(), &[]).await?;
        Ok(())
    }

    pub async fn get_maxflow(&self) -> Result<i64, Box<dyn Error>> {
        let graph = &self.graph.as_ref().unwrap();
        let graph_clone = Arc::clone(graph);
        let block_len = self.blocks.len();
        let flow = spawn_blocking(move || {
            let mut mut_graph = graph_clone.lock().unwrap();
            mut_graph.flow(block_len, block_len + 1)
        })
        .await?;
        Ok(flow)
    }

    pub async fn initialize_blockmodel(&mut self, toast: &Label) -> Result<(), Box<dyn Error>> {
        let _ = self.blocks.clear();
        let client = &self.db_client.as_ref().unwrap();
        let local = Local::now();
        self.timestamp = local.format("%Y-%m-%d %H:%M:%S").to_string();
        if let Some(table) = &self.config.db_table {
            if let Some(value_field) = &self.config.db_value {
                if let Some(remaining) = &self.config.db_remaining {
                    let _ = &self.drop_temporary_table(toast).await?;
                    let mut sql = format!(
                        "
                        create table \"{}\".\"lomoptim_{}\" as
                        select
                            row_number() over(order by id) - 1 row_id,
                            id::bigint,
                            (({}) * 100.0)::bigint block_value,
                            geom,
                            geom_adjacent,
                            bench
                        from \"{}\".\"{}\"
                        where {} > 0
                        ",
                        &self.get_schema(),
                        whoami::username(),
                        value_field,
                        &self.get_schema(),
                        table,
                        remaining
                    );
                    toast.set_label("Creating temporary table...");
                    let _query = client.execute(sql.as_str(), &[]).await?;
                    _ = &self.index_table(toast).await?;
                    sql = format!(
                        "
                        select
                            id,
                            row_id,
                            block_value
                        from \"{}\".\"lomoptim_{}\"
                        order by id
                        ",
                        &self.get_schema(),
                        whoami::username()
                    );
                    toast.set_label("Importing block data...");
                    let rows = client.query(sql.as_str(), &[]).await?;
                    for row in rows {
                        let block = Block {
                            id: row.get("id"),
                            row_id: row.get::<&str, i64>("row_id") as usize,
                            dependencies: Vec::new(),
                            dmt_lim: None,
                            dmt_rck: None,
                            dmt_sap: None,
                            ni_lim: None,
                            ni_sap: None,
                            ore_lim: false,
                            ore_sap: false,
                            rank: None,
                            recovery_lim: None,
                            value: Some(row.get("block_value")),
                        };
                        self.blocks.push(Rc::new(RefCell::new(block)));
                    }
                    _ = &self.build_block_dependency(toast).await?;
                    self.initialize_graph()
                } else {
                    Err("Remaining field is empty.".into())
                }
            } else {
                Err("Value field is empty.".into())
            }
        } else {
            Err("Table name is empty.".into())
        }
    }

    pub async fn initialize_blockmodel_sa(&mut self, toast: &Label) -> Result<(), Box<dyn Error>> {
        let _ = self.blocks.clear();
        let client = &self.db_client.as_ref().unwrap();
        let local = Local::now();
        let remaining = &self.config.db_remaining.as_ref().unwrap();
        let table = &self.config.db_table.as_ref().unwrap();
        self.timestamp = local.format("%Y-%m-%d %H:%M:%S").to_string();
        if let Some(ore_lim) = &self.config.db_ore_lim {
            if let Some(ore_sap) = &self.config.db_ore_sap {
                if let Some(rank) = &self.config.db_rank {
                    if let Some(recovery_lim) = &self.config.db_recovery_lim {
                        let mut sql = format!(
                            "drop table if exists \"{}\".\"lomoptim_{}\"",
                            &self.get_schema(),
                            whoami::username()
                        );
                        toast.set_label("Clearing temporary table...");
                        let mut _query = client.execute(sql.as_str(), &[]).await?;
                        sql = format!(
                            "
                            create table \"{}\".\"lomoptim_{}\" as
                            select
                                row_number() over(order by bm.id) - 1 row_id,
                                bm.id::bigint,
                                (({}) * dmt_lim)::double precision dmt_lim,
                                (({}) * dmt_sap)::double precision dmt_rck,
                                (({}) * dmt_sap)::double precision dmt_sap,
                                lim_ni::double precision,
                                sap_ni::double precision,
                                geom,
                                geom_adjacent,
                                bench,
                                ({})::boolean ore_lim,
                                ({})::boolean ore_sap,
                                ({})::bigint mining_rank,
                                ({})::double precision recovery_lim
                            from \"{}\".\"{}\" bm,
                                \"{}\".\"lomoptim_{}_{}\" lom
                            where bm.id = lom.id
                            ",
                            &self.get_schema(),
                            whoami::username(),
                            remaining,
                            remaining,
                            remaining,
                            ore_lim,
                            ore_sap,
                            rank,
                            recovery_lim,
                            &self.get_schema(),
                            table,
                            &self.get_schema(),
                            whoami::username(),
                            self.config.db_postfix.as_ref().unwrap()
                        );
                        toast.set_label("Creating temporary table...");
                        _query = client.execute(sql.as_str(), &[]).await?;
                        let _ = &self.index_table(toast).await?;
                        sql = format!(
                            "
                            select
                                id,
                                row_id,
                                dmt_lim,
                                dmt_rck,
                                dmt_sap,
                                lim_ni,
                                sap_ni,
                                ore_lim,
                                ore_sap,
                                coalesce(mining_rank, (max(mining_rank) over() + 1)) as mining_rank,
                                recovery_lim
                            from \"{}\".lomoptim_{}
                            order by id
                            ",
                            &self.get_schema(),
                            whoami::username()
                        );
                        toast.set_label("Importing block data...");
                        let rows = client.query(sql.as_str(), &[]).await?;
                        for row in rows {
                            let block = Block {
                                id: row.get("id"),
                                row_id: row.get::<&str, i64>("row_id") as usize,
                                dependencies: Vec::new(),
                                dmt_lim: Some(row.get("dmt_lim")),
                                dmt_rck: Some(row.get("dmt_rck")),
                                dmt_sap: Some(row.get("dmt_sap")),
                                ni_lim: Some(row.get("lim_ni")),
                                ni_sap: Some(row.get("sap_ni")),
                                ore_lim: row.get("ore_lim"),
                                ore_sap: row.get("ore_sap"),
                                rank: Some(row.get("mining_rank")),
                                recovery_lim: Some(row.get("recovery_lim")),
                                value: None,
                            };
                            self.blocks.push(Rc::new(RefCell::new(block)));
                        }
                        self.compute_target();
                        Ok(())
                    } else {
                        Err("Limonite recovery field empty.".into())
                    }
                } else {
                    Err("Minining Rank Field empty.".into())
                }
            } else {
                Err("Saprolite Ore Field empty.".into())
            }
        } else {
            Err("Limonite Ore Field empty.".into())
        }
    }

    pub async fn schedule_greedy(&mut self) -> Result<(), Box<dyn Error>> {
        Ok(())
    }
    pub fn config_path(&self) -> PathBuf {
        let mut path = config_dir().unwrap_or_else(|| PathBuf::from("."));
        path.push("lomoptim");
        create_dir_all(&path).ok();
        path.push("config.json");
        path
    }

    pub fn connection_params(&self) -> Option<String> {
        if let Some(db_host) = &self.config.db_host {
            if let Some(db_name) = &self.config.db_name {
                if let Some(db_user) = &self.config.db_user {
                    if let Some(db_password) = &self.config.db_password {
                        Some(format!(
                            "postgres://{}:{}@{}/{}?application_name=lomoptim-{}",
                            db_user,
                            db_password,
                            db_host,
                            db_name,
                            whoami::username()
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
        if let Some(schema) = &self.config.db_schema {
            schema.to_string()
        } else {
            "public".to_string()
        }
    }

    pub fn new() -> BlockModel {
        BlockModel {
            blocks: Vec::new(),
            config: Config::new(),
            db_client: None,
            graph: None,
            dmt_lim: None,
            dmt_sap: None,
            ni_lim: None,
            ni_sap: None,
            timestamp: "".to_string(),
            year_lim: None,
            year_sap: None,
        }
    }

    pub fn save_config(&self) -> Result<(), Box<dyn Error>> {
        let config = self.config.clone();
        let json = to_string_pretty(&config)?;
        let _ = write(self.config_path(), json)?;
        Ok(())
    }

    pub fn set_db_host(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_host = Some(text.trim().to_string());
        } else {
            self.config.db_host = None;
        }
    }

    pub fn set_db_name(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_name = Some(text.trim().to_string());
        } else {
            self.config.db_name = None;
        }
    }

    pub fn set_db_ore_lim(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_ore_lim = Some(text.trim().to_string());
        } else {
            self.config.db_ore_lim = None;
        }
    }

    pub fn set_db_ore_sap(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_ore_sap = Some(text.trim().to_string());
        } else {
            self.config.db_ore_sap = None;
        }
    }

    pub fn set_db_password(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_password = Some(text.trim().to_string());
        } else {
            self.config.db_password = None;
        }
    }

    pub fn set_db_postfix(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_postfix = Some(text.trim().to_string());
        } else {
            self.config.db_postfix = None;
        }
    }

    pub fn set_db_rank(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_rank = Some(text.trim().to_string());
        } else {
            self.config.db_rank = None;
        }
    }

    pub fn set_db_recovery_lim(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_recovery_lim = Some(text.trim().to_string());
        } else {
            self.config.db_recovery_lim = None;
        }
    }

    pub fn set_db_remaining(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_remaining = Some(text.trim().to_string());
        } else {
            self.config.db_remaining = None;
        }
    }

    pub fn set_db_schema(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_schema = Some(text.trim().to_string());
        } else {
            self.config.db_schema = None;
        }
    }

    pub fn set_db_table(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_table = Some(text.trim().to_string());
        } else {
            self.config.db_table = None;
        }
    }

    pub fn set_db_user(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_user = Some(text.trim().to_string());
        } else {
            self.config.db_user = None;
        }
    }

    pub fn set_db_value(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_value = Some(text.trim().to_string());
        } else {
            self.config.db_value = None;
        }
    }

    pub fn set_inventory_lim_dmt(&mut self, value: f64) {
        self.config.inventory_lim_dmt = Some(value);
    }

    pub fn set_inventory_lim_ni(&mut self, value: f64) {
        self.config.inventory_lim_ni = Some(value);
    }

    pub fn set_max_mining(&mut self, value: f64) {
        self.config.max_mining = Some(value);
    }

    pub fn set_max_production(&mut self, value: f64) {
        self.config.max_production = Some(value);
    }

    pub fn set_moisture_lim(&mut self, value: f64) {
        self.config.moisture_lim = Some(value);
    }

    pub fn set_moisture_sap(&mut self, value: f64) {
        self.config.moisture_sap = Some(value);
    }

    pub fn set_recovery_sap(&mut self, value: f64) {
        self.config.recovery_sap = Some(value);
    }

    pub fn set_sales_lim(&mut self, value: f64) {
        self.config.sales_lim = Some(value);
    }

    pub fn set_sales_sap(&mut self, value: f64) {
        self.config.sales_sap = Some(value);
    }
}

impl Config {
    pub fn new() -> Config {
        Config {
            db_host: None,
            db_name: None,
            db_ore_lim: None,
            db_ore_sap: None,
            db_password: None,
            db_postfix: None,
            db_rank: None,
            db_recovery_lim: None,
            db_remaining: None,
            db_schema: None,
            db_table: None,
            db_user: None,
            db_value: None,
            inventory_lim_dmt: None,
            inventory_lim_ni: None,
            max_mining: None,
            max_production: None,
            moisture_lim: None,
            moisture_sap: None,
            recovery_sap: None,
            sales_lim: None,
            sales_sap: None,
        }
    }
}
