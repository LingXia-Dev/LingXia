/// The answer to platform UI the person can dismiss. Dismissing is a value,
/// never an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserChoice<T> {
    Chosen(T),
    Dismissed,
}

impl<T> UserChoice<T> {
    pub fn chosen(self) -> Option<T> {
        match self {
            Self::Chosen(value) => Some(value),
            Self::Dismissed => None,
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> UserChoice<U> {
        match self {
            Self::Chosen(value) => UserChoice::Chosen(f(value)),
            Self::Dismissed => UserChoice::Dismissed,
        }
    }
}
