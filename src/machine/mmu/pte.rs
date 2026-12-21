use crate::machine::flag::Field;

const VALID: Field = Field::new(1, 0);
const READ: Field = Field::new(1, 1);
const WRITE: Field = Field::new(1, 2);
const EXECUTE: Field = Field::new(1, 3);
const USER: Field = Field::new(1, 4);
const GLOBAL: Field = Field::new(1, 5);
const ACCESSED: Field = Field::new(1, 6);
const DIRTY: Field = Field::new(1, 7);
const PPN: Field = Field::end_start(53, 10);

pub struct Pte {
    pub valid: bool,
    pub read: bool,
    pub write: bool,
    pub execute: bool,
    pub user: bool,
    pub _global: bool,
    pub accessed: bool,
    pub dirty: bool,
    pub ppn: u64,
}

impl From<u64> for Pte {
    fn from(val: u64) -> Self {
        let valid = VALID.get_bool(val);
        let read = READ.get_bool(val);
        let write = WRITE.get_bool(val);
        let execute = EXECUTE.get_bool(val);
        let user = USER.get_bool(val);
        let _global = GLOBAL.get_bool(val);
        let accessed = ACCESSED.get_bool(val);
        let dirty = DIRTY.get_bool(val);
        let ppn = PPN.get_pure(val);
        Pte {
            valid,
            read,
            write,
            execute,
            user,
            _global,
            accessed,
            dirty,
            ppn,
        }
    }
}
