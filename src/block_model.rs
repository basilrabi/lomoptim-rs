use std::sync::Arc;

// A discrete volume of a mining block with an assumed homogeneous characteristic
pub struct Block {
    // Volume fractions of each rock type
    component_fractions: Vec<f64>,

    // Elemental constituents of each rock type.
    // The outer vector represents the rock type.
    // The inner vector represents the elemental constituent percentages.
    chemical_compositions: Vec<Vec<f64>>,

    // Cost in PhP/wmt of each rock type if mined as product.
    mining_costs: Vec<f64>,

    // Revenue of each rock type if sold as product
    revenues: Vec<f64>,

    // Cost in PhP/wmt of each rock type if treated as waste.
    // This is usually lower than mining costs since it does not undergo any beneficiation process.
    waste_costs: Vec<f64>,
}

// A 3D representation of a mineral reserve
pub struct BlockModel {
    // Maximum allowable height of bench
    bench_height: f64,

    // Angle of bench in degrees (0, 90)
    bench_slope: f64,

    // Densities per rock type in dry tons per cubic meter
    dry_densities: Vec<f64>,

    // Valid elemental constituents of all Blocks
    elemental_constituents: Vec<String>,

    // Source of block model CSV files
    file_block: Option<String>,
    file_collar: Option<String>,
    file_rock: Option<String>,

    // Is the block model data successfully imported?
    initialized: bool,

    // Required annual production per rock type in wet metric ton
    minimum_production: Vec<f64>,

    // Mining areas with homogeneous dimension withon the Block Model
    mining_areas: Vec<Arc<MiningArea>>,

    // Annual extraction limit in wet metric tons
    mining_limit: f64,

    // Moisture content assumption of each rock type in percentage
    moisture: Vec<f64>,

    // Rock classifications. Each type has distinct physio-chemical characteristics.
    rock_types: Vec<String>,

    // Block dimension in meters
    size_x: f64,
    size_y: f64,
    size_z: f64,
}

impl BlockModel {
    pub fn new() -> BlockModel {
        BlockModel {
            bench_height: 0.0,
            bench_slope: 0.0,
            dry_densities: Vec::new(),
            elemental_constituents: Vec::new(),
            file_block: None,
            file_collar: None,
            file_rock: None,
            initialized: false,
            minimum_production: Vec::new(),
            mining_areas: Vec::new(),
            mining_limit: 0.0,
            moisture: Vec::new(),
            rock_types: Vec::new(),
            size_x: 0.0,
            size_y: 0.0,
            size_z: 0.0,
        }
    }

    pub fn set_file_block(&mut self, file: Option<String>) {
        self.file_block = file;
    }

    pub fn set_file_collar(&mut self, file: Option<String>) {
        self.file_collar = file;
    }

    pub fn set_file_rock(&mut self, file: Option<String>) {
        self.file_rock = file;
    }

    pub fn with_csv(&self) -> bool {
        if let Some(_) = self.file_block {
            if let Some(_) = self.file_collar {
                if let Some(_) = self.file_rock {
                    true
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        }
    }
}

// A 2D area within a BlockModel
struct MiningArea {
    // Adjacent mining areas which are needed to be at the elevation required prior to the
    // extraction of Self
    adjacent_areas: Vec<Arc<MiningArea>>,

    // Blocks within the mining area with homogeneous dimension
    blocks: Vec<Arc<Block>>,

    // Collar coordinates
    x: f64,
    y: f64,
    z: f64,
}
