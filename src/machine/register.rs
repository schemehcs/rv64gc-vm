#[derive(Default)]
pub struct RegisterFile {
    file: [i64; 32],
}

impl RegisterFile {
    // readers
    pub fn read(&self, rs: u8) -> i64 {
        self.file[rs as usize]
    }

    pub fn read_unsigned(&self, rs: u8) -> u64 {
        self.read(rs) as u64
    }

    pub fn read_word(&self, rs: u8) -> i32 {
        self.read(rs) as i32
    }

    pub fn read_word_unsigned(&self, rs: u8) -> u32 {
        self.read(rs) as u32
    }

    // writers
    pub fn write(&mut self, rd: u8, val: i64) {
        if rd != 0 {
            self.file[rd as usize] = val;
        }
    }

    pub fn write_unsigned(&mut self, x: u8, val: u64) {
        self.write(x, val as i64)
    }

    pub fn write_word(&mut self, rd: u8, val: i32) {
        self.write(rd, val as i64);
    }

    pub fn write_word_unsigned(&mut self, rd: u8, val: u32) {
        self.write_unsigned(rd, val as u64);
    }

    // utils
    pub fn mov(&mut self, rd: u8, rs: u8) {
        self.write(rd, self.read(rs));
    }
}
