mod copy;
mod delete;
pub mod merge;

pub use copy::{Duplicate, ExtractPoint};
pub use delete::{Delete, DropDeleted, Purge};
pub use merge::MergeInto;
