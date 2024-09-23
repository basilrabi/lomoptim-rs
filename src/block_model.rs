#[derive(Debug)]
pub struct BlockModel {
    file_block: Option<String>,
    file_collar: Option<String>,
    file_rock: Option<String>,
}

impl BlockModel {
    pub fn new() -> BlockModel {
        BlockModel{
            file_block: None,
            file_collar: None,
            file_rock: None,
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
