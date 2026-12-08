use thiserror::Error;

#[derive(Debug, Error)]
#[error("mode error")]
pub struct ModeError;

#[derive(PartialOrd, Ord, PartialEq, Eq, Copy, Clone, Default)]
#[repr(u8)]
pub enum Mode {
    User = 0,
    Supervisor = 1,
    #[default]
    Machine = 3,
}

impl TryFrom<u8> for Mode {
    type Error = ModeError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Mode::User),
            1 => Ok(Mode::Supervisor),
            3 => Ok(Mode::Machine),
            _ => Err(ModeError),
        }
    }
}
