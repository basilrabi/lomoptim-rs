use crate::{
    dinic::Dinic,
    utils::{Order, ordinal_ranks},
};
use chrono::Local;
use dirs::config_dir;
use gtk::Label;
use serde::{Deserialize, Serialize};
use serde_json::to_string_pretty;
use std::{
    collections::{HashSet, VecDeque},
    error::Error,
    fs::{create_dir_all, write},
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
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
    pub row_id: usize,

    // Blocks which are required to be excavated first to have a valid mining sequence.
    dependencies: Vec<Weak<Mutex<Block>>>,

    // Blocks which may be exposed once Self is excavated.
    dependents: Vec<Weak<Mutex<Block>>>,

    // Aggregated characteristics of the tree using this block as parent
    agg_ni_lim: Option<f64>,
    agg_ni_sap: Option<f64>,

    // Decendants of this block
    descendants: Vec<Weak<Mutex<Block>>>,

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
    blocks: Vec<Arc<Mutex<Block>>>,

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

    // Value/dmt range of blocks
    max_rank: i64,
    max_value: i64,
    min_value: i64,

    // Fields needed to improve seach for mineable blocks.
    dependency_count: Vec<usize>,
    ready_queue: VecDeque<usize>,
    ready_set: HashSet<usize>,

    // Yearly assignment summaries
    s_block_count: Option<Arc<Mutex<Vec<i64>>>>,
    s_dmt_lim: Option<Arc<Mutex<Vec<f64>>>>,
    s_dmt_lim_ni: Option<Arc<Mutex<Vec<f64>>>>,
    s_dmt_sap: Option<Arc<Mutex<Vec<f64>>>>,
    s_dmt_sap_ni: Option<Arc<Mutex<Vec<f64>>>>,
    s_rank: Option<Arc<Mutex<Vec<i64>>>>,
    s_wmt_ore: Option<Arc<Mutex<Vec<f64>>>>,
    s_wmt_waste: Option<Arc<Mutex<Vec<f64>>>>,
    s_value: Option<Arc<Mutex<Vec<i64>>>>,

    // Year wherein each block will be mined.
    schedule: Option<Arc<Mutex<Vec<usize>>>>,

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
    pub db_value_lim: Option<String>,    // PhP value of limonite portion of block
    pub db_value_rck: Option<String>,    // PhP value of rock portion of block
    pub db_value_sap: Option<String>,    // PhP value of saprolite portion of block
    pub inventory_lim_dmt: Option<f64>,  // Stockpiled limonite
    pub inventory_lim_ni: Option<f64>,   // Nickel content in percentage
    pub max_mining: Option<f64>,         // Annual extraction limit in wet metric tons
    pub max_production: Option<f64>,     // Annual production limit in wet metric tons
    pub moisture_lim: Option<f64>,       // Moisture percentage of limonite
    pub moisture_rck: Option<f64>,       // Moisture percentage of rock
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

    pub fn get_descendants(&self) -> HashSet<usize> {
        let mut descendants = HashSet::from([self.row_id]);
        for block in &self.descendants {
            let dep_up = block.upgrade().unwrap();
            let dep = dep_up.lock().unwrap();
            descendants.extend(dep.get_descendants());
        }
        descendants
    }

    pub fn init_agg(&mut self, sap_recovery: f64) {
        let mut dmt_lim = self.dmt_ore_lim();
        let mut dmt_lim_ni = self.dmt_ore_lim() * self.ni_lim.unwrap();
        let mut dmt_sap = self.dmt_ore_sap(sap_recovery);
        let mut dmt_sap_ni = self.dmt_ore_sap(sap_recovery) * self.ni_sap.unwrap();
        for w_block in &self.descendants {
            let m_block = w_block.upgrade().unwrap();
            let block = m_block.lock().unwrap();
            dmt_lim += block.dmt_ore_lim();
            dmt_lim_ni += block.dmt_ore_lim() * block.ni_lim.unwrap();
            dmt_sap += block.dmt_ore_sap(sap_recovery);
            dmt_sap_ni += block.dmt_ore_sap(sap_recovery) * block.ni_sap.unwrap();
        }
        self.agg_ni_lim = Some(dmt_lim_ni / dmt_lim);
        self.agg_ni_sap = Some(dmt_sap_ni / dmt_sap);
    }

    pub fn new(id: i64, row_id: i64, value: i64) -> Block {
        Block {
            id: id,
            row_id: row_id as usize,
            descendants: Vec::new(),
            dependencies: Vec::new(),
            dependents: Vec::new(),
            agg_ni_lim: None,
            agg_ni_sap: None,
            dmt_lim: None,
            dmt_rck: None,
            dmt_sap: None,
            ni_lim: None,
            ni_sap: None,
            ore_lim: false,
            ore_sap: false,
            rank: None,
            recovery_lim: None,
            value: Some(value),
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
        moisture_rck: f64,
        moisture_sap: f64,
        recovery_sap: f64,
    ) -> f64 {
        let mut wmt = self.dmt_rck.unwrap() * 100.0 / (100.0 - moisture_rck);
        if !self.ore_lim {
            wmt += 100.0 * self.dmt_lim.unwrap() / (100.0 - moisture_lim);
        } else {
            wmt += 100.0 * self.dmt_lim.unwrap() * (1.0 - self.recovery_lim.unwrap())
                / (100.0 - moisture_lim);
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
        let table = format!(
            "\"{}\".\"lomoptim_{}\"",
            &self.get_schema(),
            whoami::username()
        );
        let mut sql = format!(
            "
            select
                tab_a.row_id block_id,
                tab_b.row_id requirement_id
            from {} tab_a,
                {} tab_b
            where tab_a.geom && tab_b.geom
                and tab_a.bench + 3 =  tab_b.bench
            ",
            table, table
        );
        toast.set_label("Importing block dependency (above)...");
        let mut rows = client.query(sql.as_str(), &[]).await?;
        for row in rows {
            let block_id = row.get::<&str, i64>("block_id") as usize;
            let req_id = row.get::<&str, i64>("requirement_id") as usize;
            let block = Arc::clone(&self.blocks[block_id]);
            let requirement = Arc::clone(&self.blocks[req_id]);
            block
                .lock()
                .unwrap()
                .dependencies
                .push(Arc::downgrade(&requirement));
            requirement
                .lock()
                .unwrap()
                .dependents
                .push(Arc::downgrade(&block));
        }
        sql = format!(
            "
            select
                tab_a.row_id block_id,
                tab_b.row_id requirement_id
            from {} tab_a,
                {} tab_b
            where tab_a.geom && tab_b.geom_adjacent
                and st_overlaps(tab_a.geom, tab_b.geom_adjacent)
                and tab_a.bench + 9 =  tab_b.bench
            ",
            table, table
        );
        toast.set_label("Importing block dependency (high wall)...");
        rows = client.query(sql.as_str(), &[]).await?;
        for row in rows {
            let block_id = row.get::<&str, i64>("block_id") as usize;
            let req_id = row.get::<&str, i64>("requirement_id") as usize;
            let block = Arc::clone(&self.blocks[block_id]);
            let requirement = Arc::clone(&self.blocks[req_id]);
            block
                .lock()
                .unwrap()
                .dependencies
                .push(Arc::downgrade(&requirement));
            requirement
                .lock()
                .unwrap()
                .dependents
                .push(Arc::downgrade(&block));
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
        let idx_prefix = format!("lomoptim_{}", whoami::username());
        let table = format!("\"{}\".\"{}\"", &self.get_schema(), idx_prefix);
        let mut sql = format!(
            "create unique index \"{}_rid\" on {} (row_id)",
            idx_prefix, table
        );
        toast.set_label("Creating unique index for row_id...");
        let mut _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "create unique index \"{}_idx\" on {} (id)",
            idx_prefix, table
        );
        toast.set_label("Creating unique index for id...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "create index \"{}_gix\" on {} using gist(geom)",
            idx_prefix, table
        );
        toast.set_label("Creating gist index for geom...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!(
            "create index \"{}_gix_area\" on {} using gist(geom_adjacent)",
            idx_prefix, table
        );
        toast.set_label("Creating gist index for geom_adjacent...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!("create index \"{}_bench\" on {} (bench)", idx_prefix, table);
        toast.set_label("Creating index for bench...");
        _query = client.execute(sql.as_str(), &[]).await?;
        sql = format!("vacuum analyze {}", table);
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

        for block_arc in &self.blocks {
            let block = block_arc.lock().unwrap();
            dmt_lim += block.dmt_ore_lim();
            dmt_sap += block.dmt_ore_sap(recovery_sap);
            dmt_ni_lim += block.dmt_ore_lim() * block.ni_lim.unwrap();
            dmt_ni_sap += block.dmt_ore_sap(recovery_sap) * block.ni_sap.unwrap();
            let dep_count = block.dependencies.len();
            if dep_count == 0 {
                let row_id = block.row_id;
                self.ready_queue.push_back(row_id);
                self.ready_set.insert(row_id);
            }
            self.dependency_count.push(dep_count);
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

    fn connection_params(&self) -> Option<String> {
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

    fn cost(&self) -> f64 {
        let year_lim = self.year_lim.unwrap() as usize;
        let year_sap = self.year_sap.unwrap() as usize;

        let limit_extraction = self.config.max_mining.unwrap();
        let limit_production = self.config.max_production.unwrap();
        let t_dmt_lim = self.dmt_lim.unwrap();
        let t_dmt_sap = self.dmt_sap.unwrap();
        let t_ni_lim = self.ni_lim.unwrap();
        let t_ni_sap = self.ni_sap.unwrap();

        let mut cost_extraction = 0.0;
        let mut cost_lim_dmt = 0.0;
        let mut cost_lim_ni = 0.0;
        let mut cost_production = 0.0;
        let mut cost_rank = 0.0;
        let mut cost_sap_dmt = 0.0;
        let mut cost_sap_ni = 0.0;
        let mut npv = 0.0;
        let mut value_sum = 0.0;

        let block_count = self.s_block_count.as_ref().unwrap().lock().unwrap();
        let dmt_lim = self.s_dmt_lim.as_ref().unwrap().lock().unwrap();
        let dmt_lim_ni = self.s_dmt_lim_ni.as_ref().unwrap().lock().unwrap();
        let dmt_sap = self.s_dmt_sap.as_ref().unwrap().lock().unwrap();
        let dmt_sap_ni = self.s_dmt_sap_ni.as_ref().unwrap().lock().unwrap();
        let rank = self.s_rank.as_ref().unwrap().lock().unwrap();
        let wmt_ore = self.s_wmt_ore.as_ref().unwrap().lock().unwrap();
        let wmt_waste = self.s_wmt_waste.as_ref().unwrap().lock().unwrap();
        let value = self.s_value.as_ref().unwrap().lock().unwrap();

        let mut n = 0;
        while n < year_lim || n < year_sap {
            if n < year_lim {
                if dmt_lim[n] > t_dmt_lim {
                    cost_lim_dmt += dmt_lim[n] - t_dmt_lim;
                } else {
                    cost_lim_dmt += 2.0 * (t_dmt_lim - dmt_lim[n])
                }
                cost_lim_ni += ((dmt_lim_ni[n] / dmt_lim[n]) - t_ni_lim).abs()
            }
            if n < year_sap {
                if dmt_sap[n] > t_dmt_sap {
                    cost_sap_dmt += dmt_sap[n] - t_dmt_sap;
                } else {
                    cost_sap_dmt += 2.0 * (t_dmt_sap - dmt_sap[n])
                }
                cost_sap_ni += ((dmt_sap_ni[n] / dmt_sap[n]) - t_ni_sap).abs()
            }
            if wmt_ore[n] > limit_production {
                cost_production += wmt_ore[n] - limit_production;
            }
            if (wmt_ore[n] + wmt_waste[n]) > limit_extraction {
                cost_extraction += wmt_ore[n] + wmt_waste[n] - limit_extraction;
            }
            cost_rank += ((rank[n] as f64 / block_count[n] as f64) - (n as f64)).abs();
            value_sum += value[n] as f64;
            npv += (value[n] as f64) / (1.0 + 0.05 as f64).powi((1 + n).try_into().unwrap());
            n += 1;
        }

        cost_lim_dmt
            * (1.0 + cost_lim_ni)
            * cost_sap_dmt
            * (1.0 + cost_sap_ni)
            * cost_rank
            * (value_sum - npv)
            * (1.0 + cost_production)
            * (1.0 * cost_extraction)
    }

    fn initialize_graph(&mut self) -> Result<(), Box<dyn Error>> {
        let mut graph: Dinic<i64> = Dinic::new(self.blocks.len() + 2);
        let source = self.blocks.len();
        let sink = self.blocks.len() + 1;
        for block_arc in &self.blocks {
            let block = block_arc.lock().unwrap();
            if block.value.unwrap() > 0 {
                graph.add_edge(source, block.row_id, block.value.unwrap());
            } else if block.value.unwrap() < 0 {
                graph.add_edge(block.row_id, sink, -block.value.unwrap());
            }
            for dep_arc in &block.dependencies {
                let dep_up = dep_arc.upgrade().unwrap();
                let dep = dep_up.lock().unwrap();
                graph.add_edge(block.row_id, dep.row_id, i64::MAX);
            }
        }
        self.graph = Some(Arc::new(Mutex::new(graph)));
        Ok(())
    }

    fn get_mineable_blocks(&self, year: usize) -> Vec<usize> {
        let dmt_lim_ni_running = self.s_dmt_lim_ni.as_ref().unwrap().lock().unwrap()[year - 1];
        let dmt_lim_running = self.s_dmt_lim.as_ref().unwrap().lock().unwrap()[year - 1];
        let dmt_lim_target = self.dmt_lim.unwrap();
        let dmt_sap_ni_running = self.s_dmt_sap_ni.as_ref().unwrap().lock().unwrap()[year - 1];
        let dmt_sap_running = self.s_dmt_sap.as_ref().unwrap().lock().unwrap()[year - 1];
        let dmt_sap_target = self.dmt_sap.unwrap();
        let max_wmt_mined = self.config.max_mining.unwrap();
        let max_wmt_produced = self.config.max_production.unwrap();
        let ni_lim_running = dmt_lim_ni_running / dmt_lim_running;
        let ni_lim_target = self.ni_lim.unwrap();
        let ni_sap_running = dmt_sap_ni_running / dmt_sap_running;
        let ni_sap_target = self.ni_sap.unwrap();
        let moisture_lim = self.config.moisture_lim.unwrap();
        let moisture_rck = self.config.moisture_rck.unwrap();
        let moisture_sap = self.config.moisture_sap.unwrap();
        let recovery_sap = self.config.recovery_sap.unwrap();
        let wmt_running_production = self.s_wmt_ore.as_ref().unwrap().lock().unwrap()[year - 1];
        let wmt_running_waste = self.s_wmt_waste.as_ref().unwrap().lock().unwrap()[year - 1];
        let wmt_running_mining = wmt_running_production + wmt_running_waste;
        let mut order_lim = Order::Ascending;
        if ni_lim_running < ni_lim_target {
            order_lim = Order::Descending;
        }
        let mut order_sap = Order::Ascending;
        if ni_sap_running < ni_sap_target {
            order_sap = Order::Descending;
        }
        let rank_ni_lim = self.rank_ni_lim(order_lim);
        let rank_ni_sap = self.rank_ni_sap(order_sap);
        let mut blocks: Vec<(usize, f64)> = self
            .ready_queue
            .iter()
            .zip(rank_ni_lim.iter())
            .zip(rank_ni_sap.iter())
            .map(|((x, lim_rank), sap_rank)| {
                let mut lim_c = dmt_lim_running / dmt_lim_target;
                let mut sap_c = dmt_sap_running / dmt_sap_target;
                let block = self.blocks[*x].lock().unwrap();
                let lim_w = (dmt_lim_target - dmt_lim_running) / dmt_lim_target;
                let lim_weight =
                    (lim_w * (block.rank.unwrap() as f64)) + (lim_c * (*lim_rank as f64));
                let sap_w = (dmt_sap_target - dmt_sap_running) / dmt_sap_target;
                let sap_weight = (sap_w * (block.rank.unwrap() as f64))
                    + ((dmt_sap_running / dmt_sap_target) * (*sap_rank as f64));
                if lim_c >= 1.0 {
                    lim_c = 0.0;
                }
                if sap_c >= 1.0 {
                    sap_c = 0.0;
                }
                let weight = ((lim_c * lim_weight) + (sap_c * sap_weight)) / (lim_c + sap_c);
                (*x, weight)
            })
            .collect();
        blocks.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut n = 0;

        // TODO: Assumed daily mining capacity.
        // Should be set as variable.
        let capacity = 50000.0;

        let mut dmt_lim = 0.0;
        let mut dmt_sap = 0.0;
        let mut mineable = Vec::new();
        let mut wmt_mined = 0.0;
        let mut wmt_produced = 0.0;
        while n < blocks.len() {
            let bm_block = self.blocks[blocks[n].0].lock().unwrap();
            dmt_lim += bm_block.dmt_ore_lim();
            dmt_sap += bm_block.dmt_ore_sap(recovery_sap);
            wmt_produced += bm_block.wmt_ore_lim(moisture_lim);
            wmt_produced += bm_block.wmt_ore_sap(moisture_sap, recovery_sap);
            wmt_mined += wmt_produced;
            wmt_mined += bm_block.wmt_waste(moisture_lim, moisture_rck, moisture_sap, recovery_sap);
            if wmt_mined > capacity
                || (wmt_running_production + wmt_produced) > max_wmt_produced
                || (wmt_running_mining + wmt_mined) > max_wmt_mined
            {
                break;
            }
            mineable.push(bm_block.row_id);
            n += 1;
            if (dmt_lim_running + dmt_lim) > dmt_lim_target
                && (dmt_sap_running + dmt_sap) > dmt_sap_target
            {
                break;
            }
        }
        mineable
    }

    fn get_schema(&self) -> String {
        if let Some(schema) = &self.config.db_schema {
            schema.to_string()
        } else {
            "public".to_string()
        }
    }

    fn mine_block(&mut self, block: usize, year: usize) {
        let c_schedule = Arc::clone(self.schedule.as_ref().unwrap());
        let mut schedule = c_schedule.lock().unwrap();
        schedule[block] = year;
        let moisture_lim = self.config.moisture_lim.unwrap();
        let moisture_rck = self.config.moisture_rck.unwrap();
        let moisture_sap = self.config.moisture_sap.unwrap();
        let recovery_sap = self.config.recovery_sap.unwrap();
        let mut block_count = self.s_block_count.as_ref().unwrap().lock().unwrap();
        let mut dmt_lim = self.s_dmt_lim.as_ref().unwrap().lock().unwrap();
        let mut dmt_lim_ni = self.s_dmt_lim_ni.as_ref().unwrap().lock().unwrap();
        let mut dmt_sap = self.s_dmt_sap.as_ref().unwrap().lock().unwrap();
        let mut dmt_sap_ni = self.s_dmt_sap_ni.as_ref().unwrap().lock().unwrap();
        let mut rank_sum = self.s_rank.as_ref().unwrap().lock().unwrap();
        let mut wmt_ore = self.s_wmt_ore.as_ref().unwrap().lock().unwrap();
        let mut wmt_waste = self.s_wmt_waste.as_ref().unwrap().lock().unwrap();
        let mut value = self.s_value.as_ref().unwrap().lock().unwrap();
        let bm_block = self.blocks[block].lock().unwrap();
        block_count[year - 1] += 1;
        dmt_lim[year - 1] += bm_block.dmt_ore_lim();
        dmt_lim_ni[year - 1] += bm_block.dmt_ore_lim() * bm_block.ni_lim.unwrap();
        dmt_sap[year - 1] += bm_block.dmt_ore_sap(recovery_sap);
        dmt_sap_ni[year - 1] += bm_block.dmt_ore_sap(recovery_sap) * bm_block.ni_sap.unwrap();
        rank_sum[year - 1] += bm_block.rank.unwrap();
        wmt_ore[year - 1] +=
            bm_block.wmt_ore_lim(moisture_lim) + bm_block.wmt_ore_sap(moisture_sap, recovery_sap);
        wmt_waste[year - 1] +=
            bm_block.wmt_waste(moisture_lim, moisture_rck, moisture_sap, recovery_sap);
        value[year - 1] += bm_block.value.unwrap();
        if self.ready_set.remove(&block) {
            if let Some(pos) = self.ready_queue.iter().position(|&i| i == block) {
                self.ready_queue.remove(pos);
                for dependent in &bm_block.dependents {
                    let dep_up = dependent.upgrade().unwrap();
                    let dep_block = dep_up.lock().unwrap();
                    let dep_idx = dep_block.row_id;
                    if self.dependency_count[dep_idx] > 0 {
                        self.dependency_count[dep_idx] -= 1;
                        if self.dependency_count[dep_idx] == 0 {
                            if self.ready_set.insert(dep_idx) {
                                self.ready_queue.push_back(dep_idx);
                            } else {
                                panic!("Id not inserted.");
                            }
                        }
                    } else {
                        panic!("Unusual dependency count,");
                    }
                }
            } else {
                panic!("Block is not in ready queue.");
            }
        } else {
            panic!("Block is not in ready set.");
        }
    }

    fn rank_ni_lim(&self, order: Order) -> Vec<i64> {
        let ni = self
            .ready_queue
            .iter()
            .map(|x| self.blocks[*x].lock().unwrap().agg_ni_lim.unwrap())
            .collect();
        ordinal_ranks(ni, order)
    }

    fn rank_ni_sap(&self, order: Order) -> Vec<i64> {
        let ni = self
            .ready_queue
            .iter()
            .map(|x| self.blocks[*x].lock().unwrap().agg_ni_sap.unwrap())
            .collect();
        ordinal_ranks(ni, order)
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

    pub async fn initialize_blockmodel(&mut self, toast: &Label) -> Result<(), Box<dyn Error>> {
        let _ = self.blocks.clear();
        let client = &self.db_client.as_ref().unwrap();
        let local = Local::now();
        let temp_table = format!(
            "\"{}\".\"lomoptim_{}\"",
            &self.get_schema(),
            whoami::username()
        );
        self.timestamp = local.format("%Y-%m-%d %H:%M:%S").to_string();
        if let Some(table) = &self.config.db_table {
            if let Some(value_field_lim) = &self.config.db_value_lim {
                if let Some(value_field_rck) = &self.config.db_value_rck {
                    if let Some(value_field_sap) = &self.config.db_value_sap {
                        if let Some(remaining) = &self.config.db_remaining {
                            let _ = &self.drop_temporary_table(toast).await?;
                            let mut sql = format!(
                                "
                                create table {} as
                                select
                                    row_number() over(order by id) - 1 row_id,
                                    id::bigint,
                                    (({} + ({}) + ({})) * 100)::bigint block_value,
                                    geom,
                                    geom_adjacent,
                                    bench
                                from \"{}\".\"{}\"
                                where {} > 0
                                ",
                                temp_table,
                                value_field_lim,
                                value_field_rck,
                                value_field_sap,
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
                                from {}
                                order by id
                                ",
                                temp_table
                            );
                            toast.set_label("Importing block data...");
                            let rows = client.query(sql.as_str(), &[]).await?;
                            for row in rows {
                                let block = Block::new(
                                    row.get("id"),
                                    row.get("row_id"),
                                    row.get("block_value"),
                                );
                                self.blocks.push(Arc::new(Mutex::new(block)));
                            }
                            _ = &self.build_block_dependency(toast).await?;
                            self.initialize_graph()
                        } else {
                            Err("Remaining field is empty.".into())
                        }
                    } else {
                        Err("Saprolite value field is empty".into())
                    }
                } else {
                    Err("Rock value field is empty".into())
                }
            } else {
                Err("Limonite value field is empty.".into())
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
        let temp_table = format!(
            "\"{}\".\"lomoptim_{}\"",
            &self.get_schema(),
            whoami::username()
        );
        let value_field_lim = &self.config.db_value_lim.as_ref().unwrap();
        let value_field_rck = &self.config.db_value_rck.as_ref().unwrap();
        let value_field_sap = &self.config.db_value_sap.as_ref().unwrap();
        self.timestamp = local.format("%Y-%m-%d %H:%M:%S").to_string();
        if let Some(ore_lim) = &self.config.db_ore_lim {
            if let Some(ore_sap) = &self.config.db_ore_sap {
                if let Some(rank) = &self.config.db_rank {
                    if let Some(recovery_lim) = &self.config.db_recovery_lim {
                        _ = &self.drop_temporary_table(toast).await?;
                        let mut sql = format!(
                            "
                            create table {} as
                            select
                                row_number() over(order by bm.id) - 1 row_id,
                                bm.id::bigint,
                                ((({}) + ({}) + ({})) * 100 )::bigint block_value,
                                {} value_lim,
                                {} value_rck,
                                {} value_sap,
                                (({}) * dmt_lim)::double precision dmt_lim,
                                (({}) * dmt_rck)::double precision dmt_rck,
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
                            temp_table,
                            value_field_lim,
                            value_field_rck,
                            value_field_sap,
                            value_field_lim,
                            value_field_rck,
                            value_field_sap,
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
                        let _query = client.execute(sql.as_str(), &[]).await?;
                        _ = &self.index_table(toast).await?;
                        sql = format!(
                            "
                            select
                                id,
                                row_id,
                                block_value,
                                dmt_lim,
                                dmt_rck,
                                dmt_sap,
                                lim_ni,
                                sap_ni,
                                ore_lim,
                                ore_sap,
                                coalesce(mining_rank, (max(mining_rank) over() + 1)) as mining_rank,
                                recovery_lim
                            from {}
                            order by id
                            ",
                            temp_table
                        );
                        toast.set_label("Importing block data...");
                        let rows = client.query(sql.as_str(), &[]).await?;
                        let mut max_rank = 0;
                        let mut max_value = 0;
                        let mut min_value = 0;
                        for row in rows {
                            let mut block = Block::new(
                                row.get("id"),
                                row.get("row_id"),
                                row.get("block_value"),
                            );
                            block.dmt_lim = Some(row.get("dmt_lim"));
                            block.dmt_rck = Some(row.get("dmt_rck"));
                            block.dmt_sap = Some(row.get("dmt_sap"));
                            block.ni_lim = Some(row.get("lim_ni"));
                            block.ni_sap = Some(row.get("sap_ni"));
                            block.ore_lim = row.get("ore_lim");
                            block.ore_sap = row.get("ore_sap");
                            block.rank = Some(row.get("mining_rank"));
                            block.recovery_lim = Some(row.get("recovery_lim"));
                            let rank = block.rank.unwrap();
                            let value = block.value.unwrap();
                            if max_rank < rank {
                                max_rank = rank;
                            }
                            if max_value < value {
                                max_value = value;
                            }
                            if min_value > value {
                                min_value = value;
                            }
                            self.blocks.push(Arc::new(Mutex::new(block)));
                        }
                        _ = &self.build_block_dependency(toast).await?;
                        let recovery_sap = self.config.recovery_sap.unwrap();
                        for c_block in &self.blocks {
                            let a_block = Arc::clone(c_block);
                            let mut block = a_block.lock().unwrap();
                            let family = block.get_descendants();
                            for member_id in family {
                                if member_id != block.row_id {
                                    let member = Arc::clone(&self.blocks[member_id]);
                                    block.descendants.push(Arc::downgrade(&member));
                                }
                            }
                            block.init_agg(recovery_sap);
                        }
                        self.max_rank = max_rank;
                        self.max_value = max_value;
                        self.min_value = min_value;
                        self.compute_target();
                        let years =
                            ((self.year_lim.unwrap() + self.year_sap.unwrap()) * 2.0) as usize;
                        self.s_block_count = Some(Arc::new(Mutex::new(vec![0; years])));
                        self.s_dmt_lim = Some(Arc::new(Mutex::new(vec![0.0; years])));
                        self.s_dmt_lim_ni = Some(Arc::new(Mutex::new(vec![0.0; years])));
                        self.s_dmt_sap = Some(Arc::new(Mutex::new(vec![0.0; years])));
                        self.s_dmt_sap_ni = Some(Arc::new(Mutex::new(vec![0.0; years])));
                        self.s_rank = Some(Arc::new(Mutex::new(vec![0; years])));
                        self.s_wmt_ore = Some(Arc::new(Mutex::new(vec![0.0; years])));
                        self.s_wmt_waste = Some(Arc::new(Mutex::new(vec![0.0; years])));
                        self.s_value = Some(Arc::new(Mutex::new(vec![0; years])));
                        self.schedule = Some(Arc::new(Mutex::new(vec![0; self.blocks.len()])));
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

    pub fn config_path(&self) -> PathBuf {
        let mut path = config_dir().unwrap_or_else(|| PathBuf::from("."));
        path.push("lomoptim");
        create_dir_all(&path).ok();
        path.push("config.json");
        path
    }

    pub fn new() -> BlockModel {
        BlockModel {
            blocks: Vec::new(),
            config: Config::new(),
            db_client: None,
            dependency_count: Vec::new(),
            graph: None,
            dmt_lim: None,
            dmt_sap: None,
            max_rank: 0,
            max_value: 0,
            min_value: 0,
            ni_lim: None,
            ni_sap: None,
            ready_queue: VecDeque::new(),
            ready_set: HashSet::new(),
            s_block_count: None,
            s_dmt_lim: None,
            s_dmt_lim_ni: None,
            s_dmt_sap: None,
            s_dmt_sap_ni: None,
            s_rank: None,
            s_wmt_ore: None,
            s_wmt_waste: None,
            s_value: None,
            schedule: None,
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

    pub fn set_db_value_lim(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_value_lim = Some(text.trim().to_string());
        } else {
            self.config.db_value_lim = None;
        }
    }

    pub fn set_db_value_rck(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_value_rck = Some(text.trim().to_string());
        } else {
            self.config.db_value_rck = None;
        }
    }

    pub fn set_db_value_sap(&mut self, text: String) {
        if text.trim() != "" {
            self.config.db_value_sap = Some(text.trim().to_string());
        } else {
            self.config.db_value_sap = None;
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
            db_value_lim: None,
            db_value_rck: None,
            db_value_sap: None,
            inventory_lim_dmt: None,
            inventory_lim_ni: None,
            max_mining: None,
            max_production: None,
            moisture_lim: None,
            moisture_rck: Some(17.14), // TODO: hard-code rck moisture for now
            moisture_sap: None,
            recovery_sap: None,
            sales_lim: None,
            sales_sap: None,
        }
    }
}

pub async fn export_lom(
    model: Arc<Mutex<BlockModel>>,
    toast: &Label,
) -> Result<(), Box<dyn Error>> {
    let bm = model.lock().unwrap();
    let client = bm.db_client.as_ref().unwrap();
    let graph = bm.graph.as_ref().unwrap();
    toast.set_label("Clearing export table...");
    let mut sql = format!(
        "drop table if exists \"{}\".\"lomoptim_{}_{}\"",
        bm.get_schema(),
        whoami::username(),
        bm.config.db_postfix.as_ref().unwrap()
    );
    let mut _query = client.execute(sql.as_str(), &[]).await?;
    sql = format!(
        "
        create table \"{}\".\"lomoptim_{}_{}\" (
            id bigint primary key,
            value double precision
        )
        ",
        bm.get_schema(),
        whoami::username(),
        bm.config.db_postfix.as_ref().unwrap()
    );
    toast.set_label("Creating export table...");
    _query = client.execute(sql.as_str(), &[]).await?;
    sql = format!(
        "comment on table \"{}\".\"lomoptim_{}_{}\" is '{}\nLIM: {}\nRCK: {}\nSAP: {}'",
        bm.get_schema(),
        whoami::username(),
        bm.config.db_postfix.as_ref().unwrap(),
        bm.timestamp,
        bm.config.db_value_lim.as_ref().unwrap(),
        bm.config.db_value_rck.as_ref().unwrap(),
        bm.config.db_value_sap.as_ref().unwrap()
    );
    _query = client.execute(sql.as_str(), &[]).await?;
    sql = format!(
        "copy \"{}\".\"lomoptim_{}_{}\" (id, value) from stdin binary",
        bm.get_schema(),
        whoami::username(),
        bm.config.db_postfix.as_ref().unwrap()
    );
    toast.set_label("Exporting Life of Mine...");
    let graph_clone = Arc::clone(graph);
    let block_len = bm.blocks.len();
    let reachable = spawn_blocking(move || {
        let mut_graph = graph_clone.lock().unwrap();
        mut_graph.min_cut(block_len)
    })
    .await?;
    let export: Vec<(i64, f64)> = reachable
        .iter()
        .zip(bm.blocks.iter())
        .filter_map(|(&flag, block)| {
            let b = block.lock().unwrap();
            if flag {
                Some((b.id, (b.value.unwrap() as f64) / 100.0))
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
        bm.get_schema(),
        whoami::username(),
        bm.config.db_postfix.as_ref().unwrap()
    );
    _query = client.execute(sql.as_str(), &[]).await?;
    Ok(())
}

pub async fn export_schedule(
    model: Arc<Mutex<BlockModel>>,
    postfix: String,
    toast: &Label,
) -> Result<(), Box<dyn Error>> {
    let bm = model.lock().unwrap();
    let client = bm.db_client.as_ref().unwrap();
    let db_postfix = bm.config.db_postfix.as_ref().unwrap();
    let idx_prefix = format!(
        "lomoptim_{}_{}_{}_details",
        whoami::username(),
        db_postfix,
        postfix
    );
    let moisture_lim = bm.config.moisture_lim.as_ref().unwrap();
    let moisture_rck = bm.config.moisture_rck.as_ref().unwrap();
    let moisture_sap = bm.config.moisture_sap.as_ref().unwrap();
    let recovery_sap = bm.config.recovery_sap.as_ref().unwrap();
    let table_annual = format!(
        "\"{}\".\"lomoptim_{}_{}_{}_annual\"",
        bm.get_schema(),
        whoami::username(),
        db_postfix,
        postfix
    );
    let table_details = format!(
        "\"{}\".\"lomoptim_{}_{}_{}_details\"",
        bm.get_schema(),
        whoami::username(),
        db_postfix,
        postfix
    );
    let table_sched = format!(
        "\"{}\".\"lomoptim_{}_{}_{}\"",
        bm.get_schema(),
        whoami::username(),
        db_postfix,
        postfix
    );
    let table_val = format!(
        "\"{}\".\"lomoptim_{}\"",
        bm.get_schema(),
        whoami::username()
    );
    toast.set_label("Clearing export table...");
    let mut sql = format!("drop table if exists {}", table_sched);
    let mut _query = client.execute(sql.as_str(), &[]).await?;
    sql = format!(
        "
        create table {} (
            id bigint primary key,
            year integer
        )
        ",
        table_sched
    );
    toast.set_label("Creating export table...");
    _query = client.execute(sql.as_str(), &[]).await?;
    sql = format!(
        "comment on table {} is '{}\nLIM: {}\nRCK: {}\nSAP: {}'",
        table_sched,
        bm.timestamp,
        bm.config.db_value_lim.as_ref().unwrap(),
        bm.config.db_value_rck.as_ref().unwrap(),
        bm.config.db_value_sap.as_ref().unwrap()
    );
    _query = client.execute(sql.as_str(), &[]).await?;
    sql = format!("copy {} (id, year) from stdin binary", table_sched);
    toast.set_label("Exporting schedule...");
    let schedule = bm.schedule.as_ref().unwrap();
    let sched = schedule.lock().unwrap();
    let export: Vec<(i64, i32)> = sched
        .iter()
        .zip(bm.blocks.iter())
        .map(|(year, block)| {
            let b = block.lock().unwrap();
            (b.id, *year as i32)
        })
        .collect();
    let sink = client.copy_in(&sql).await?;
    let writer = BinaryCopyInWriter::new(sink, &[Type::INT8, Type::INT4]);
    let mut writer = Box::pin(writer);
    for item in export {
        let id: &(dyn ToSql + Sync) = &item.0;
        let year: &(dyn ToSql + Sync) = &item.1;
        writer.as_mut().write(&[id, year]).await?;
    }
    writer.as_mut().finish().await?;
    sql = format!("vacuum analyze {}", table_sched);
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Clearing schedule details...");
    sql = format!("drop table if exists {}", table_details);
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Exporting schedule details...");
    sql = format!(
        "
        create table {} as
        select
            bm.id,
            sa.year,
            value_lim php_lim,
            value_rck php_rck,
            value_sap php_sap,
            case
                when bm.ore_lim then dmt_lim * recovery_lim
                else 0
            end dmt_ore_lim,
            case
                when bm.ore_sap then dmt_sap * {}
                else 0
            end dmt_ore_sap,
            case
                when bm.ore_lim then dmt_lim * (1 - recovery_lim)
                else dmt_lim
            end dmt_waste_lim,
            case
                when bm.ore_sap then dmt_sap * (1 - {})
                else dmt_sap
            end dmt_waste_sap,
            dmt_rck dmt_waste_rck,
            case
                when (dmt_lim + dmt_rck + dmt_sap) > 0 then
                    (value_lim + value_rck + value_sap) / (dmt_lim + dmt_rck + dmt_sap)
                else 0
            end php_per_dmt_extracted,
            case
                when dmt_lim > 0 then value_lim / dmt_lim
                else 0
            end php_per_dmt_lim_extracted,
            case
                when dmt_rck > 0 then value_rck / dmt_rck
                else 0
            end php_per_dmt_rck_extracted,
            case
                when dmt_sap > 0 then value_sap / dmt_sap
                else 0
            end php_per_dmt_sap_extracted,
            bm.lim_ni,
            bm.sap_ni
        from {} bm,
            {} sa
        where bm.id = sa.id
        ",
        table_details, recovery_sap, recovery_sap, table_val, table_sched
    );
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Creating unique index for schedule details (id)...");
    sql = format!(
        "create unique index \"{}_idx\" on {} (id)",
        idx_prefix, table_details
    );
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Creating index for schedule details (year)...");
    sql = format!(
        "create index \"{}_year\" on {} (year)",
        idx_prefix, table_details
    );
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Performing vacuum analyze...");
    sql = format!("vacuum analyze {}", table_details);
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Clearing schedule...");
    sql = format!("drop table if exists {}", table_sched);
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Clearing schedule summary...");
    sql = format!("drop table if exists {}", table_annual);
    _query = client.execute(sql.as_str(), &[]).await?;
    toast.set_label("Exporting schedule summary...");
    sql = format!(
        "
        create table {} as
        select
            year,
            sum(php_lim) php_lim,
            sum(php_rck) php_rck,
            sum(php_sap) php_sap,
            sum(dmt_ore_lim) dmt_ore_lim,
            sum(dmt_ore_sap) dmt_ore_sap,
            sum(dmt_waste_lim) dmt_waste_lim,
            sum(dmt_waste_sap) dmt_waste_sap,
            sum(dmt_waste_rck) dmt_waste_rck,
            sum(dmt_ore_lim) * 100 / (100 - {}) wmt_ore_lim,
            sum(dmt_ore_sap) * 100 / (100 - {}) wmt_ore_sap,
            sum(dmt_waste_lim) * 100 / (100 - {}) wmt_waste_lim,
            sum(dmt_waste_rck) * 100 / (100 - {}) wmt_waste_rck,
            sum(dmt_waste_sap) * 100 / (199 - {}) wmt_waste_sap,
            sum(dmt_ore_lim * lim_ni) / sum(dmt_ore_lim) lim_ni,
            sum(dmt_ore_sap * sap_ni) / sum(dmt_ore_sap) sap_ni
        from {}
        group by year
        order by year
        ",
        table_annual,
        moisture_lim,
        moisture_sap,
        moisture_lim,
        moisture_rck,
        moisture_sap,
        table_details
    );
    _query = client.execute(sql.as_str(), &[]).await?;
    Ok(())
}

pub async fn get_maxflow(model: Arc<Mutex<BlockModel>>) -> Result<i64, Box<dyn Error>> {
    let bm = model.lock().unwrap();
    let graph = bm.graph.as_ref().unwrap();
    let graph_clone = Arc::clone(graph);
    let block_len = bm.blocks.len();
    let flow = spawn_blocking(move || {
        let mut mut_graph = graph_clone.lock().unwrap();
        mut_graph.flow(block_len, block_len + 1)
    })
    .await?;
    Ok(flow)
}

pub async fn schedule_greedy(model: Arc<Mutex<BlockModel>>) -> Result<(), Box<dyn Error>> {
    let _ = spawn_blocking(move || {
        let mut bm = model.lock().unwrap();
        let mut year = 1;
        let mut assigned: usize = 0;
        let n = bm.blocks.len();
        while bm.ready_queue.len() > 0 {
            let blocks = bm.get_mineable_blocks(year);
            if blocks.len() > 0 {
                for block in blocks {
                    bm.mine_block(block, year);
                    assigned += 1;
                    print!("\rProgress: {:.2}%", 100.0 * (assigned as f64 / n as f64));
                }
            } else {
                year += 1;
            }
        }
        println!();
    })
    .await?;
    Ok(())
}
